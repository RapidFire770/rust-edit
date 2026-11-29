# Idun First-Run Bugfix Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make selection, button focus, and help usable on the C64 Ultimate's software 80-column terminal, and stop painting bytes that terminal draws as PETSCII garbage.

**Architecture:** Crossterm 0.29 turns every named color into a 256-color sequence (`ESC [ 38 ; 5 ; n m`). The cartridge ignores 256-color and truecolor, so green, white, and bright green never leave the default color. An Idun-only draw path emits the classic SGR indexes from the design spec instead. Focus that cannot be a color becomes a `>` in the gap before the selected button, and the hardware cursor is moved onto that mark because this terminal ignores cursor-hide. Help gains the selection latch and the one free chord that can switch tabs.

**Tech Stack:** Rust 2021, ratatui 0.30, crossterm 0.29, the existing `src/idun.rs` byte reader. No new crate.

## Global Constraints

- ASCII chrome only. A `…`, `—`, `→`, or `←` in a label is three bytes the cartridge draws as PETSCII.
- Colors on the wire are SGR 30–37 and 90–97. No `38;5`, no `38;2`, no background, no reverse, no underline.
- Palette from the design spec: text 32, keyword and function 92, string and number 36, comment 34, selection and caret 97, misspelling 91.
- The hardware cursor cannot be hidden. Park it. Do not send DECTCEM and expect it to work.
- Ctrl+R is the only unused Ctrl letter. It cycles to the next tab and wraps. There is no previous-tab chord.
- Help stays one page on 80×24. The Idun body is 21 rows (`help_body_area` on a 24-row terminal).
- Desktop behavior stays. The `>` mark, Up/Down on a button row, and classic SGR exist only when `app.idun` is set.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` pass. Tests are `cargo test`.

## What the photos and the code showed

The Browse button is the literal `"[ Browse… ]"` in `src/ui/popups/file_dialog.rs`. `…` is U+2026 (`E2 80 A6`). The cartridge draws those three bytes as graphics, which is the junk inside `[ Browse ]` in the first photo.

Button focus is stored and moved. `handle_file_dialog_key` already cycles `file_dialog_selected` on Left, Right, and Tab. The selected style is accent plus bold, and accent is `Color::White`. Ratatui documents that as SGR 97. Crossterm's `Colored` impl writes it as `38;5;15`. The same thing happens to green (`38;5;10`), cyan, and blue. The design spec says those sequences are ignored. Every widget is therefore the terminal's default green, so a selected button looks like the others. Up and Down on that dialog hit `_ => {}`, so two of the four cursor keys do nothing. Left and Right do not move the path caret. The caret is pinned at the end of the path (`field_spans` is called with `path_input.chars().count()`).

Selection works the same way. Ctrl+B toggles `App.select_latched` (`idun_ctrl`). Arrows then pass `extend: true`. `Theme::selection_style` for Idun is `Color::White` with no background, which is also `38;5;15` and is dropped. The range is real and invisible. Help compresses this to `Ctrl+B / Ctrl+K` and `Selection / comment`, which does not say to press Ctrl+B before the arrows. Shift plus a cursor key is the other direction on this keyboard and is not a selection chord. Backspace and Delete already remove a selection in `Buffer` once one exists.

The blinking block in a menu is the hardware cursor. `compute_cursor_position` returns `None` while a menu or popup is open, and the run loop calls `hide_cursor`. This terminal does not honor that, so the cursor stays on the last editor cell and blinks on top of the popup. The menu's own `>` is the one focus mark that does not depend on color, which is why the File menu in the second photo shows `>` on Open.

There is no key that changes the active tab. `App::switch_tab` is only called from a test. Desktop help lists `Alt+1..9`. Alt never arrives here. Ctrl+R (`0x12`) is the only Ctrl letter not already bound.

The extra border fragments in the File menu did not come back on later runs. The menu rect is one 26-column box of `+ - |`, so those fragments were not a second border in the layout. A 256-color sequence the parser did not fully consume, or a frame that did not match the screen, fits a one-off. No separate border change. Task 1 stops sending `38;5` and `38;2`. Ctrl+L remains the way to repaint after Shift+CLR.

---

### Task 1: Classic SGR for the Idun frame

**Files:**
- Modify: `src/idun.rs`
- Modify: `src/main.rs` (construct the terminal backend)
- Test: `src/idun.rs` (`#[cfg(test)]` module)

