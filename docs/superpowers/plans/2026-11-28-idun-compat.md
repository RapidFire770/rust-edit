# Idun C64 Compatibility Mode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Run rust-edit on the Idun cartridge's C64 VT100 session: ASCII chrome, ANSI colors, a Commodore key map, and full-screen lists on the 24-row display.

**Architecture:** `src/idun.rs` decides whether the mode is on, turns terminal bytes into the `KeyEvent`s the editor already understands, and supplies the ASCII border and the ANSI theme. `main.rs` uses that reader instead of crossterm's event parser while the mode is on, and skips mouse capture and the alternate screen. Popup and list geometry expand to the full terminal only when the flag is set. The normal terminal path stays as it is.

**Tech Stack:** Rust edition 2021, ratatui 0.30.2, crossterm 0.29, existing `Config` toml. No new crate.

## Global Constraints

- Mode is on when config `idun` is `"on"`, or when `idun` is `"auto"` (the default) and `TERM` is exactly `vt100`. `--idun` forces on. `--no-idun` forces off. The hostname is not a signal. Enabling the mode does not write `config.toml`.
- Session word wrap is on while the mode is on. The saved `word_wrap` value is left untouched.
- Do not send mouse-tracking, bracketed paste, focus-change, or alternate-screen sequences.
- The main loop must not call `event::read` while the mode is on. Crossterm drops lowercase `ESC [ a/b/c/d`.
- Chrome is ASCII. Borders are `+ - |`. A clipped tab ends with `>`. A modified tab ends with `*`. No `~` in chrome.
- Colors are ANSI named colors: text green, keyword and function light green, string and number cyan, comment blue, selection and chrome white, misspelling light red. Do not send RGB, italic, underline, or reverse.
- F1–F8, Alt, and Ctrl+Shift do not arrive. Spelling stays, opened from the Tools menu. The theme editor is removed from the Settings menu in this mode. Spellcheck stays in Configure.
- Copy and paste stay in the editor buffer. Do not call the OS clipboard while the mode is on.
- Build target for the cartridge is `aarch64-unknown-linux-musl`. Do not build that binary on the Pi.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` pass. If `cargo` fails with `unknown proxy name: 'zcode'`, use `$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo`.

---

### Task 1: Mode switch

**Files:**
- Create: `src/idun.rs`
- Modify: `src/main.rs` (module declaration, `Startup`, `startup_from_args`)
- Modify: `src/config.rs` (`Config.idun`)
- Test: `src/idun.rs` (`mod tests`), `src/config.rs` tests, `src/main.rs` startup tests

**Interfaces:**
- Consumes: nothing
- Produces:
  - `idun::Setting` with `Auto`, `On`, `Off`
  - `idun::Setting::parse(s: &str) -> Self` (`"on"`, `"off"`, anything else including `"auto"` → `Auto`)
  - `idun::active(setting: Setting, term: Option<&str>, force_on: bool, force_off: bool) -> bool`
  - `Config.idun: String` default `"auto"`
  - `Startup::Run { files: Vec<String>, idun: Option<bool> }` where `Some(true)` is `--idun`, `Some(false)` is `--no-idun`, `None` means follow config and `TERM`

- [ ] **Step 1: Write the failing tests**

Add to `src/idun.rs` (the module can be the test file's parent created in step 3; put the tests in the same file):

```rust
#[cfg(test)]
mod tests {
    use super::{active, Setting};

    #[test]
    fn auto_follows_term_vt100_only() {
        assert!(active(Setting::Auto, Some("vt100"), false, false));
        assert!(!active(Setting::Auto, Some("vt100-am"), false, false));
        assert!(!active(Setting::Auto, Some("xterm-256color"), false, false));
        assert!(!active(Setting::Auto, None, false, false));
    }

    #[test]
    fn config_and_flags_override_term() {
        assert!(active(Setting::On, Some("xterm-256color"), false, false));
        assert!(!active(Setting::Off, Some("vt100"), false, false));
        assert!(active(Setting::Off, Some("xterm-256color"), true, false));
        assert!(!active(Setting::On, Some("vt100"), false, true));
        assert!(!active(Setting::Auto, Some("vt100"), true, true));
    }

