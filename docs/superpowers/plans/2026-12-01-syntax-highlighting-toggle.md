# Syntax Highlighting Toggle Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add one saved setting that turns syntax coloring off, paints the buffer in the plain text color, and skips the color parse.

**Architecture:** `Config.syntax_highlighting` defaults to true and is flipped from Configure and from Tools. While it is on, the color cache and spellcheck stay on today's path. While it is off, `refresh_highlight_cache` invalidates the color cache and does not parse, and the editor feeds `paint_line_spans` one text-colored span per line. Spellcheck builds its own parse-state checkpoints only when highlighting is off and spellcheck is on. Both off parses nothing.

**Tech Stack:** Rust 2021, ratatui 0.30, crossterm 0.29, ropey, syntect 5.3, serde, toml. No new crate.

## Global Constraints

- Spec: `docs/superpowers/specs/2026-12-01-syntax-highlighting-toggle-design.md`.
- `syntax_highlighting` is a `bool`, default `true`. A missing key stays highlighted because `Config` is `#[serde(default)]`.
- `set_syntax_highlighting` saves behind `cfg(not(test))`, the same guard as `set_spellcheck`. Round-trip tests use `Config::from_toml_str` and do not touch disk.
- No new crate. No new chord. Alt+H stays horizontal scroll. Help does not name a chord.
- Configure label is `Syntax highlighting`. `ROW_SYNTAX` is 5, after `ROW_SPELLCHECK`. `ROW_COUNT` is 6. `LABEL_LEN` is 19. `POPUP_W` stays 46. `POPUP_H` is 12. `footer_row_y` is `popup.y + 10`.
- Tools label is exactly `Toggle Syntax Highlighting`, after `Toggle Word Wrap` and before `Toggle Comment`, in both menus. `MENU_BLOCK_COLS` stays 34.
- Inserting that item moves Spelling from index 6 to 7 and Dictionary from index 7 to 8. `menu_len("Tools", false)` becomes 11.
- Both controls call `App::toggle_syntax_highlighting`.
- While the setting is on, `refresh_highlight_cache` is unchanged, including clearing `local_edit_from` and `force_rehighlight` after the fill. Spellcheck resumes from `HighlightCache::resume_at`.
- While the setting is off, `refresh_highlight_cache` does not call `ensure_window_edited`, does not clear those two flags, and leaves `line_spans` as `None`. `lines_parsed` does not increase. Toggle off invalidates the color cache immediately.
- Paint off: one span per logical line, trailing newline stripped, foreground `theme.editor_fg` or Idun `IdunRole::Text`. That span goes through `paint_line_spans`. The off path does not read `line_spans` and does not assert that the cache covers the row.
- Spellcheck parses on its own only when highlighting is off and spellcheck is on. Checkpoints are every 64 lines and the overscan is three view heights, at least 64. Use the color cache's `CHECKPOINT_INTERVAL` and `overscan_lines`, made `pub(crate)`. Store `ParseState` and `ScopeStack` only, not `HighlightState`.
- `SpellKind::Off` (JSON, Diff) stores empty ranges and does not parse, matching today's `SpellCache::sync`.
- A generation change with `local_edit_from` keeps plain checkpoints at or before that line. `force_rehighlight`, or a generation change with no `local_edit_from`, drops them. A scroll inside the stored window does not parse. A generation change is not a blind drop.
- While highlighting is off, `refresh_spell_cache` clears both edit flags after the spell pass, including when spellcheck is off and when the dictionary fails to load.
- Turning highlighting on drops the plain checkpoints. Turning spellcheck off drops them too.
- Idun help gains no row. `idun_help_rows` stays as it is.
- Themes Edit and Idun Colors do not read the setting.
- `App::new` loads the user's `config.toml`. Behavior tests set `syntax_highlighting` explicitly.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` must pass. If `cargo` fails with `unknown proxy name: 'zcode'`, use `$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo`.

---

### Task 1: Persist the setting