**Interfaces:**
- Consumes: ratatui `Cell` and `Color` from the normal widgets. Widgets keep using `Color::Green`, `Color::White`, and the rest of `Theme::idun`.
- Produces: `idun::classic_fg(Color) -> &'static str` and `idun::write_cells(w, cells) -> io::Result<()>`. `classic_fg` is the only color encoding the Idun backend may write.

- [ ] **Step 1: Write the failing test**

Add this to the test module in `src/idun.rs`. The imports are `ratatui::buffer::Cell`, `ratatui::style::Color`, and `std::io::Write` is already available through the function under test.

```rust
#[test]
fn classic_fg_is_the_spec_indexes() {
    use ratatui::style::Color;
    assert_eq!(super::classic_fg(Color::Green), "32");
    assert_eq!(super::classic_fg(Color::LightGreen), "92");
    assert_eq!(super::classic_fg(Color::Cyan), "36");
    assert_eq!(super::classic_fg(Color::Blue), "34");
    assert_eq!(super::classic_fg(Color::White), "97");
    assert_eq!(super::classic_fg(Color::LightRed), "91");
    assert_eq!(super::classic_fg(Color::Black), "30");
    assert_eq!(super::classic_fg(Color::Rgb(1, 2, 3)), "32");
    assert_eq!(super::classic_fg(Color::Indexed(15)), "32");
}

#[test]
fn write_cells_emits_classic_sgr_only() {
    use ratatui::buffer::Cell;
    use ratatui::style::Color;
    let mut cell = Cell::default();
    cell.set_symbol("A");
    cell.fg = Color::White;
    cell.bg = Color::Black;
    let mut out = Vec::new();
    super::write_cells(&mut out, [(0, 0, &cell)]).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("\u{1b}[97m"), "{text}");
    assert!(text.contains('A'), "{text}");
    assert!(!text.contains("38;5"), "{text}");
    assert!(!text.contains("38;2"), "{text}");
    assert!(!text.contains("48;"), "{text}");
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib idun::tests::classic_fg_is_the_spec_indexes -- --exact`

Expected: FAIL. `classic_fg` is not defined.

- [ ] **Step 3: Write the encoder and use it for the Idun terminal**

In `src/idun.rs`:

```rust
pub fn classic_fg(color: ratatui::style::Color) -> &'static str {
    use ratatui::style::Color;
    match color {
        Color::Reset => "39",
        Color::Black => "30",
        Color::Red => "31",
        Color::Green => "32",
        Color::Yellow => "33",
        Color::Blue => "34",
        Color::Magenta => "35",
        Color::Cyan => "36",
        Color::Gray => "37",
        Color::DarkGray => "90",
        Color::LightRed => "91",
        Color::LightGreen => "92",
        Color::LightYellow => "93",
        Color::LightBlue => "94",
        Color::LightMagenta => "95",
        Color::LightCyan => "96",
        Color::White => "97",
        Color::Rgb(_, _, _) | Color::Indexed(_) => "32",
    }
}

pub fn write_cells<'a, W, I>(writer: &mut W, cells: I) -> std::io::Result<()>
where
    W: std::io::Write,
    I: IntoIterator<Item = (u16, u16, &'a ratatui::buffer::Cell)>,
{
    use std::io::Write;
    let mut fg = "";
    let mut bold = false;
    let mut last: Option<(u16, u16)> = None;
    for (x, y, cell) in cells {
        let continuous = matches!(last, Some((px, py)) if y == py && x == px + 1);
        if !continuous {
            write!(writer, "\u{1b}[{};{}H", y + 1, x + 1)?;
        }
        last = Some((x, y));
        let next_bold = cell.modifier.contains(ratatui::style::Modifier::BOLD);
        if next_bold != bold {
            writer.write_all(if next_bold { b"\u{1b}[1m" } else { b"\u{1b}[22m" })?;
            bold = next_bold;
        }
        let next_fg = classic_fg(cell.fg);
        if next_fg != fg {
            write!(writer, "\u{1b}[{next_fg}m")?;
            fg = next_fg;
        }
        writer.write_all(cell.symbol().as_bytes())?;
    }
    writer.write_all(b"\u{1b}[0m")?;
    Ok(())
}
```

`Rgb` and `Indexed` return `"32"` so a stray theme color cannot put `38;2` or `38;5` on the wire. Background is not written. Reverse and underline are not written.