    #[test]
    fn parse_accepts_on_off_and_treats_the_rest_as_auto() {
        assert_eq!(Setting::parse("on"), Setting::On);
        assert_eq!(Setting::parse("off"), Setting::Off);
        assert_eq!(Setting::parse("auto"), Setting::Auto);
        assert_eq!(Setting::parse("yes"), Setting::Auto);
    }
}
```

In `src/config.rs` tests:

```rust
#[test]
fn missing_idun_key_defaults_to_auto() {
    let cfg: Config = toml::from_str(
        "tab_size = 4\ntheme = \"dark-red\"\nshow_line_numbers = true\nword_wrap = false\n",
    )
    .unwrap();
    assert_eq!(cfg.idun, "auto");
}
```

In `src/main.rs` startup tests, extend the existing `Startup::Run(files)` assertions to `Startup::Run { files, idun: None }`, and add:

```rust
#[test]
fn idun_flags_are_not_filenames() {
    assert_eq!(
        startup_from_args(["--idun", "notes.txt"]),
        Startup::Run {
            files: vec!["notes.txt".into()],
            idun: Some(true),
        }
    );
    assert_eq!(
        startup_from_args(["--no-idun"]),
        Startup::Run {
            files: vec![],
            idun: Some(false),
        }
    );
    assert_eq!(
        startup_from_args(["--", "--idun"]),
        Startup::Run {
            files: vec!["--idun".into()],
            idun: None,
        }
    );
}
```

- [ ] **Step 2: Run the tests and confirm they fail to compile**

Run: `cargo test --lib idun:: -- --test-threads=8`

Expected: compile errors for missing `idun`, `Config.idun`, and the new `Startup` shape.

- [ ] **Step 3: Implement the switch**

`src/idun.rs`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Auto,
    On,
    Off,
}

impl Setting {
    pub fn parse(s: &str) -> Self {
        match s {
            "on" => Self::On,
            "off" => Self::Off,
            _ => Self::Auto,
        }
    }
}

/// `force_off` wins over `force_on`. Both flags together leave the mode off.
pub fn active(setting: Setting, term: Option<&str>, force_on: bool, force_off: bool) -> bool {
    if force_off {
        return false;
    }
    if force_on {
        return true;
    }
    match setting {
        Setting::On => true,
        Setting::Off => false,
        Setting::Auto => term == Some("vt100"),
    }
}
```

`src/main.rs` at the top of the module list: `mod idun;`

`Config` gains `pub idun: String` with default `"auto"` in `Default`. Serde already uses `#[serde(default)]` on the struct, so an old file loads.

Replace `Startup` and `startup_from_args` so `Run` carries `idun: Option<bool>`. Match `--idun` and `--no-idun` before the `other => files.push` arm. `--version` / `-V` still return before a run. `main` passes `idun::active(Setting::parse(&app.config.idun), std::env::var("TERM").ok().as_deref(), force_on, force_off)` into `App` in Task 6. In this task, only parse the flag and store it on `Startup`. Update every existing `Startup::Run(vec)` constructor in `main.rs` tests to the struct form with `idun: None`.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib idun:: -- --test-threads=8` and `cargo test --lib startup_from_args -- --test-threads=8` and `cargo test --lib missing_idun_key -- --test-threads=8`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/idun.rs src/main.rs src/config.rs
git commit -m "$(cat <<'EOF'
feat(idun): detect the C64 terminal from TERM and flags

EOF
)"
```

---

### Task 2: Byte reader

**Files:**
- Modify: `src/idun.rs`
- Test: `src/idun.rs`

**Interfaces:**
- Consumes: nothing from Task 1 beyond the module
- Produces:
  - `idun::Input { held: Vec<u8> }`
  - `Input::new() -> Self`
  - `Input::push(&mut self, byte: u8) -> Vec<crossterm::event::KeyEvent>`
  - `Input::flush(&mut self) -> Option<KeyEvent>` emits a held lone `ESC` when the read times out
  - Key events use `KeyEvent::new(code, modifiers)` and `KeyEventKind::Press`

A lone `0x1B` is Esc once `flush` runs or once the next byte is not `[` or `O`. `ESC [` / `ESC O` plus `a`/`b`/`c`/`d` or `A`/`B`/`C`/`D` is an arrow. Any other third byte drops those three bytes. `0x08` is Backspace. `0x7F` is Delete. `0x09` is Tab. `0x0D` is Enter. `0x01`–`0x1A` is Ctrl+A through Ctrl+Z. `0x20`–`0x7E` is that character with no modifier.

- [ ] **Step 1: Write the failing tests**

```rust
use crossterm::event::{KeyCode, KeyModifiers};

fn codes(bytes: &[u8]) -> Vec<(KeyCode, KeyModifiers)> {
    let mut input = Input::new();
    let mut out = Vec::new();
    for byte in bytes {
        out.extend(input.push(*byte));
    }
    out.into_iter()
        .map(|key| (key.code, key.modifiers))
        .collect()
}

#[test]
fn lowercase_and_uppercase_arrows() {
    assert_eq!(
        codes(b"\x1b[a\x1b[b\x1b[c\x1b[d\x1b[A\x1bOA"),
        vec![
            (KeyCode::Up, KeyModifiers::NONE),
            (KeyCode::Down, KeyModifiers::NONE),
            (KeyCode::Right, KeyModifiers::NONE),
            (KeyCode::Left, KeyModifiers::NONE),
            (KeyCode::Up, KeyModifiers::NONE),
            (KeyCode::Up, KeyModifiers::NONE),
        ]
    );
}

#[test]
fn del_home_tab_and_ctrl_letters() {
    assert_eq!(
        codes(&[0x08, 0x7f, 0x09, 0x11, 0x13, 0x03]),
        vec![
            (KeyCode::Backspace, KeyModifiers::NONE),
            (KeyCode::Delete, KeyModifiers::NONE),
            (KeyCode::Tab, KeyModifiers::NONE),
            (KeyCode::Char('q'), KeyModifiers::CONTROL),
            (KeyCode::Char('s'), KeyModifiers::CONTROL),
            (KeyCode::Char('c'), KeyModifiers::CONTROL),
        ]
    );
}

#[test]
fn lone_escape_flushes_and_a_following_letter_is_kept() {
    let mut input = Input::new();
    assert!(input.push(0x1b).is_empty());
    let esc = input.flush().expect("lone esc");
    assert_eq!(esc.code, KeyCode::Esc);
    assert_eq!(
        codes(b"\x1bz"),
        vec![
            (KeyCode::Esc, KeyModifiers::NONE),
            (KeyCode::Char('z'), KeyModifiers::NONE),
        ]
    );
}

#[test]
fn a_broken_csi_is_dropped() {
    assert!(codes(b"\x1b[x").is_empty());
}
```