**Files:**
- Modify: `src/config.rs` (`Config`, `Default`, `set_spellcheck`'s neighbor, the config tests)
- Test: `src/config.rs` module tests

**Interfaces:**
- Consumes: nothing
- Produces: `Config.syntax_highlighting: bool` (default `true`); `Config::set_syntax_highlighting(&mut self, on: bool)`

- [ ] **Step 1: Write the failing test**

Add next to `spellcheck_defaults_false_and_roundtrips`:

```rust
#[test]
fn syntax_highlighting_defaults_true_and_roundtrips() {
    let cfg = Config::from_toml_str(
        "tab_size = 4\ntheme = \"dark-red\"\nshow_line_numbers = true\nword_wrap = false\n",
    )
    .unwrap();
    assert!(cfg.syntax_highlighting);

    let mut cfg = Config::default();
    assert!(cfg.syntax_highlighting);
    cfg.syntax_highlighting = false;
    let saved = toml::to_string(&cfg).unwrap();
    assert!(!Config::from_toml_str(&saved).unwrap().syntax_highlighting);
    cfg.syntax_highlighting = true;
    let saved = toml::to_string(&cfg).unwrap();
    assert!(Config::from_toml_str(&saved).unwrap().syntax_highlighting);

    let mut cfg = Config::default();
    cfg.set_syntax_highlighting(false);
    assert!(!cfg.syntax_highlighting);
}
```

In `partial_toml_keeps_present_fields_and_defaults_the_rest`, add:

```rust
assert!(cfg.syntax_highlighting);
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test syntax_highlighting_defaults_true_and_roundtrips -- --exact`

Expected: FAIL to compile. `syntax_highlighting` is not a field.

- [ ] **Step 3: Add the field and the setter**

On `Config`, after `spellcheck`:

```rust
/// Color code with syntect. Default on. Off paints plain text and skips that parse.
pub syntax_highlighting: bool,
```

In `Default`, set `syntax_highlighting: true`.

After `set_spellcheck`:

```rust
/// Toggle syntax highlighting and persist (except in tests).
pub fn set_syntax_highlighting(&mut self, on: bool) {
    self.syntax_highlighting = on;
    #[cfg(not(test))]
    self.save();
}
```

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test syntax_highlighting_defaults_true_and_roundtrips -- --exact`

Then: `cargo test partial_toml_keeps_present_fields -- --exact`

Expected: both PASS

- [ ] **Step 5: Commit**

```bash
git add src/config.rs
git commit -m "$(cat <<'EOF'
feat(config): persist syntax highlighting, default on

An older config.toml has no key and stays colored. Tests do not write the file.
EOF
)"
```

---

### Task 2: Configure row and Tools item

**Files:**
- Modify: `src/ui/popups/configure.rs`
- Modify: `src/ui/header.rs` (tools labels and the three menu tests)
- Modify: `src/app.rs` (`configure_adjust`, new toggle)
- Modify: `src/main.rs` (`handle_menu_action`, the spelling-index test)
- Test: `src/ui/popups/configure.rs`, `src/ui/header.rs`, `src/main.rs`

**Interfaces:**
- Consumes: `Config::set_syntax_highlighting`
- Produces: `configure::ROW_SYNTAX` (`5`), `ROW_COUNT` (`6`); `App::toggle_syntax_highlighting(&mut self)` flips the bool and invalidates `highlight_cache`. Plain-checkpoint cleanup is Task 4.

- [ ] **Step 1: Write the failing tests**

In `configure.rs` tests:

```rust
#[test]
fn syntax_row_is_last_and_the_popup_is_one_row_taller() {
    assert_eq!(ROW_COUNT, 6);
    assert_eq!(ROW_SYNTAX, 5);
    assert_eq!(LABEL_LEN, 19);
    assert_eq!(POPUP_H, 12);
    assert!("Syntax highlighting".chars().count() <= LABEL_LEN as usize);
    let popup = Rect::new(10, 2, POPUP_W, POPUP_H);
    let ys = row_ys(popup);
    assert_eq!(ys[ROW_SYNTAX], ys[ROW_SPELLCHECK] + 1);
    assert_eq!(footer_row_y(popup), popup.y + 10);
}
```

The configure test module already has `use super::*`, so it can read the private `LABEL_LEN`. Leave `LABEL_LEN` private.

In `header.rs`, replace the expected tools array in `tools_menu_labels_match_working_shortcuts` with:

```rust
&[
    "Find & Replace (Ctrl+F)",
    "Word Count (Alt+W)",
    "Format Document",
    "Toggle Word Wrap (Alt+Z)",
    "Toggle Syntax Highlighting",
    "Toggle Comment (Ctrl+/)",
    "Toggle Spellcheck",
    "Spelling (F7)",
    "Dictionary",
    "Function List",
    "Variables List",
]
```

In `idun_file_and_tools_drop_chords_that_do_not_arrive`, replace the `for label in [ ... ]` list with:

```rust
for label in [
    "Find & Replace (Ctrl+F)",
    "Word Count",
    "Format Document",
    "Toggle Word Wrap",
    "Toggle Syntax Highlighting",
    "Toggle Comment (Ctrl+K)",
    "Toggle Spellcheck",
    "Spelling",
    "Dictionary",
    "Function List",
    "Variables List",
] {
```

In `menu_len_matches_item_slices`, change `assert_eq!(menu_len("Tools", false), 10)` to `11`.

In `main.rs`, rename `tools_menu_spelling_stays_at_index_6_and_dictionary_is_7` to `tools_menu_spelling_is_index_7_and_dictionary_is_8`. The spelling action uses `menu_selected = 7`. The dictionary action uses `menu_selected = 8`.

Add:

```rust
#[test]
fn configure_and_tools_toggle_syntax_highlighting() {
    let mut app = App::new(&[], false);
    app.config.syntax_highlighting = true;
    app.configure_adjust(crate::ui::popups::configure::ROW_SYNTAX, 0);
    assert!(!app.config.syntax_highlighting);
    app.configure_toggle(crate::ui::popups::configure::ROW_SYNTAX);
    assert!(app.config.syntax_highlighting);

    app.buffers[0].rope = ropey::Rope::from_str("fn main() {}\n");
    app.buffers[0].language = crate::buffer::Language::Rust;
    app.apply_editor_viewport(10, 40);
    assert!(app.highlight_cache.line_spans(0).is_some());

    app.active_menu = Some("Tools".into());
    app.menu_selected = 4;
    handle_menu_action(&mut app);
    assert!(!app.config.syntax_highlighting);
    assert!(app.highlight_cache.line_spans(0).is_none());

    app.open_configure();
    let term = ratatui::layout::Rect::new(0, 0, 80, 24);
    let popup = popups::configure::configure_rect(term, false);
    let y = popups::configure::row_ys(popup)[popups::configure::ROW_SYNTAX];
    handle_mouse(left_down(popup.x + 4, y), &mut app);
    assert!(app.config.syntax_highlighting);
}
```

`open_configure` closes the menu, then the click hits the syntax row. Any x on that row toggles it.

- [ ] **Step 2: Run the tests to verify they fail**

Run these one at a time. `cargo test` takes a single filter.

```bash
cargo test syntax_row_is_last -- --exact
cargo test configure_and_tools_toggle -- --exact
cargo test tools_menu_labels_match_working_shortcuts -- --exact
cargo test idun_file_and_tools_drop_chords_that_do_not_arrive -- --exact
cargo test menu_len_matches_item_slices -- --exact
cargo test tools_menu_spelling_is_index_7 -- --exact
```

Expected: FAIL. `ROW_SYNTAX` is missing, the tools label is missing, spelling is still index 6.

- [ ] **Step 3: Wire the row, the menu, and the toggle**

`configure.rs`:

```rust
pub const ROW_COUNT: usize = 6;
```

```rust
pub const ROW_SPELLCHECK: usize = 4;
pub const ROW_SYNTAX: usize = 5;
```

```rust
const LABEL_LEN: u16 = 19;
```

Leave the item private. The test module is a child of this module.

```rust
pub const POPUP_H: u16 = 12;
```

```rust
pub fn footer_row_y(popup: Rect) -> u16 {
    // border + "Settings" + blank + 6 rows + blank. Footer is the next row.
    popup.y + 10
}
```

```rust
pub fn row_ys(popup: Rect) -> [u16; ROW_COUNT] {
    let start = popup.y + 1 + 1 + 1;
    [
        start,
        start + 1,
        start + 2,
        start + 3,
        start + 4,
        start + 5,
    ]
}
```

Add the render row after Spellcheck, inside the `rows` array:

```rust
(
    "Syntax highlighting".to_string(),
    if cfg.syntax_highlighting { "[x]" } else { "[ ]" }.to_string(),
),
```

`header.rs` `tools_menu_items`, in the array passed to `into_iter`:

```rust
wrap,
"Toggle Syntax Highlighting",
comment,
```

`app.rs` `configure_adjust`, replace the spellcheck arm's following `_ => {}` with:

```rust
4 => self.toggle_spellcheck(),
5 => self.toggle_syntax_highlighting(),
_ => {}
```

Use `configure::ROW_SYNTAX` only if you import the constant. A literal `5` is acceptable because `ROW_SYNTAX` is documented as 5. Prefer the constant:

```rust
crate::ui::popups::configure::ROW_SYNTAX => self.toggle_syntax_highlighting(),
```

and keep `4 => self.toggle_spellcheck()`.

```rust
pub fn toggle_syntax_highlighting(&mut self) {
    let on = !self.config.syntax_highlighting;
    self.config.set_syntax_highlighting(on);
    if !on {
        self.highlight_cache.invalidate();
    }
}
```

`main.rs` `handle_menu_action`, next to the spellcheck arm:

```rust
"Toggle Syntax Highlighting" => app.toggle_syntax_highlighting(),
```

- [ ] **Step 4: Run the tests to verify they pass**

Run:

```bash
cargo test syntax_row_is_last -- --exact
cargo test configure_and_tools_toggle -- --exact
cargo test tools_menu_labels_match_working_shortcuts -- --exact
cargo test idun_file_and_tools_drop_chords_that_do_not_arrive -- --exact
cargo test menu_len_matches_item_slices -- --exact
cargo test tools_menu_spelling_is_index_7 -- --exact
cargo test configure_tab_size_mouse_arrows_step_up_and_down -- --exact
```

Expected: PASS. The tab-size mouse test still passes with `LABEL_LEN` 19 because it reads `tab_size_arrow_xs`.

- [ ] **Step 5: Commit**

```bash
git add src/ui/popups/configure.rs src/ui/header.rs src/app.rs src/main.rs
git commit -m "$(cat <<'EOF'
feat(ui): toggle syntax highlighting from Configure and Tools

The Tools item sits after word wrap, so Spelling is index 7 and Dictionary is index 8. Turning highlighting off drops the color cache.
EOF
)"
```

---

### Task 3: Skip the color parse and paint plain text

**Files:**
- Modify: `src/app.rs` (`refresh_highlight_cache`, `refresh_spell_cache` early return, new flag helper)
- Modify: `src/ui/editor.rs`
- Test: `src/app.rs`, `src/ui/editor.rs`

**Interfaces:**
- Consumes: `toggle_syntax_highlighting`, `HighlightCache::invalidate`, `HighlightCache::lines_parsed`
- Produces: `editor::plain_line_spans(raw: &str, style: Style) -> Vec<Span<'static>>`; `editor::plain_text_style(idun: bool, palette: &IdunPalette, theme: &Theme) -> Style`; `App::clear_highlight_edit_flags(&mut self)`