Add `AnsiBackend` in `src/idun.rs` that owns the stdout `Write` the process already uses. Implement `ratatui::backend::Backend` by calling the same crossterm cursor, clear, size, and flush commands `CrosstermBackend` calls, and implement `draw` as `write_cells`. In `src/main.rs`, when `idun_on` is true, build `Terminal::new(idun::AnsiBackend::new(stdout))?` instead of `CrosstermBackend`. The non-Idun path stays `CrosstermBackend`.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib idun::`

Expected: PASS, including the two new tests and the existing reader tests.

- [ ] **Step 5: Commit**

```bash
git add src/idun.rs src/main.rs
git commit -m "fix(idun): emit classic SGR instead of 256-color"
```

---

### Task 2: A `>` on the selected button, and cursor keys that move it

**Files:**
- Modify: `src/ui/button.rs`
- Modify: `src/ui/popups/file_dialog.rs`
- Modify: `src/ui/popups/confirm.rs`
- Modify: `src/ui/popups/reload.rs`
- Modify: `src/ui/popups/file_browser.rs`
- Modify: `src/ui/popups/project_folder.rs`
- Modify: `src/ui/popups/spelling.rs` (footer only; the suggestion rows already paint `>`)
- Modify: `src/ui/popups/configure.rs` (footer only; the setting rows already paint `>`)
- Modify: `src/ui/popups/dictionary.rs` (footer buttons)
- Modify: `src/main.rs` (`handle_file_dialog_key`, `handle_confirm_key`, `handle_reload_key`)
- Test: `src/ui/button.rs`

**Interfaces:**
- Consumes: the existing selected index (`file_dialog_selected`, `confirm_selected`, `reload_selected`, `browser_button_selected`, and the spelling/configure/dictionary button index).
- Produces: `button::idun_button_line(labels: &[&str], selected: Option<usize>, theme: &Theme) -> Line<'static>`. The `>` replaces the space immediately before the selected label. Gaps stay 2 leading columns and 3 between labels, so `ButtonRow::button_x_ranges` does not change.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn idun_button_line_marks_the_selected_label() {
    use crate::theme::Theme;
    let line = idun_button_line(
        &["[ Open ]", "[ Browse ]", "[ Cancel ]"],
        Some(1),
        &Theme::idun(),
    );
    let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
    assert_eq!(text, "  [ Open ]  >[ Browse ]   [ Cancel ]");
    assert!(!text.contains('…'));
}
```

The middle gap is three columns: two spaces and `>`. The first label keeps the two-space indent. The third keeps a three-space gap.

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib ui::button::button_row_tests::idun_button_line_marks_the_selected_label -- --exact`

Expected: FAIL. `idun_button_line` is not defined.

- [ ] **Step 3: Paint the mark and honor Up/Down**

Implement `idun_button_line` in `src/ui/button.rs` as the test describes. Selected label and its `>` use `Style::default().fg(Color::White)`. The other labels use `Style::default().fg(Color::from(&theme.editor_fg))`. Do not add bold and do not set a background.

When `app.idun` is set, the popup renders listed above call `idun_button_line` instead of `ButtonRow::render` / `ButtonGroup::render`. Desktop renders stay on those methods.

In `file_dialog::button_labels`, the Browse label becomes `"[ Browse ]"` for every caller. The ellipsis is the bug in the photo, and the desktop button does not need it either. Update the comment above the function. Hit-test ranges use `chars().count()`, so dropping one character is safe.

In `handle_file_dialog_key`, `handle_confirm_key`, and `handle_reload_key`, when `app.idun` is set, `KeyCode::Up` does what `Left` already does and `KeyCode::Down` does what `Right` already does. Do not add that to the file browser or the project picker. Those screens use Up and Down to move the list. Tab already reaches their buttons.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib ui::button:: file_dialog:: confirm:: reload::`

Expected: PASS. Fix any test that still expects `"[ Browse… ]"`.

- [ ] **Step 5: Commit**

```bash
git add src/ui/button.rs src/ui/popups/file_dialog.rs src/ui/popups/confirm.rs \
  src/ui/popups/reload.rs src/ui/popups/file_browser.rs src/ui/popups/project_folder.rs \
  src/ui/popups/spelling.rs src/ui/popups/configure.rs src/ui/popups/dictionary.rs src/main.rs