- [ ] **Step 2: Run the tests**

Run: `cargo test --lib idun::tests:: -- --test-threads=8`

Expected: FAIL to compile (`Input` missing).

- [ ] **Step 3: Implement `Input`**

Hold at most the two bytes `ESC` and `[` or `O`. On the third byte, map arrows and clear the hold. If `push` sees `ESC` while a lone `ESC` is already held, emit Esc for the held one, then hold the new `ESC`. `flush` emits Esc only when `held == [0x1B]`, then clears `held`.

Ctrl letters: `KeyEvent::new(KeyCode::Char((byte - 1 + b'a') as char), KeyModifiers::CONTROL)` for `0x01..=0x1A`, except `0x09` and `0x0D` are handled before that range as Tab and Enter. `0x08` is inside `0x01..=0x1A` and must be matched first so it stays Backspace and never becomes Ctrl+H.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib idun::tests:: -- --test-threads=8`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/idun.rs
git commit -m "$(cat <<'EOF'
feat(idun): read Commodore cursor keys as arrows

EOF
)"
```

---

### Task 3: Idun chords

**Files:**
- Modify: `src/idun.rs`
- Test: `src/idun.rs`

**Interfaces:**
- Consumes: `KeyCode`, `KeyModifiers`
- Produces: `idun::Chord` and `idun::chord(code: KeyCode, modifiers: KeyModifiers) -> Option<Chord>`

```rust
pub enum Chord {
    Menu,
    Help,
    Comment,
    LatchSelect,
    Dedent,
    LineStart,
    LineEnd,
    PageUp,
    PageDown,
    Redraw,
}
```

Only Ctrl+letter with no other modifier matches. Ctrl+P menu, Ctrl+G help, Ctrl+K comment, Ctrl+B latch, Ctrl+J dedent, Ctrl+U line start, Ctrl+E line end, Ctrl+T page up, Ctrl+D page down, Ctrl+L redraw. Ctrl+Q, Ctrl+S, and the other existing editor chords return `None` so the current match arms keep them.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn idun_chords_leave_the_existing_ctrl_keys_alone() {
    use super::Chord;
    assert_eq!(
        chord(KeyCode::Char('p'), KeyModifiers::CONTROL),
        Some(Chord::Menu)
    );
    assert_eq!(
        chord(KeyCode::Char('k'), KeyModifiers::CONTROL),
        Some(Chord::Comment)
    );
    assert_eq!(
        chord(KeyCode::Char('l'), KeyModifiers::CONTROL),
        Some(Chord::Redraw)
    );
    assert_eq!(chord(KeyCode::Char('q'), KeyModifiers::CONTROL), None);
    assert_eq!(chord(KeyCode::Char('s'), KeyModifiers::CONTROL), None);
    assert_eq!(chord(KeyCode::Char('p'), KeyModifiers::NONE), None);
    assert_eq!(
        chord(KeyCode::Char('p'), KeyModifiers::CONTROL | KeyModifiers::SHIFT),
        None
    );
}
```

- [ ] **Step 2: Run the test**

Run: `cargo test --lib idun_chords_leave -- --test-threads=8`

Expected: FAIL to compile.

- [ ] **Step 3: Implement `chord`**

A single match on `(code, modifiers == CONTROL)`.

- [ ] **Step 4: Run the test**

Run: `cargo test --lib idun_chords_leave -- --test-threads=8`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/idun.rs
git commit -m "$(cat <<'EOF'
feat(idun): map Commodore ctrl chords

EOF
)"
```

---

### Task 4: ANSI theme and ASCII tab text

**Files:**
- Modify: `src/theme.rs`
- Modify: `src/ui/header.rs` (`buffer_tab_name`, `tab_inner_text`, call sites)
- Modify: `src/ui/spans.rs` (spell mark)
- Modify: `src/ui/editor.rs` (pass the spell mark)
- Test: `src/theme.rs`, `src/ui/header.rs`, `src/ui/spans.rs`

**Interfaces:**
- Consumes: `Theme`, `ColorDef::Named`
- Produces:
  - `Theme::idun() -> Theme` with `name == "idun"`
  - `Theme::selection_style`: when `name == "idun"`, `Style::default().fg(Color::White)` and no background
  - `buffer_tab_name(buf, ascii: bool) -> String`
  - `tab_inner_text(name, inner, ascii: bool) -> String` (keep it private; tests in the same module)
  - `paint_line_spans` gains `spell_as_color: bool`. When true, a misspelling sets `style.fg = spell_color` and does not add `Modifier::UNDERLINED`. When false, behavior stays the underline it has today.