While this task is in, highlighting off and spellcheck on still goes through `SpellCache::sync`. `resume_at` is `None` because the color cache was invalidated, so that call clears spell ranges. Task 4 replaces that path. Do not fill the color cache to keep spellcheck working.

- [ ] **Step 1: Write the failing tests**

In `editor.rs` tests, add `use ratatui::style::Modifier;` if it is not imported, and:

```rust
#[test]
fn plain_line_is_one_text_colored_span() {
    let theme = Theme::default();
    let palette = crate::idun::IdunPalette::builtin();
    let style = plain_text_style(false, &palette, &theme);
    let line = "fn main() {}";
    let plain = plain_line_spans(line, style);
    assert_eq!(plain.len(), 1);
    assert_eq!(plain[0].content.as_ref(), line);
    assert_eq!(plain[0].style.fg, Some(Color::from(&theme.editor_fg)));

    let idun = plain_text_style(true, &palette, &theme);
    assert_eq!(idun.fg, palette.style(crate::idun::IdunRole::Text).fg);
    let idun_line = plain_line_spans("fn main() {}\n", idun);
    assert_eq!(idun_line[0].content.as_ref(), "fn main() {}");
    assert_eq!(idun_line[0].style.fg, idun.fg);

    let split = paint_line_spans(
        &plain,
        0,
        0,
        Some(&(0..2)),
        theme.selection_style(),
        None,
        &[],
        Color::Red,
        false,
    );
    assert!(split.len() >= 2, "{split:?}");

    let marked = paint_line_spans(
        &plain,
        0,
        0,
        None,
        Style::default(),
        None,
        &[3..7],
        Color::Red,
        false,
    );
    assert!(
        marked.iter().any(|span| span.style.underline_color == Some(Color::Red)),
        "{marked:?}"
    );

    let blank = plain_line_spans("\n", style);
    let selected = paint_line_spans(
        &blank,
        0,
        0,
        Some(&(0..1)),
        theme.selection_style(),
        None,
        &[],
        Color::Red,
        false,
    );
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].content.as_ref(), " ");
}
```