git commit -m "fix(idun): mark the selected dialog button with >"
```

---

### Task 3: Park the cursor on the focus mark

**Files:**
- Modify: `src/main.rs` (`run_app` cursor block, new `idun_focus_cursor`)
- Test: `src/main.rs` cursor tests

**Interfaces:**
- Consumes: `button::idun_button_line` geometry, which matches `ButtonRow::button_x_ranges`. Menu geometry is `header::dropdown_rect`.
- Produces: `idun_focus_cursor(app: &App) -> Option<(u16, u16)>`. `Some` while Idun is on and a menu, popup, or full-screen list is covering the editor. `None` while the editor itself is the focus, so the existing editor caret path still runs.

- [ ] **Step 1: Write the failing test**

Build an `App` with `idun = true`, `active_menu = Some("File")`, `menu_selected = 1`, and a terminal area of 80×24. The test calls `idun_focus_cursor`.

```rust
#[test]
fn idun_menu_cursor_sits_on_the_mark() {
    let mut app = App::new(&[], true);
    app.active_menu = Some("File".into());
    app.menu_selected = 1;
    let (x, y) = idun_focus_cursor(&app).unwrap();
    let rect = crate::ui::header::dropdown_rect(ratatui::layout::Rect::new(0, 0, 80, 24), "File", true);
    assert_eq!(x, rect.x + 1);
    assert_eq!(y, rect.y + 1 + 1);
}
```

`rect.x + 1` is the `>` painted by `render_dropdown` (`format!("> {}", s)` is the first column inside the border). `menu_selected = 1` is the second item, one row under the top border.

Add a second test: file dialog open, `file_dialog_selected = 1`, cursor x equals `button_x_ranges(...)[1].0 - 1` and y equals `file_dialog_button_row`. That cell is the `>` from Task 2.

Add a third test: help open, no menu. The cursor is `(0, 23)` on an 80×24 terminal, the bottom-left cell, not the editor caret.

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib idun_menu_cursor_sits_on_the_mark -- --exact`

Expected: FAIL. `idun_focus_cursor` is not defined.

- [ ] **Step 3: Move the cursor instead of hiding it**

`idun_focus_cursor` returns:

- Menu open: `(dropdown.x + 1, dropdown.y + 1 + menu_selected as u16)`, clamped to the rect.
- File dialog, confirm, or reload: the `>` cell from Task 2, using that popup's button-row helper and `ButtonRow::button_x_ranges(popup.x + 1, labels)`.
- File browser, project picker, spelling, dictionary, or configure, when a button is the focus: the same `>` cell.
- Those lists when the list itself is the focus: the first column of the selected row inside the border (`popup.x + 1`, row y). Symbol lists and the project tree use the same rule on their full-screen rect.
- Help, word-count, or any other covering screen: `(0, area.height.saturating_sub(1))`.
- Editor focused: `None`.

In `run_app`, after `terminal.draw`:

```rust
if let Some((x, y)) = idun_focus_cursor(app) {
    terminal.set_cursor_position((x, y)).ok();
    terminal.show_cursor().ok();
} else if let Some((x, y)) = compute_cursor_position(app) {
    // existing blink path
} else {
    terminal.hide_cursor().ok();
}
```

When `idun_focus_cursor` is `Some`, `cursor_should_blink` is false. The terminal blinks the block on its own. A 533ms hide/show would move nothing and is what leaves the caret on the editor cell today, because hide is ignored.

Do not change `compute_cursor_position` for the desktop.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib idun_menu_cursor_sits_on_the_mark idun_focus_cursor -- --test-threads=8`

Expected: PASS. The three new cursor tests pass, and the existing blink tests still pass.

- [ ] **Step 5: Commit**

```bash
git add src/main.rs
git commit -m "fix(idun): park the cursor on the focused control"
```

---

### Task 4: Selection the user can see, and Ctrl+R for the next tab

**Files:**
- Modify: `src/idun.rs` (`Chord`)
- Modify: `src/main.rs` (`idun_ctrl`)
- Modify: `src/ui/header.rs` (`file_menu_items`)
- Modify: `src/ui/status.rs`
- Modify: `src/ui/popups/file_browser.rs` (list marker and ASCII hint/title)
- Modify: `src/ui/popups/project_folder.rs` (ASCII title)
- Modify: `src/ui/popups/spelling.rs` (`title_for` clip)
- Modify: `src/ui/side_panel.rs` and `src/ui/project_panel.rs` (selected-row `>`)
- Test: `src/idun.rs`, `src/ui/status.rs`, `src/main.rs`

**Interfaces:**
- Consumes: `App::switch_tab(delta: isize)` and `App.select_latched`.
- Produces: `Chord::NextTab` from Ctrl+R. Status text contains `Sel` while the latch is on. Idun list rows that are selected start with `> `.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn ctrl_r_is_next_tab() {
    assert_eq!(
        chord(KeyCode::Char('r'), KeyModifiers::CONTROL),
        Some(Chord::NextTab)
    );
}

#[test]
fn idun_status_shows_sel_while_the_latch_is_on() {
    let mut app = crate::app::App::new(&[], true);
    app.select_latched = true;
    let line = status_line(&app, 80);
    assert!(line.contains("Sel"), "{line}");
    app.select_latched = false;
    let line = status_line(&app, 80);
    assert!(!line.contains("Sel"), "{line}");
}
```