`Theme::idun()` named colors: `editor_fg`/`line_number_fg` `"green"`, `keyword`/`function`/`type_name` `"lightgreen"`, `string`/`number` `"cyan"`, `comment` `"blue"`, `header_fg`/`status_fg`/`accent`/`cursor_fg`/`selection_bg` `"white"`, backgrounds `"black"`, `spell_error` `"lightred"`. `selection_bg` is unused while `selection_style` special-cases this theme.

- [ ] **Step 1: Write the failing tests**

In `theme.rs` tests:

```rust
#[test]
fn idun_theme_uses_named_ansi_colors() {
    let theme = Theme::idun();
    assert_eq!(Color::from(&theme.editor_fg), Color::Green);
    assert_eq!(Color::from(&theme.keyword), Color::LightGreen);
    assert_eq!(Color::from(&theme.string), Color::Cyan);
    assert_eq!(Color::from(&theme.comment), Color::Blue);
    assert_eq!(Color::from(&theme.spell_error), Color::LightRed);
    assert_eq!(theme.selection_style().fg, Some(Color::White));
    assert_eq!(theme.selection_style().bg, None);
}
```

In `header.rs` tests, pass `false` for `ascii` at every existing `buffer_tab_name` / `tab_inner_text` call so those tests keep the bullet and ellipsis. Add:

```rust
#[test]
fn ascii_tabs_use_star_and_angle() {
    let mut buf = crate::buffer::Buffer::new();
    buf.is_modified = true;
    assert_eq!(buffer_tab_name(&buf, true), "untitled*");
    let inner = tab_inner_text("very-long-filename.rs*", 9, true);
    assert!(inner.ends_with('*'), "{inner}");
    assert!(inner.contains('>'), "{inner}");
    assert!(!inner.contains('…'), "{inner}");
}
```

In `spans.rs` tests, add a call with `spell_as_color: true` over the bytes of `"teh"` inside `"say teh"` and assert the span's foreground is the spell color and `UNDERLINED` is absent. Update the existing call to pass `false`.

- [ ] **Step 2: Run the tests**

Run: `cargo test --lib idun_theme_uses_named -- --test-threads=8`

Expected: FAIL to compile.

- [ ] **Step 3: Implement the theme, the tab text, and the spell mark**

`selection_style`:

```rust
pub fn selection_style(&self) -> Style {
    if self.name == "idun" {
        Style::default().fg(Color::White)
    } else {
        Style::default().bg(Color::from(&self.selection_bg))
    }
}
```

`paint_line_spans`: add the bool after `spell_color`. The misspelling branch:

```rust
if misspellings.iter().any(|range| range.contains(&abs_byte)) {
    style = if spell_as_color {
        style.fg(spell_color)
    } else {
        style
            .add_modifier(Modifier::UNDERLINED)
            .underline_color(spell_color)
    };
}
```

`editor.rs` passes `false` in this task so it compiles before `App.idun` exists. Task 5 changes that argument to `app.idun`.

`tab_inner_text` treats a name ending in `•` or `*` as modified. The clip character is `…` when `ascii` is false and `>` when `ascii` is true. One column, not three dots.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib idun_theme_uses_named -- --test-threads=8` and `cargo test --lib ascii_tabs_use_star -- --test-threads=8` and `cargo test --lib spans:: -- --test-threads=8`

Expected: PASS. Existing header tab tests still pass.

- [ ] **Step 5: Commit**

```bash
git add src/theme.rs src/ui/header.rs src/ui/spans.rs src/ui/editor.rs
git commit -m "$(cat <<'EOF'
feat(idun): paint ANSI colors and ASCII tab labels

EOF
)"
```

---

### Task 5: App flag, startup sequences, and the byte loop

**Files:**
- Modify: `src/app.rs` (`App` fields, `App::new` signature)
- Modify: `src/main.rs` (`main`, `run_app` wait loop)
- Test: a `main.rs` test that builds `App` with the flag

**Interfaces:**
- Consumes: `idun::active`, `idun::Input`, `Theme::idun`
- Produces:
  - `App::new(initial_files: &[String], idun: bool)`
  - `App.idun: bool`
  - `App.select_latched: bool` (starts false)
  - `App.redraw_all: bool` (starts false)
  - While `app.idun` is true, `run_app` reads stdin bytes through `idun::Input` and never calls `event::read`

`App::new` callers in tests gain `false` as the second argument. When `idun` is true, replace `self.theme` with `Theme::idun()` after the registry load, and set `self.config.word_wrap = true` without calling `config.save()`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn idun_app_wraps_and_uses_the_ansi_theme_without_saving() {
    let mut app = App::new(&[], true);
    assert!(app.idun);
    assert!(app.config.word_wrap);
    assert_eq!(app.theme.name, "idun");
    assert!(!app.select_latched);
    assert!(!app.redraw_all);
}
```

This test does not prove the config file was not written. `App::new` must not call `Config::save`. Say that in a comment above the assignment.

- [ ] **Step 2: Run the test**

Run: `cargo test --lib idun_app_wraps -- --test-threads=8`

Expected: FAIL to compile.

- [ ] **Step 3: Implement startup and the read loop**

`main`:

```rust
let Startup::Run { files, idun: flag } = startup_from_args(std::env::args().skip(1)) else {
    println!("rust-edit {}", env!("CARGO_PKG_VERSION"));
    return Ok(());
};
let preview = Config::load();
let idun_on = idun::active(
    idun::Setting::parse(&preview.idun),
    std::env::var("TERM").ok().as_deref(),
    flag == Some(true),
    flag == Some(false),
);
enable_raw_mode()?;
let mut stdout = stdout();
if idun_on {
    // No alternate screen, mouse, focus, or bracketed paste.
} else {
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableFocusChange,
        EnableBracketedPaste
    )?;
}
```

On the way out, if `idun_on`: `terminal.clear()?`, then `disable_raw_mode()?`. Do not send `LeaveAlternateScreen` or `DisableMouseCapture`. If not idun, keep the current shutdown sequence.

In the `'wait` loop, when `app.idun`:

```rust
let mut input = idun::Input::new(); // construct once next to cursor_blink_on
```

Replace the `event::poll` / `event::read` pair with: poll the same timeout; on readiness, read one byte from `std::io::stdin()` and `input.push` it, repeating while `event::poll(Duration::ZERO)` is true. On timeout, `input.flush()` and, if it returns Esc, handle that key. Feed the resulting `Event::Key` values through the existing `for event in events` body. Ignore the mouse arm by never producing mouse events. Once per outer-loop draw, if `crossterm::terminal::size()` differs from the last size, handle it the way `Event::Resize` is handled today (the current arm is empty; ratatui sees the new size on the next `draw`).

Before `terminal.draw`, if `app.redraw_all` { `terminal.clear()?; app.redraw_all = false; }`.

`editor.rs` spell call passes `app.idun` as `spell_as_color`.

Update every `App::new(&..)` in the crate to `App::new(&.., false)`.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib idun_app_wraps -- --test-threads=8` and `cargo test --lib -- --test-threads=8`

Expected: PASS. The full lib suite must stay green because every `App::new` call was updated.

- [ ] **Step 5: Commit**

```bash
git add src/app.rs src/main.rs src/ui/editor.rs
git commit -m "$(cat <<'EOF'
feat(idun): start the C64 session without mouse or the alt screen

EOF
)"
```

---

### Task 6: Key actions

**Files:**
- Modify: `src/main.rs` (the Ctrl match and the arrow arms)
- Modify: `src/app.rs` if line-start / line-end helpers are missing; `Buffer` already has `move_home` and `move_end`
- Test: `src/main.rs` tests that call the key handler

**Interfaces:**
- Consumes: `idun::chord`, `App.idun`, `App.select_latched`, `App.redraw_all`, `Buffer::move_home`, `Buffer::move_end`, `Buffer::dedent`, `Buffer::clear_selection`
- Produces: the behavior below, only when `app.idun` is true

When `app.idun` and `idun::chord` returns a value, inside the existing Ctrl match, before the `_ => {}` arm:

| Chord | Call |
| --- | --- |
| Menu | `app.open_menu("File")` |
| Help | `app.open_help()` |
| Comment | `app.toggle_line_comment()` |
| LatchSelect | `app.select_latched = !app.select_latched` |
| Dedent | `app.active_buffer_mut().dedent(app.config.tab_size)` |
| LineStart | `move_home(false)` |
| LineEnd | `move_end(false)` |
| PageUp | same body as `KeyCode::PageUp` with `extend = false` |
| PageDown | same body as `KeyCode::PageDown` with `extend = false` |
| Redraw | `app.redraw_all = true` |

Arrow, Home, and End `extend` becomes:

```rust
let extend = key.modifiers.contains(KeyModifiers::SHIFT)
    || (app.idun && app.select_latched);
```

`KeyCode::Esc` also sets `app.select_latched = false`. `KeyCode::Char` that inserts a character sets `app.select_latched = false` before `insert_char`. Ctrl+C still copies; it does not clear the latch.

`panel_key_reaches_global`: when `app.idun`, also return true for Ctrl+G, Ctrl+Q, and Ctrl+L so a focused list does not swallow help, quit, or redraw.

- [ ] **Step 1: Write the failing test**

Construct `App::new(&[], true)`, put `"hello\n"` in the buffer, and drive the same key function the Ctrl match uses. If that match is inside `run_app` and not callable, extract `fn idun_ctrl(app: &mut App, code: KeyCode) -> bool` that returns true when it handled a chord, and call it from the Ctrl match when `app.idun`.

```rust
#[test]
fn idun_ctrl_l_requests_a_full_redraw() {
    let mut app = App::new(&[], true);
    assert!(idun_ctrl(&mut app, KeyCode::Char('l')));
    assert!(app.redraw_all);
    assert!(!idun_ctrl(&mut app, KeyCode::Char('q')));
}