In `app.rs` tests:

```rust
#[test]
fn syntax_off_does_not_parse_and_clears_edit_flags_when_spell_is_off() {
    let mut app = App::new(&[], false);
    app.buffers[0].rope = ropey::Rope::from_str("fn main() {}\n");
    app.buffers[0].language = crate::buffer::Language::Rust;
    app.config.syntax_highlighting = true;
    app.config.spellcheck = false;
    app.apply_editor_viewport(10, 40);
    assert!(app.highlight_cache.line_spans(0).is_some());

    app.config.set_syntax_highlighting(false);
    app.active_buffer_mut().local_edit_from = Some(0);
    app.active_buffer_mut().force_rehighlight = true;
    app.highlight_cache.reset_parse_counter();
    app.apply_editor_viewport(10, 40);
    assert!(app.highlight_cache.line_spans(0).is_none());
    assert_eq!(app.highlight_cache.lines_parsed(), 0);
    assert!(app.active_buffer().local_edit_from.is_none());
    assert!(!app.active_buffer().force_rehighlight);

    app.toggle_syntax_highlighting();
    app.apply_editor_viewport(10, 40);
    assert!(app.highlight_cache.line_spans(0).is_some());
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run:

```bash
cargo test plain_line_is_one_text_colored_span -- --exact
cargo test syntax_off_does_not_parse -- --exact
```

Expected: FAIL. `plain_line_spans` is missing. With the setting off, `apply_editor_viewport` still fills `line_spans` and the edit flags are cleared inside `refresh_highlight_cache` before this test's new flag check can see them left for spell. After the skip, flags would still be set until the spell early-return clears them, so the flag asserts fail until Step 3.

- [ ] **Step 3: Skip the fill and paint one span**

`app.rs`:

```rust
fn clear_highlight_edit_flags(&mut self) {
    let buf = self.active_buffer_mut();
    buf.local_edit_from = None;
    buf.force_rehighlight = false;
}
```

At the start of `refresh_highlight_cache`:

```rust
if !self.config.syntax_highlighting {
    self.highlight_cache.invalidate();
    return;
}
```

Replace the two assignments at the end of the on path (`local_edit_from = None` and `force_rehighlight = false`) with:

```rust
self.clear_highlight_edit_flags();
```

The split borrow of `self` in that function must have ended before the helper runs. The existing code already reborrows `buffers` after `ensure_window_edited`, so the helper call replaces those two lines in the same place.

In `refresh_spell_cache`, both early returns that clear the spell cache also clear the edit flags when highlighting is off:

```rust
if !self.config.spellcheck {
    self.spell_cache.clear();
    if !self.config.syntax_highlighting {
        self.clear_highlight_edit_flags();
    }
    return;
}
```

```rust
Err(message) => {
    self.format_status = Some(message);
    self.spell_cache.clear();
    if !self.config.syntax_highlighting {
        self.clear_highlight_edit_flags();
    }
    return;
}
```

`editor.rs`:

```rust
pub(crate) fn plain_text_style(
    idun: bool,
    palette: &crate::idun::IdunPalette,
    theme: &Theme,
) -> Style {
    if idun {
        palette.style(crate::idun::IdunRole::Text)
    } else {
        Style::default().fg(Color::from(&theme.editor_fg))
    }
}

pub(crate) fn plain_line_spans(raw: &str, style: Style) -> Vec<Span<'static>> {
    let text = raw.trim_end_matches(['\n', '\r']);
    vec![Span::styled(text.to_string(), style)]
}

fn content_spans<'a>(
    app: &App,
    buf: &Buffer,
    line_idx: usize,
    cache: &'a crate::highlight_cache::HighlightCache,
    theme: &Theme,
) -> Option<std::borrow::Cow<'a, [Span<'static>]>> {
    if !app.config.syntax_highlighting {
        let style = plain_text_style(app.idun, &app.idun_palette, theme);
        return Some(std::borrow::Cow::Owned(plain_line_spans(
            &buf.line(line_idx),
            style,
        )));
    }
    cache
        .line_spans(line_idx)
        .map(std::borrow::Cow::Borrowed)
}
```

In `render_unwrapped`, replace the `cache.line_spans` lookup with:

```rust
let Some(hline) = content_spans(app, buf, line_idx, cache, theme) else {
    debug_assert!(false, "highlight cache must cover visible line {line_idx}");
    lines.push(Line::from(vec![Span::styled(
        gutter,
        theme.line_number_style(),
    )]));
    continue;
};
```

Pass `hline.as_ref()` to `paint_line_spans`.

In `render_wrapped`, replace the `cache.line_spans(lidx)` lookup the same way, with `lidx` and the existing gutter-only fallback. Pass `hline.as_ref()` to `paint_line_spans`.

- [ ] **Step 4: Run the tests to verify they pass**

Run:

```bash
cargo test plain_line_is_one_text_colored_span -- --exact
cargo test syntax_off_does_not_parse -- --exact
cargo test replace_all_bumps_generation -- --exact
```

Expected: PASS. The replace-all highlight test still fills the cache because the setting defaults on.

- [ ] **Step 5: Commit**

```bash
git add src/app.rs src/ui/editor.rs
git commit -m "$(cat <<'EOF'
feat(editor): paint plain text when syntax highlighting is off