And a key test beside the existing `idun_ctrl` tests in `src/main.rs`: two buffers, Ctrl+R, `app.active` goes from 0 to 1, and a second Ctrl+R wraps to 0. A file dialog being open means Ctrl+R does not change `active` (the Ctrl dispatcher already returns before `idun_ctrl` when `popup_is_open`).

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib idun::tests::ctrl_r_is_next_tab -- --exact`

Expected: FAIL. `Chord::NextTab` does not exist.

- [ ] **Step 3: Implement the latch flag, the tab chord, and the row mark**

Add `NextTab` to `Chord` and map `(KeyCode::Char('r'), true)` in `chord`. In `idun_ctrl`:

```rust
Chord::NextTab => {
    app.close_menu();
    app.switch_tab(1);
}
```

`file_menu_items(true)` inserts `"Next Tab (Ctrl+R)"` after `"Close Tab (Ctrl+W)"`. Dispatch already strips the `" ("` suffix, so the action label is `"Next Tab"`. Handle that arm in `handle_menu_action` with `app.switch_tab(1)`.

`status_fixed_rest` gains a `select_latched: bool` argument. When `idun && select_latched`, the hint prefix is `"Sel  "` so the fixed tail reads `Sel  Ctrl+Q quit  Ctrl+G help`. Update the existing status tests that match the hint string.

Selected Idun list rows paint a `>` in column 0 of the row text:

- `file_browser` directory and recent rows, only the keyboard-selected row (`is_sel`).
- `side_panel` symbol rows and `project_panel` rows, the same way, when that row index is `nav.selected`.

Spelling suggestions and Configure setting rows already have the mark. Leave them.

Replace the non-ASCII chrome that these screens paint while Idun is on:

- File browser title `—` becomes ` - `.
- File browser hints lose `→` and `←`. Idun hint, one line, ASCII: `Enter: open   Tab: buttons   Esc: back`.
- Empty recent text loses the em dash: `"(no recent files yet)"`.
- Project-folder title `—` becomes ` - `.
- `spelling::title_for` clips with `>` when the caller passes `idun`, not `…`.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib idun:: status:: header::`

Expected: PASS. A header test that counts File menu items for Idun must expect the new row. Update that assertion in the same step.

- [ ] **Step 5: Commit**

```bash
git add src/idun.rs src/main.rs src/ui/header.rs src/ui/status.rs \
  src/ui/popups/file_browser.rs src/ui/popups/project_folder.rs \
  src/ui/popups/spelling.rs src/ui/side_panel.rs src/ui/project_panel.rs
git commit -m "fix(idun): show the selection latch and add next-tab"
```

---

### Task 5: Help that explains selection and tabs

**Files:**
- Modify: `src/ui/popups/help.rs` (`idun_help_rows`)
- Modify: `docs/superpowers/specs/2026-11-28-idun-compat-design.md` (keyboard table and help paragraph)
- Modify: `AGENTS.md` (the Idun bullet: classic SGR, parked cursor, Ctrl+R, button `>`)
- Test: the existing `idun_help_is_one_commodore_page`

**Interfaces:**
- Consumes: `Chord::NextTab`, the selection latch, and `idun_button_line`.
- Produces: the 20-row table below. Each key and description is ASCII. `2 + key.chars() + pad + 2 + desc.chars()` stays ≤ 78, with the key padded out to 28 the way `idun_help_lines` already pads.

- [ ] **Step 1: Replace `idun_help_rows` and update the test's required keys**