#[test]
fn idun_latch_extends_the_next_arrow() {
    let mut app = App::new(&[], true);
    app.active_buffer_mut().insert_char('a');
    app.active_buffer_mut().insert_char('b');
    app.active_buffer_mut().move_home(false);
    assert!(idun_ctrl(&mut app, KeyCode::Char('b')));
    assert!(app.select_latched);
    let extend = app.idun && app.select_latched;
    app.active_buffer_mut().move_cursor(1, extend);
    assert!(app.active_buffer().selection.is_some());
}
```

`idun_ctrl` for `'q'` returns false so `request_quit` stays in the existing arm.

- [ ] **Step 2: Run the tests**

Run: `cargo test --lib idun_ctrl_l_requests -- --test-threads=8`

Expected: FAIL to compile.

- [ ] **Step 3: Implement `idun_ctrl` and the extend flag**

Wire it as specified above. Page up and page down should call the existing buffer methods with `extend: false` and the current `editor_visible_lines`, including the word-wrap branch already in the PageUp arm. Duplicating that branch inside `idun_ctrl` is acceptable; extracting a shared `fn page(app, down, extend)` is better if both call sites use it.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib idun_ -- --test-threads=8`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/main.rs src/app.rs
git commit -m "$(cat <<'EOF'
feat(idun): bind the Commodore ctrl chords

EOF
)"
```

---

### Task 7: Full-screen lists and popups

**Files:**
- Modify: `src/main.rs` (`ui`, `handle_panel_key`)
- Modify: popup rect functions listed below
- Test: `src/main.rs` and one rect test per popup file that already has tests

**Interfaces:**
- Consumes: `App.idun`
- Produces: when `app.idun` and either side panel is open, that panel is painted on `f.area()` and the editor, menu, find bar, and status row are not painted. Esc closes the panel (`close_side`) instead of only clearing `panel_focus`. After `activate_focused_list` in this mode, close the panel. Popup rects below return the full `area` when a new `idun: bool` argument is true.

Rect functions, each gaining `idun: bool` and returning `area` unchanged when it is true:

- `ui/popups/confirm.rs` `confirm_rect`
- `ui/popups/reload.rs` the rect helper used by `render`
- `ui/popups/help.rs` `help_rect`
- `ui/popups/configure.rs` `configure_rect`
- `ui/popups/file_dialog.rs` `file_dialog_rect`
- `ui/popups/file_browser.rs` `file_browser_rect`
- `ui/popups/dictionary.rs` `dictionary_rect` and `editor_rect`
- `ui/popups/spelling.rs` the `Rect::new` helper used by `render`
- `ui/popups/project_folder.rs` the rect used by `render`

Do not change `themes.rs`. The theme editor cannot be opened in this mode (Task 8).

Word count: in `compute_and_show_word_count`, when `self.idun`, set `self.format_status` to the count text and return without setting `show_word_count`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn idun_panel_covers_the_terminal_and_esc_closes_it() {
    use crate::ui::side_panel::{PanelKind, Side};
    let mut app = App::new(&[], true);
    app.symbol_override = Some(sample_symbols());
    app.toggle_symbol_list(PanelKind::Functions);
    assert_eq!(app.left_panel, Some(PanelKind::Functions));
    let esc = crossterm::event::KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
    handle_panel_key(&esc, &mut app);
    assert!(app.left_panel.is_none());
    assert!(app.panel_focus.is_none());
}
```

`sample_symbols` already exists in `main.rs` tests. If `toggle_symbol_list` does not focus the panel, the test should call `app.focus_side(Side::Left)` first. Esc must close it either way when `app.idun`.

In `help.rs` tests:

```rust
#[test]
fn idun_help_rect_is_the_whole_terminal() {
    let area = Rect::new(0, 0, 80, 24);
    assert_eq!(help_rect(area, true), area);
    assert_ne!(help_rect(area, false), area);
}
```

Add the same assertion for `configure_rect`, `file_dialog_rect`, `dictionary_rect`, and `file_browser_rect`.

- [ ] **Step 2: Run the tests**

Run: `cargo test --lib idun_panel_covers -- --test-threads=8`

Expected: FAIL (`help_rect` arity, Esc leaves the panel open).

- [ ] **Step 3: Implement the geometry**

At the start of `ui`, after `let area = f.area()`. A quit confirm or another popup must still paint, so this early path runs only when no popup is open (`app.popup_focus()` is `None`, `show_help` is false, and the confirm and reload flags are clear):

```rust
if app.idun && !idun_popup_open(app) {
    if let Some((side, kind)) = idun_open_panel(app) {
        app.panel_focus = Some(side);
        let full = area;
        match side {
            Side::Left => app.left_panel_area.set(full),
            Side::Right => app.right_panel_area.set(full),
        }
        render_side_panel(f, app, full, side, kind);
        return;
    }
}
```

`idun_popup_open` is true when `popup_focus()` is set, help is showing, the unsaved-changes confirm is showing, or the reload prompt is showing. Those screens are the full-terminal popups from the rect changes below, drawn by the existing popup calls later in `ui`.

`idun_open_panel` returns the focused side if it has a panel, otherwise the left panel, otherwise the right. One list on screen. Opening a symbol list while the other side is occupied should `close_side` the other side inside `toggle_symbol_list` when `self.idun`.

`handle_panel_key` Esc:

```rust
KeyCode::Esc => {
    if app.idun {
        app.select_latched = false;
        app.close_side(side);
    } else {
        app.panel_focus = None;
    }
}
```

`KeyCode::Enter => { app.activate_focused_list(); if app.idun { app.close_side(side); } }`