The color cache stays empty, so a large file does not pay for syntect. Selection, wrap, and spell marks still go through the existing span painter.
EOF
)"
```

---

### Task 4: Spellcheck parses without color spans

**Files:**
- Modify: `src/highlight_cache.rs` (publish the two numbers)
- Modify: `src/spellcheck.rs` (`SpellCache`, `sync_plain`)
- Modify: `src/app.rs` (`refresh_spell_cache`, `toggle_syntax_highlighting`, `toggle_spellcheck` stays on `clear`)
- Test: `src/spellcheck.rs`, `src/app.rs`

**Interfaces:**
- Consumes: `highlight_cache::CHECKPOINT_INTERVAL`, `highlight_cache::overscan_lines`, `regions_on_line`, `SyntaxHighlighter::initial_snapshot`, `clear_highlight_edit_flags`
- Produces: `SpellCache::sync_plain(...)`; `SpellCache::drop_plain(&mut self)`; `SpellCache::clear` also drops the plain store; `#[cfg(test)] SpellCache::plain_lines_parsed(&self) -> usize`; `#[cfg(test)] SpellCache::reset_plain_parse_counter(&mut self)`

`sync` is unchanged. The existing test `spell_sync_after_a_local_edit_starts_at_the_checkpoint` must keep passing.

- [ ] **Step 1: Write the failing tests**

In `spellcheck.rs` tests:

```rust
#[test]
fn plain_spell_underlines_a_comment_and_skips_an_identifier() {
    let highlighter = SyntaxHighlighter::new();
    let engine = engine();
    let line = "fn zzzxnotaword() {} // teh";
    let mut cache = SpellCache::default();
    cache.sync_plain(
        &engine,
        &highlighter,
        Language::Rust,
        1,
        7,
        1,
        0,
        1,
        None,
        false,
        |_| line.to_string(),
        |_| 0,
    );
    let words: Vec<&str> = cache
        .line_ranges(0)
        .iter()
        .map(|range| &line[range.clone()])
        .collect();
    assert!(words.contains(&"teh"), "{words:?}");
    assert!(
        !words.contains(&"zzzxnotaword"),
        "{words:?}"
    );
}

#[test]
fn plain_spell_scroll_does_not_start_at_line_zero() {
    let highlighter = SyntaxHighlighter::new();
    let engine = engine();
    let lines: Vec<String> = (0..120).map(|i| format!("// line {i}")).collect();
    let mut cache = SpellCache::default();
    let mut sync_at = |cache: &mut SpellCache, view: usize, gen: u64| {
        let mut seen = Vec::new();
        cache.sync_plain(
            &engine,
            &highlighter,
            Language::Rust,
            gen,
            7,
            lines.len(),
            view,
            10,
            None,
            false,
            |i| {
                seen.push(i);
                lines[i].clone()
            },
            |_| 0,
        );
        seen
    };
    sync_at(&mut cache, 0, 1);
    cache.reset_plain_parse_counter();
    let again = sync_at(&mut cache, 0, 1);
    assert!(again.is_empty(), "same window parsed {again:?}");
    assert_eq!(cache.plain_lines_parsed(), 0);
    let scrolled = sync_at(&mut cache, 5, 1);
    let first = scrolled.iter().copied().min().unwrap();
    assert!(first >= 64, "replayed from line {first}");
}

#[test]
fn plain_spell_edit_drops_checkpoints_after_the_line() {
    let highlighter = SyntaxHighlighter::new();
    let engine = engine();
    let lines: Vec<String> = (0..300).map(|i| format!("// line {i}")).collect();
    let mut cache = SpellCache::default();
    cache.sync_plain(
        &engine,
        &highlighter,
        Language::Rust,
        1,
        7,
        lines.len(),
        200,
        10,
        None,
        false,
        |i| lines[i].clone(),
        |_| 0,
    );
    let mut seen = Vec::new();
    cache.sync_plain(
        &engine,
        &highlighter,
        Language::Rust,
        2,
        7,
        lines.len(),
        200,
        10,
        Some(100),
        false,
        |i| {
            seen.push(i);
            lines[i].clone()
        },
        |_| 0,
    );
    let first = seen.iter().copied().min().unwrap();
    assert_eq!(first, 64, "stale checkpoint would resume at 128, saw {first}");
}

#[test]
fn plain_spell_full_rebuild_starts_at_line_zero() {
    let highlighter = SyntaxHighlighter::new();
    let engine = engine();
    let lines: Vec<String> = (0..300).map(|i| format!("// line {i}")).collect();
    let mut cache = SpellCache::default();
    cache.sync_plain(
        &engine,
        &highlighter,
        Language::Rust,
        1,
        7,
        lines.len(),
        200,
        10,
        None,
        false,
        |i| lines[i].clone(),
        |_| 0,
    );
    let mut seen = Vec::new();
    cache.sync_plain(
        &engine,
        &highlighter,
        Language::Rust,
        2,
        7,
        lines.len(),
        200,
        10,
        None,
        true,
        |i| {
            seen.push(i);
            lines[i].clone()
        },
        |_| 0,
    );
    assert_eq!(seen.iter().copied().min(), Some(0));
}
```

In `app.rs` tests:

```rust
#[test]
fn syntax_off_spell_on_marks_a_rust_comment() {
    let mut app = App::new(&[], false);
    app.buffers[0].rope = ropey::Rope::from_str("fn zzzxnotaword() {} // teh\n");
    app.buffers[0].language = crate::buffer::Language::Rust;
    app.config.syntax_highlighting = false;
    app.config.set_spellcheck(true);
    app.active_buffer_mut().local_edit_from = Some(0);
    app.apply_editor_viewport(10, 80);
    let line = "fn zzzxnotaword() {} // teh";
    let words: Vec<&str> = app
        .spell_cache
        .line_ranges(0)
        .iter()
        .map(|range| &line[range.clone()])
        .collect();
    assert!(words.contains(&"teh"), "{words:?}");
    assert!(!words.iter().any(|word| word.contains("zzzx")));
    assert!(app.highlight_cache.line_spans(0).is_none());
    assert!(app.active_buffer().local_edit_from.is_none());
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run:

```bash
cargo test plain_spell -- --test-threads=8
cargo test syntax_off_spell_on_marks -- --exact
```

Expected: FAIL to compile. `sync_plain` is missing.

- [ ] **Step 3: Publish the shared numbers**

In `highlight_cache.rs`:

```rust
pub(crate) const CHECKPOINT_INTERVAL: usize = 64;

pub(crate) fn overscan_lines(view_count: usize) -> usize {
    view_count.saturating_mul(3).max(CHECKPOINT_INTERVAL)
}
```

Replace the `.max(64)` body with `.max(CHECKPOINT_INTERVAL)`.

- [ ] **Step 4: Add the plain parse store**

In `spellcheck.rs`:

```rust
#[derive(Clone)]
struct ParseSnapshot {
    parse: ParseState,
    stack: ScopeStack,
}

struct PlainParse {
    language: Language,
    generation: u64,
    source: u64,
    checkpoints: Vec<(usize, ParseSnapshot)>,
    covered_start: usize,
    covered_end: usize,
    lines_parsed: usize,
}
```

Add `plain: Option<PlainParse>` to `SpellCache`. `Default` sets it to `None`.

`clear` sets `self.plain = None` along with the existing resets.

```rust
pub fn drop_plain(&mut self) {
    self.plain = None;
}
```

```rust
#[cfg(test)]
pub fn plain_lines_parsed(&self) -> usize {
    self.plain.as_ref().map(|plain| plain.lines_parsed).unwrap_or(0)
}