```rust
fn idun_help_rows() -> &'static [Row<'static>] {
    &[
        ("Arrows", "Move the caret"),
        ("Ctrl+B, then arrows", "Select text. Esc clears it"),
        ("Ctrl+A", "Select the whole file"),
        ("Ctrl+X / C / V", "Cut, copy, paste"),
        ("DEL / HOME", "Backspace / delete forward"),
        ("STOP", "Copy. The latch can stay on"),
        ("Left-arrow", "Esc"),
        ("Ctrl+I", "Tab. Inserts spaces in text"),
        ("Ctrl+R", "Next file tab, then wraps"),
        ("Ctrl+N / O / W", "New tab, open, close tab"),
        ("Ctrl+P", "File menu. Left/Right change menu"),
        ("Ctrl+G / Ctrl+L", "Help, redraw the screen"),
        ("Ctrl+Q / S / F", "Quit, save, find"),
        ("Ctrl+Z / Y", "Undo, redo"),
        ("Ctrl+U / E", "Start of line, end of line"),
        ("Ctrl+T / D", "Page up, page down"),
        ("Ctrl+J / Ctrl+K", "Dedent, toggle comment"),
        ("Buttons", "Left/Right/Tab, then Enter"),
        ("Save As, lists, spelling", "On the File or Tools menu"),
        ("F1-F8 and Alt", "Do not arrive"),
    ]
}
```

That is 20 rows. The body fits 21. Update `idun_help_is_one_commodore_page` so its ordered `key` list is these labels, still asserting no `F7`, no `Alt+F`, no `←`, no `–`, and `!overflowing()`.

- [ ] **Step 2: Run the test to verify the new copy fits**

Run: `cargo test --lib idun_help_is_one_commodore_page -- --exact`

Expected: PASS.

- [ ] **Step 3: Update the design spec and AGENTS.md**

In `docs/superpowers/specs/2026-11-28-idun-compat-design.md`:

- Add Ctrl+R to the chord table: next file tab, wrapping.
- Replace the help sentence with: help is one page, and it includes the selection latch (Ctrl+B, then arrows, Esc clears), Ctrl+R for the next tab, and Left/Right/Tab then Enter for dialog buttons.
- State that named colors are written as SGR 30–37 and 90–97. Crossterm's `38;5` form is not sent.
- State that cursor-hide is ignored, so a menu or popup moves the hardware cursor onto the `>` of the focused row or button.

In the Idun bullet of `AGENTS.md`, add those four facts in the existing voice. Do not add a new section.

- [ ] **Step 4: Run the full check**

Run: `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test`

Expected: fmt is clean, clippy reports no warnings, tests pass.

- [ ] **Step 5: Commit**

```bash
git add src/ui/popups/help.rs docs/superpowers/specs/2026-11-28-idun-compat-design.md AGENTS.md
git commit -m "docs(idun): describe selection, next tab, and classic SGR"
```

---

## Spec coverage

- Browse garbage: Task 2 replaces `…` on the button. Task 4 replaces the other arrows and dashes those screens paint.
- Button focus invisible, and cursor keys seeming dead: Task 1 makes white distinct from green. Task 2 paints `>` and binds Up/Down on the three button-only dialogs. Task 3 parks the cursor on that `>`.
- Cursor never leaves the editor during a menu: Task 3.
- Help missing tab and selection instructions: Task 4 adds the chord, Task 5 writes the page.
- Cannot highlight for cut, copy, paste, or delete: Task 1 makes the existing white selection into SGR 97. Task 4 puts `Sel` on the status line and `>` on list rows. Task 5 tells the user to press Ctrl+B first. Delete and Backspace already remove the range.
- Extra menu border, seen once: no task. Task 1 removes the sequences that can desync a partial parser.

## On the Commodore, after the musl binary is copied

- Open a file. `[ Browse ]` has no extra glyphs. Left, Right, Up, Down, and Ctrl+I move a `>` across Open, Browse, and Cancel, and the block cursor sits on that `>`.
- Ctrl+P. The block sits on the menu's `>`, not in the editor text. Esc returns it to the caret.
- Ctrl+B, then Down. The moved text is bright white and the status line says `Sel`. Ctrl+C copies it. DEL deletes it. Esc clears it.
- Ctrl+N, then Ctrl+R. The other tab is the active one. Ctrl+R again returns.
- Ctrl+G. The page names Ctrl+B, Ctrl+R, and the button keys, and it does not scroll sideways.