`activate_focused_list` may clear `panel_focus` before `close_side`. Call `close_side(side)` with the `side` captured at the start of `handle_panel_key`.

Each rect function:

```rust
pub fn help_rect(area: Rect, idun: bool) -> Rect {
    if idun {
        return area;
    }
    // existing centered math
}
```

Update every call. Existing tests that call `help_rect(area)` pass `false`.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib idun_panel_covers -- --test-threads=8` and `cargo test --lib idun_help_rect -- --test-threads=8` and `cargo test --lib -- --test-threads=8`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/main.rs src/app.rs src/ui/popups
git commit -m "$(cat <<'EOF'
feat(idun): give lists and popups the whole screen

EOF
)"
```

---

### Task 8: Menus, help text, borders, and the Find hint

**Files:**
- Modify: `src/ui/header.rs` (menu item functions, dropdown render)
- Modify: `src/main.rs` (`handle_menu_action`)
- Modify: `src/ui/popups/help.rs`
- Modify: `src/ui/find.rs`
- Modify: every `Block::bordered()` / `Block::default().borders` call site under `src/ui/` and `src/main.rs`
- Test: `src/ui/header.rs`, `src/ui/popups/help.rs`

**Interfaces:**
- Consumes: `App.idun`
- Produces:
  - `menu_items(name: &str, idun: bool) -> Vec<String>`
  - `dispatch_label(label: &str) -> &str` returns the text before `" ("`
  - `handle_menu_action` matches `dispatch_label`, not a numeric index
  - `idun::ASCII_BORDER: ratatui::symbols::border::Set`
  - Help body when `app.idun` is the Commodore table, not the Alt/F-key table

Idun menu labels:

- File: `"Save As"` with no chord. Other File labels stay.
- Tools: `"Word Count"`, `"Toggle Word Wrap"`, `"Toggle Comment (Ctrl+K)"`, `"Spelling"`. Spellcheck, Dictionary, Function List, Variables List, Find, and Format stay.
- Settings: `"Configure..."`, `"Help (Ctrl+G)"`. No `"Themes..."`.

`dispatch_label("Help (F1)")` and `dispatch_label("Help (Ctrl+G)")` both yield `"Help"`. `handle_menu_action` matches `"Help"` → `open_help`, `"Themes"` → `open_themes`, `"Spelling"` → `open_spelling`, and the other current items by the same stem. Adding or removing Themes then cannot point Help at `open_themes`.

`ASCII_BORDER` fields are all `"+"` for corners and junctions, `"-"` for horizontal, `"|"` for vertical. Where a `Block` is built and `app.idun` is true, call `.border_set(idun::ASCII_BORDER)`.

Find hint when `app.idun`, one line, at most 80 columns:

```text
Tab: field  n/N: move  r: replace  Esc: close
```

The `«` hint stays for the normal mode.

Help when `app.idun` is one page. Rows, in order: the key table from the spec (arrows, `←` Esc, DEL backspace, HOME delete, STOP copy, Ctrl+I tab, Ctrl+B selection, Ctrl+K comment, Ctrl+P menu, Ctrl+G help, Ctrl+L redraw, Ctrl+Q quit, Ctrl+S save, Ctrl+F find, Ctrl+Z undo, Ctrl+Y redo, Ctrl+X/C/V cut copy paste, Ctrl+U/E line start and end, Ctrl+T/D page, Ctrl+J dedent, Ctrl+N/O/W tab commands). Then one row each: Save As, word wrap, format, spelling, and the dictionary are on the menus. F1–F8 and Alt do not arrive.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn idun_settings_menu_has_no_themes_entry() {
    let items = menu_items("Settings", true);
    assert!(items.iter().any(|item| item.starts_with("Help")));
    assert!(!items.iter().any(|item| item.contains("Themes")));
    assert!(menu_items("Settings", false).iter().any(|item| item.contains("Themes")));
}

#[test]
fn menu_stems_ignore_the_chord_suffix() {
    assert_eq!(dispatch_label("Help (F1)"), "Help");
    assert_eq!(dispatch_label("Help (Ctrl+G)"), "Help");
    assert_eq!(dispatch_label("Save As"), "Save As");
}
```

Help test: render or build the row list for idun and assert it contains `"Ctrl+K"` and `"Spelling"` and does not contain `"F7"` or `"Alt+F"`.

- [ ] **Step 2: Run the tests**

Run: `cargo test --lib idun_settings_menu -- --test-threads=8`

Expected: FAIL to compile.

- [ ] **Step 3: Implement labels, dispatch, borders, Find, and help**

Change `menu_items` / `menu_len` / the dropdown renderer to take `idun`. Call sites pass `app.idun`.

Replace the `(menu, idx)` match with `dispatch_label(items[idx])`.

Run `rg -n "Block::bordered|borders\\(" src` and add `.border_set(idun::ASCII_BORDER)` on each block that is drawn while `app.idun` is true. Blocks drawn with no `App` in scope take an `idun: bool` parameter from their render function.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib idun_settings_menu -- --test-threads=8` and `cargo test --lib menu_stems_ignore -- --test-threads=8` and `cargo test --lib -- --test-threads=8`