#[cfg(test)]
pub fn reset_plain_parse_counter(&mut self) {
    if let Some(plain) = self.plain.as_mut() {
        plain.lines_parsed = 0;
    }
}
```

```rust
#[allow(clippy::too_many_arguments)] // window, edit flags, and the two line callbacks
pub fn sync_plain<L, B>(
    &mut self,
    engine: &SpellEngine,
    highlighter: &SyntaxHighlighter,
    language: Language,
    generation: u64,
    source: u64,
    n_lines: usize,
    view_start: usize,
    view_count: usize,
    edit_from: Option<usize>,
    full: bool,
    mut line_at: L,
    mut line_byte: B,
) where
    L: FnMut(usize) -> String,
    B: FnMut(usize) -> usize,
{
    use crate::highlight_cache::{overscan_lines, CHECKPOINT_INTERVAL};

    let overscan = overscan_lines(view_count);
    let desired_start = view_start.saturating_sub(overscan);
    let desired_end = n_lines.min(
        view_start
            .saturating_add(view_count)
            .saturating_add(overscan),
    );
    let kind = spell_kind(language);
    if n_lines == 0 || view_count == 0 || desired_start >= desired_end || kind == SpellKind::Off
    {
        self.key = Some((language, generation, source, desired_start, desired_end));
        self.start_line = desired_start;
        self.lines = vec![Vec::new(); desired_end.saturating_sub(desired_start)];
        self.plain = None;
        return;
    }

    let same_doc = self
        .plain
        .as_ref()
        .is_some_and(|plain| plain.language == language && plain.source == source);
    let same_gen = self
        .plain
        .as_ref()
        .is_some_and(|plain| plain.generation == generation);
    // A same-generation scroll passes edit_from None. That must fall through
    // with the checkpoints kept. The drop branch is only for a different
    // document, a full rebuild, or a generation change with no edit line.
    if same_doc && same_gen {
        let covered = self.plain.as_ref().is_some_and(|plain| {
            plain.covered_start <= desired_start && plain.covered_end >= desired_end
        });
        if covered {
            return;
        }
    } else if !same_doc || full || edit_from.is_none() {
        self.plain = None;
    } else if let Some(line) = edit_from
        && let Some(plain) = self.plain.as_mut()
    {
        plain.checkpoints.retain(|(at, _)| *at <= line);
        plain.covered_start = 0;
        plain.covered_end = 0;
        plain.generation = generation;
    }

    if self.plain.is_none() {
        self.plain = Some(PlainParse {
            language,
            generation,
            source,
            checkpoints: Vec::new(),
            covered_start: 0,
            covered_end: 0,
            lines_parsed: 0,
        });
    }
    {
        let plain = self.plain.as_mut().expect("plain store just inserted");
        plain.language = language;
        plain.generation = generation;
        plain.source = source;
        if plain.checkpoints.first().is_none_or(|(at, _)| *at != 0) {
            let snap = highlighter.initial_snapshot(language);
            plain.checkpoints.insert(
                0,
                (
                    0,
                    ParseSnapshot {
                        parse: snap.parse,
                        stack: snap.highlight.path,
                    },
                ),
            );
        }
    }

    let (cp_line, snap) = {
        let plain = self.plain.as_ref().expect("plain store");
        plain
            .checkpoints
            .iter()
            .rev()
            .find(|(at, _)| *at <= desired_start)
            .map(|(at, snap)| (*at, snap.clone()))
            .expect("checkpoint 0 is seeded")
    };
    let mut parse = snap.parse;
    let mut stack = snap.stack;
    let mut produced = Vec::new();
    let mut line = cp_line;
    while line < desired_end {
        let next_boundary = line
            .saturating_div(CHECKPOINT_INTERVAL)
            .saturating_add(1)
            .saturating_mul(CHECKPOINT_INTERVAL);
        let chunk_end = next_boundary.min(desired_end);
        for idx in line..chunk_end {
            let raw = line_at(idx);
            let regions = regions_on_line(
                &mut parse,
                &mut stack,
                &highlighter.syntax_set,
                &raw,
                kind,
            );
            self.plain.as_mut().expect("plain store").lines_parsed += 1;
            if idx >= desired_start {
                let base = line_byte(idx);
                let stripped_len = raw.trim_end_matches(['\n', '\r']).len();
                let stripped = &raw[..stripped_len];
                let misses = engine.misspellings_in(stripped, &regions);
                produced.push(
                    misses
                        .into_iter()
                        .map(|range| (range.start + base)..(range.end + base))
                        .collect(),
                );
            }
        }
        if chunk_end > 0 && chunk_end.is_multiple_of(CHECKPOINT_INTERVAL) {
            let stored = ParseSnapshot {
                parse: parse.clone(),
                stack: stack.clone(),
            };
            let plain = self.plain.as_mut().expect("plain store");
            match plain.checkpoints.binary_search_by_key(&chunk_end, |c| c.0) {
                Ok(i) => plain.checkpoints[i].1 = stored,
                Err(i) => plain.checkpoints.insert(i, (chunk_end, stored)),
            }
        }
        line = chunk_end;
    }
    self.lines = produced;
    self.start_line = desired_start;
    self.key = Some((language, generation, source, desired_start, desired_end));
    let plain = self.plain.as_mut().expect("plain store");
    plain.covered_start = desired_start;
    plain.covered_end = desired_end;
}
```

`ParseState` and `ScopeStack` are `Clone` in syntect 5.3. `HighlightState.path` is the `ScopeStack` already used by `misspellings_from_checkpoint`.

- [ ] **Step 5: Call it from the app**

Replace `refresh_spell_cache` with this control flow. Keep the dictionary load as it is.

```rust
fn refresh_spell_cache(&mut self) {
    if !self.config.spellcheck {
        self.spell_cache.clear();
        if !self.config.syntax_highlighting {
            self.clear_highlight_edit_flags();
        }
        return;
    }
    if self.spell_engine.is_none() {
        match crate::spellcheck::SpellEngine::load() {
            Ok(engine) => self.spell_engine = Some(engine),
            Err(message) => {
                self.format_status = Some(message);
                self.spell_cache.clear();
                if !self.config.syntax_highlighting {
                    self.clear_highlight_edit_flags();
                }
                return;
            }
        }
    }
    if !self.config.syntax_highlighting {
        let App {
            spell_engine,
            spell_cache,
            highlighter,
            buffers,
            active,
            ..
        } = self;
        let Some(engine) = spell_engine.as_ref() else {
            return;
        };
        let buf = &buffers[*active];
        let edit_from = buf.local_edit_from;
        let full = buf.force_rehighlight;
        let n_lines = buf.line_count();
        let view_start = buf.scroll_offset.0;
        let view_count = buf.visible_lines.max(1);
        spell_cache.sync_plain(
            engine,
            highlighter,
            buf.language,
            buf.generation,
            buf.id,
            n_lines,
            view_start,
            view_count,
            edit_from,
            full,
            |index| buffers[*active].line(index),
            |index| buffers[*active].rope.line_to_byte(index),
        );
        self.clear_highlight_edit_flags();
        return;
    }
    // existing highlight-on body: spell_cache.sync(...) from highlight_cache
}
```

Under word wrap, `scroll_offset.0` is a screen row, not a logical line. The color fill already converts that through `wrap::logical_window` before `refresh_highlight_cache`. Do the same for the plain spell view. In `apply_editor_viewport` the logical `(start, count)` is computed only inside the wrap branch. Have `refresh_spell_cache` recompute it when `word_wrap` is on:

```rust
let (view_start, view_count) = if buf.word_wrap {
    let layout = buf
        .cached_wrap()
        .expect("apply_editor_viewport fills the wrap cache before spell");
    crate::wrap::logical_window(layout, buf.scroll_offset.0, buf.visible_lines.max(1))
} else {
    (buf.scroll_offset.0, buf.visible_lines.max(1))
};
```

Use that pair as `view_start` and `view_count`. The color path's window and the plain spell window then name the same logical lines.

`toggle_syntax_highlighting`:

```rust
pub fn toggle_syntax_highlighting(&mut self) {
    let on = !self.config.syntax_highlighting;
    self.config.set_syntax_highlighting(on);
    if on {
        self.spell_cache.drop_plain();
    } else {
        self.highlight_cache.invalidate();
    }
}
```

`toggle_spellcheck` already calls `spell_cache.clear()` when turning spellcheck off. `clear` now drops the plain store. Leave that call.

- [ ] **Step 6: Run the tests to verify they pass**

Run:

```bash
cargo test plain_spell -- --test-threads=8
cargo test syntax_off_spell_on_marks -- --exact
cargo test spell_sync_after_a_local_edit -- --exact
cargo test syntax_off_does_not_parse -- --exact
```

Expected: PASS

The edit test's first parsed line is 64. Overscan is 64, so a view at line 200 starts at line 136. After an edit at line 100 the checkpoint at 128 is gone, and the checkpoint at or before 136 is 64. A bug that kept 128 would report 128.

- [ ] **Step 7: Commit**

```bash
git add src/highlight_cache.rs src/spellcheck.rs src/app.rs
git commit -m "$(cat <<'EOF'
feat(spell): parse scopes without color spans when highlighting is off

Spellcheck keeps the color-cache resume path while highlighting is on. Its own 64-line checkpoints run only for the off-and-spell-on case.
EOF
)"
```

---

### Task 5: Help, README, and the manual checklist

**Files:**
- Modify: `src/ui/popups/help.rs` (desktop rows only)
- Modify: `README.md`
- Modify: `AGENTS.md`
- Modify: `docs/Todo-List.md`
- Modify: `docs/superpowers/specs/2026-12-01-syntax-highlighting-toggle-design.md` (status line)
- Test: `src/ui/popups/help.rs`

**Interfaces:**
- Consumes: the Tools label `Toggle Syntax Highlighting` and the Configure label `Syntax highlighting`
- Produces: nothing other modules call

- [ ] **Step 1: Write the failing test**

In `help.rs` tests:

```rust
#[test]
fn desktop_help_lists_syntax_highlighting_without_a_chord() {
    let text = shortcuts_text();
    assert!(text.contains("Toggle Syntax Highlighting"), "{text}");
    assert!(text.contains("Tools: plain text, no color parse"), "{text}");
    assert!(
        text.contains("Syntax highlighting") && text.contains("Configure or Tools: color code, or plain text"),
        "{text}"
    );
    assert!(!text.contains("Syntax highlighting ("), "{text}");
}
```

`shortcuts_text` is already in that module. It joins every shortcuts-tab span, so both the View & Tools row and the Configure row are in it.

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test desktop_help_lists_syntax_highlighting_without_a_chord -- --exact`

Expected: FAIL. The strings are absent.

- [ ] **Step 3: Update the help rows and the docs**

In the View & Tools vector, after the `Alt+Z` row:

```rust
(
    "Toggle Syntax Highlighting",
    "Tools: plain text, no color parse",
),
```

In the Configure & Themes vector, after the Spellcheck row:

```rust
(
    "Syntax highlighting",
    "Configure or Tools: color code, or plain text",
),
```

Do not edit `idun_help_rows`.

README Configure sentence. Replace the list of settings so it names syntax highlighting:

```markdown
- **Settings → Configure** sets tab size, word wrap, line numbers, syntax highlighting, spellcheck, and whether unmodified files reload on their own.
```

Settings table, after the Spellcheck row:

```markdown
| Syntax highlighting | On                    | `syntax_highlighting`  |
```

`AGENTS.md`, a new bullet immediately after the syntax-highlighting bullet (the one that ends with `docs/superpowers/plans/2026-12-01-pi-performance.md`):

```markdown
- **Syntax highlighting can be turned off.** `Config.syntax_highlighting` persists and defaults on. A missing key stays on. Settings → Configure and Tools → Toggle Syntax Highlighting flip it. There is no chord. Off paints the buffer in the text color and does not fill the color cache. Selection, the find match, line numbers, and spell underlines stay. While highlighting is off and spellcheck is on, spellcheck keeps its own 64-line parse checkpoints and does not build color spans. While both are off, nothing parses. Turning highlighting back on uses the color cache again. Idun help does not gain a row.
```

Section 7, after the spellcheck manual item:

```markdown
- [ ] Syntax highlighting on by default. Configure and Tools → Toggle Syntax Highlighting turn it off and on. A Rust or Markdown file goes plain and back. A selection and a spell underline still show while it is off. Quit and relaunch keep the choice. There is no chord.
```

`docs/Todo-List.md`, the syntax-highlighting feature:

```markdown
- [x] Add the ability to disable / toggle the syntax highlighting on and off.
  Design: `docs/superpowers/specs/2026-12-01-syntax-highlighting-toggle-design.md`.
  Plan: `docs/superpowers/plans/2026-12-01-syntax-highlighting-toggle.md`.
```

Spec status line: `**Status:** Implemented`.

- [ ] **Step 4: Run the tests and the full check**

Run:

```bash
cargo fmt
cargo test desktop_help_lists_syntax_highlighting -- --exact
cargo test idun_help_is_one_commodore_page -- --exact
cargo clippy --all-targets -- -D warnings
cargo test
```

Expected: the two help tests PASS, clippy is clean, and `cargo test` passes. `idun_help_is_one_commodore_page` still reports no overflow.

- [ ] **Step 5: Commit**

```bash
git add src/ui/popups/help.rs README.md AGENTS.md docs/Todo-List.md docs/superpowers/specs/2026-12-01-syntax-highlighting-toggle-design.md
git commit -m "$(cat <<'EOF'
docs: record the syntax highlighting toggle

Desktop help, the README, and AGENTS.md name the Configure row and the Tools item. Idun help stays one page. The todo is checked off.
EOF
)"
```

---

## Spec coverage

- Setting, default, serde, and the test-only save guard: Task 1.
- Configure row, Tools item, shared toggle, no chord, menu index shift: Task 2.
- Color-cache skip, immediate invalidate, plain paint, selection, spell underline, empty-line selection space, Idun text color, edit flags while spellcheck is off: Task 3.
- Plain spell parse, 64-line checkpoints, shared overscan, comment versus identifier, scroll hit, edit drop, full rebuild from line 0, flags cleared while spellcheck is on, highlighting-on path unchanged: Task 4.
- Desktop help copy, Idun help left alone, README, AGENTS.md, manual checklist, todo check-off: Task 5.
- Themes Edit, Idun Colors, symbol lists, comment toggle, and Format Document are untouched. No task edits them.