Expected: PASS. The existing `file_menu_lists_project_items_between_open_and_save` test calls `file_menu_items(false)` and still expects `"Save As (Ctrl+Alt+S)"`.

- [ ] **Step 5: Commit**

```bash
git add src/ui/header.rs src/ui/popups/help.rs src/ui/find.rs src/ui src/main.rs src/idun.rs
git commit -m "$(cat <<'EOF'
feat(idun): show Commodore menus, help, and ASCII borders

EOF
)"
```

---

### Task 9: Clipboard bypass, docs, and the cartridge build note

**Files:**
- Modify: `src/app.rs` (`copy_selection_or_line`, `paste`, `cut`)
- Modify: `AGENTS.md` (the Idun bullet)
- Modify: `README.md` (a short "Idun cartridge" subsection under requirements or shortcuts)
- Test: `src/app.rs` or `src/main.rs`

**Interfaces:**
- Consumes: `App.idun`, the in-memory paste buffer the editor already keeps for an internal copy
- Produces: while `app.idun`, cut, copy, and paste do not call `ClipboardWrapper`

Read `copy_selection_or_line` and `paste` before editing. Keep the in-editor yank buffer they already update. Skip only the `clipboard` read and write when `self.idun`.

`AGENTS.md` bullet that says the mode is not built yet: replace it with a pointer that the mode lives in `src/idun.rs` and the design is `docs/superpowers/specs/2026-11-28-idun-compat-design.md`. Keep the behavioral summary that is already there.

`README.md` gains a short subsection, not a link to AGENTS.md or the design spec:

```markdown
### Commodore 64 through an Idun cartridge

On the cartridge's terminal (`TERM=vt100`), rust-edit switches to a 24-row layout by itself. The binary has to be built for the Pi:

```bash
cargo build --release --target aarch64-unknown-linux-musl
```

Copy `target/aarch64-unknown-linux-musl/release/rust-edit` to `~/.local/bin/rust-edit` on the cartridge. F1 through F8 do not reach the program. Help is Ctrl+G. The menus are Ctrl+P.
```

Do not check the todo box. The C64 test list in the spec is still a manual pass.

- [ ] **Step 1: Write the failing test**

If paste currently appends to an internal string before touching the clipboard, assert that string changes and the clipboard type is not constructed. A direct test:

```rust
#[test]
fn idun_copy_does_not_require_a_display() {
    let mut app = App::new(&[], true);
    app.active_buffer_mut().insert_char('a');
    app.active_buffer_mut().select_all();
    app.copy_selection_or_line();
    app.active_buffer_mut().move_end(false);
    app.paste();
    let text = app.active_buffer().rope.to_string();
    assert!(text.contains('a'));
}
```

Tighten this after reading `paste`: the second `a` must come from the internal buffer. If `paste` with an empty internal buffer and a failed clipboard inserts nothing, the assertion is `assert_eq!(text.matches('a').count(), 2)` only when copy stored the slice. Match the real internal field name.

- [ ] **Step 2: Run the test**

Run: `cargo test --lib idun_copy_does_not -- --test-threads=8`

Expected: FAIL if copy returns early without storing, or PASS already if the internal buffer is updated before the clipboard call. If it passes before the edit, still skip the clipboard call so a missing Wayland socket cannot block the paste path. Confirm by reading the function that the clipboard call is behind `if !self.idun`.

- [ ] **Step 3: Implement the bypass and the docs**

As specified.

- [ ] **Step 4: Format, lint, and test**

Run:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test --lib -- --test-threads=8
```

Expected: all three succeed.

- [ ] **Step 5: Commit**

```bash
git add src/app.rs AGENTS.md README.md
git commit -m "$(cat <<'EOF'
feat(idun): keep cut and paste inside the editor on the cartridge

EOF
)"
```

---

## Spec coverage

| Spec section | Task |
| --- | --- |
| How the mode turns on | Task 1, Task 5 |
| Session word wrap, ANSI theme, no config write | Task 4, Task 5 |
| Byte reader and arrow sequences | Task 2, Task 5 |
| Key table and selection latch | Task 3, Task 6 |
| ASCII chrome, tabs, borders, Find hint | Task 4, Task 8 |
| Spellcheck stays, red text, no underline | Task 4, Task 7, Task 8 |
| Full-screen lists and popups, word count on the status line | Task 7 |
| Theme editor absent, other menus present | Task 8 |
| Redraw on Ctrl+L, clear on exit, no alt screen | Task 5, Task 6 |
| Clipboard stays internal | Task 9 |
| musl build command | Task 9 README |
| C64 manual test list | Not automated. Run it from the spec after the musl binary is copied over. |

## Manual check after the musl binary is on the cartridge

Build on the workstation, not the Pi:

```bash
rustup target add aarch64-unknown-linux-musl
cargo build --release --target aarch64-unknown-linux-musl
scp target/aarch64-unknown-linux-musl/release/rust-edit idun@192.168.100.39:~/.local/bin/rust-edit
```

On the Commodore session, run `rust-edit` with no flag. Walk the test list at the bottom of `docs/superpowers/specs/2026-11-28-idun-compat-design.md`. From this PC, `rust-edit --idun` is the stand-in and will not show the real font or the real key codes.
