# Idun full-screen list frame Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In Idun mode, an open Function List, Variables List, or project tree draws `|` on both edges, shows only `[x]`, and ignores Left, Right, `[`, and `]`.

**Architecture:** `panel_geom` grows an Idun flag and reports a left rule plus the existing right rule. Both list painters draw every rule that geometry reports. The panel key handler returns before `move_panel` and `resize_focused_panel` when Idun is on. Desktop panels keep one inner edge, the move button, and the four keys.

**Tech Stack:** Rust 2021, ratatui 0.30, crossterm 0.29. No new crate.

## Global Constraints

- Spec: `docs/superpowers/specs/2026-12-01-idun-panel-frame-design.md`.
- No new crate.
- Desktop geometry stays the numbers in `left_geom_puts_the_separator_on_the_inner_edge` and `right_geom_puts_the_separator_on_the_outer_edge`. Desktop headers stay `[>][x]` on the left and `[<][x]` on the right. The inner `│` stays a resize hit. Left, Right, `[`, and `]` still move or resize a focused desktop list.
- Idun, outer width at least 4: left rule is `outer.x`, right rule is the last column, scrollbar is the column just inside the right rule, content starts one column in and is three columns narrower than the outer width. Left and Right produce the same rects. For `(0, 0, 80, 24)` the table in the spec is the contract.
- Idun header is the title, padded, then `[x]`. The move-button range is empty. `[x]` is the last three columns of the header. A hit on either rule is a miss. A hit on `[x]` is close.
- Below 4 columns the same formula uses saturating subtraction, so the content width is 0. The move-button range stays empty. The call does not panic.
- While an Idun list is focused, Left, Right, `[`, and `]` are consumed. `move_panel` and `resize_focused_panel` do not run. Side, `panel_widths`, `panel_focus`, and the buffer stay put. The list stays open.
- Up, Down, `j`, `k`, Enter, Esc, `x`, and project `r` stay as they are. Any other plain character still closes the list and returns `false` so the editor inserts it.
- The hardware cursor stays `list.x + 1`, the space after the row's `>`. Do not change that `+ 1`.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` must pass. If `cargo` is the broken zcode proxy, use `$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo`.

---

### Task 1: Idun frame geometry and header

**Files:**
- Modify: `src/ui/side_panel.rs` (`PanelGeom`, `panel_geom`, `header_buttons`, `header_label`, `hit_test`, `render`)
- Modify: `src/ui/project_panel.rs` (`render_project`)
- Modify: `src/app.rs` (the two `panel_geom` calls in `scroll_panel_to_row` and `list_viewport`)
- Modify: `src/main.rs` (`idun_focus_cursor`, `panel_click`, both viewport calls in `render_side_panel`)
- Test: `src/ui/side_panel.rs` module `tests`

**Interfaces:**
- Consumes: `theme.name == "idun"` in the two painters, and `App.idun` at the other call sites.
- Produces:
  - `PanelGeom.frame_x: Option<u16>` — left `|` when Idun, `None` on the desktop.
  - `pub fn panel_geom(outer: Rect, side: Side, idun: bool) -> PanelGeom`
  - `pub fn header_label(title: &str, side: Side, width: usize, show_move: bool) -> String`
  - `pub(crate) fn paint_rules(f: &mut Frame, area: Rect, geom: PanelGeom, theme: &Theme, idun: bool)`
  - `separator_x` remains the desktop inner edge, and the Idun right rule.

- [ ] **Step 1: Write the failing test**

Add this test to `src/ui/side_panel.rs` `mod tests`, after `right_geom_puts_the_separator_on_the_outer_edge`:

```rust
#[test]
fn idun_frame_covers_both_edges_and_drops_the_move_button() {
    let outer = Rect::new(0, 0, 80, 24);
    let left = panel_geom(outer, Side::Left, true);
    let right = panel_geom(outer, Side::Right, true);
    assert_eq!(left, right);
    assert_eq!(left.frame_x, Some(0));
    assert_eq!(left.separator_x, 79);
    assert_eq!(left.content, Rect::new(1, 0, 77, 24));
    assert_eq!(left.header, Rect::new(1, 0, 77, 1));
    assert_eq!(left.list, Rect::new(1, 1, 77, 23));
    assert_eq!(left.scrollbar, Rect::new(78, 1, 1, 23));
    assert_eq!(left.move_button.0, left.move_button.1);
    assert_eq!(left.close_button, (75, 78));
    let label = header_label("Functions", Side::Right, 77, false);
    assert_eq!(label.chars().count(), 77);
    assert!(label.ends_with("[x]"), "{label}");
    assert!(!label.contains("[<]"), "{label}");
    assert!(!label.contains("[>]"), "{label}");
    assert_eq!(hit_test(left, 0, 3), PanelHit::Miss);
    assert_eq!(hit_test(left, 79, 3), PanelHit::Miss);
    assert_eq!(hit_test(left, 75, 0), PanelHit::Close);
    assert_eq!(hit_test(left, 74, 0), PanelHit::Header);
    for x in 0..80 {
        assert_ne!(hit_test(left, x, 0), PanelHit::Move, "{x}");
    }
    let tiny = panel_geom(Rect::new(0, 0, 3, 5), Side::Left, true);
    assert_eq!(tiny.content.width, 0);
    assert_eq!(tiny.move_button.0, tiny.move_button.1);
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test idun_frame_covers_both_edges_and_drops_the_move_button -- --exact`

Expected: compile error. `panel_geom` takes 2 arguments and `header_label` takes 3.

- [ ] **Step 3: Add the Idun geometry**

In `PanelGeom`, add the field after `separator_x`:

```rust
/// Left `|` of an Idun full-screen list. Desktop panels leave this `None`.
pub frame_x: Option<u16>,
```

Replace `panel_geom` and `header_buttons` with:

```rust
/// Desktop left: names, scrollbar, then `│`. Desktop right: `│`, names, scrollbar.
/// Idun: `|`, names, scrollbar, `|`, and the side argument does not move those columns.
pub fn panel_geom(outer: Rect, side: Side, idun: bool) -> PanelGeom {
    let (separator_x, content_x, scrollbar_x, inner_w, frame_x) = if idun {
        (
            outer.x.saturating_add(outer.width.saturating_sub(1)),
            outer.x.saturating_add(1),
            outer.x.saturating_add(outer.width.saturating_sub(2)),
            outer.width.saturating_sub(3),
            Some(outer.x),
        )
    } else {
        match side {
            Side::Left => {
                let sep = outer.x.saturating_add(outer.width.saturating_sub(1));
                let bar = outer.x.saturating_add(outer.width.saturating_sub(2));
                (sep, outer.x, bar, outer.width.saturating_sub(2), None)
            }
            Side::Right => {
                let content_x = outer.x.saturating_add(1);
                let bar = outer.x.saturating_add(outer.width.saturating_sub(1));
                (
                    outer.x,
                    content_x,
                    bar,
                    outer.width.saturating_sub(2),
                    None,
                )
            }
        }
    };
    let content = Rect::new(content_x, outer.y, inner_w, outer.height);
    let header_h = u16::from(outer.height > 0 && inner_w > 0);
    let header = Rect::new(content.x, content.y, content.width, header_h);
    let list_h = outer.height.saturating_sub(header_h);
    let list = Rect::new(
        content.x,
        content.y.saturating_add(header_h),
        content.width,
        list_h,
    );
    let scrollbar = Rect::new(
        scrollbar_x,
        content.y.saturating_add(header_h),
        u16::from(outer.width >= 2 && list_h > 0),
        list_h,
    );
    let (move_button, close_button) = header_buttons(header, !idun);
    PanelGeom {
        outer,
        separator_x,
        frame_x,
        content,
        scrollbar,
        header,
        list,
        move_button,
        close_button,
    }
}

fn header_buttons(header: Rect, show_move: bool) -> ((u16, u16), (u16, u16)) {
    let right = header.x.saturating_add(header.width);
    let close_w = BUTTON_COLS.min(header.width);
    let move_w = if show_move {
        BUTTON_COLS.min(header.width.saturating_sub(close_w))
    } else {
        0
    };
    let close_start = right.saturating_sub(close_w);
    let move_start = close_start.saturating_sub(move_w);
    ((move_start, close_start), (close_start, right))
}
```

Replace `header_label` with:

```rust
/// Header text for `width` columns. With `show_move`, the tail is `[>][x]` or
/// `[<][x]`. Without it, the tail is `[x]` and `side` does not change the text.
pub fn header_label(title: &str, side: Side, width: usize, show_move: bool) -> String {
    let buttons = if show_move {
        let move_txt = match side {
            Side::Left => MOVE_BUTTON,
            Side::Right => MOVE_BUTTON_LEFT,
        };
        format!("{move_txt}{CLOSE_BUTTON}")
    } else {
        CLOSE_BUTTON.to_string()
    };
    if width <= buttons.len() {
        return buttons.chars().take(width).collect();
    }
    let title_room = width - buttons.len();
    let mut shown: String = title.chars().take(title_room).collect();
    while shown.chars().count() < title_room {
        shown.push(' ');
    }
    shown.push_str(&buttons);
    shown
}
```

In `hit_test`, after the `point_in(geom.outer)` miss and before the `separator_x` resize arm:

```rust
if geom.frame_x.is_some() && (geom.frame_x == Some(x) || x == geom.separator_x) {
    return PanelHit::Miss;
}
```

Add this painter next to `hit_test`. Both list renderers call it, so the second rule cannot be drawn by only one of them:

```rust
pub(crate) fn paint_rules(
    f: &mut Frame,
    area: Rect,
    geom: PanelGeom,
    theme: &Theme,
    idun: bool,
) {
    let sep = if idun { "|" } else { "│" };
    let sep_lines: Vec<Line> = (0..area.height).map(|_| Line::from(sep)).collect();
    let sep_style = Style::default()
        .fg(Color::from(&theme.line_number_fg))
        .bg(Color::from(&theme.editor_bg));
    let mut columns = vec![geom.separator_x];
    if let Some(x) = geom.frame_x {
        if x != geom.separator_x {
            columns.push(x);
        }
    }
    for x in columns {
        f.render_widget(
            Paragraph::new(sep_lines.clone()).style(sep_style),
            Rect::new(x, area.y, 1, area.height),
        );
    }
}
```

In `side_panel::render`, compute `let idun = theme.name == "idun";` immediately after the empty-area return. Delete the later `let idun = theme.name == "idun";`. Call `panel_geom(area, side, idun)` and `header_label(kind.title(), side, geom.header.width as usize, !idun)`. Replace the separator `Paragraph` at the bottom with `paint_rules(f, area, geom, theme, idun);`.

In `project_panel::render_project`, do the same with `header_label(title, side, geom.header.width as usize, !idun)` and `side_panel::paint_rules(f, area, geom, theme, idun);`. Delete that file's separator `Paragraph`.

Pass the flag at the other call sites:

- `src/app.rs` `scroll_panel_to_row`: `panel_geom(rect, side, self.idun)`
- `src/app.rs` `list_viewport`: `panel_geom(rect, side, self.idun)`
- `src/main.rs` `idun_focus_cursor`: `panel_geom(area, side, app.idun)`. Leave `geom.list.x.saturating_add(1)` as it is.
- `src/main.rs` `panel_click`: `panel_geom(rect, side, app.idun)`
- `src/main.rs` `render_side_panel`, both viewport lines: `panel_geom(rect, side, app.idun)`

Update the two desktop geometry tests to the new signatures and lock `frame_x`:

```rust
let geom = panel_geom(outer, Side::Left, false);
```

```rust
let label = header_label("Functions", Side::Left, 22, true);
```

```rust
assert!(geom.frame_x.is_none());
```

```rust
let geom = panel_geom(outer, Side::Right, false);
```

```rust
let label = header_label("Variables", Side::Right, 22, true);
```

```rust
assert!(geom.frame_x.is_none());
```

The rest of those two tests stays, including `[>][x]`, `[<][x]`, and `PanelHit::Resize` on the inner edge.

- [ ] **Step 4: Run the geometry tests**

`cargo test` takes one filter, so run these three commands. Each must PASS.

```bash
cargo test idun_frame_covers_both_edges_and_drops_the_move_button -- --exact
cargo test left_geom_puts_the_separator_on_the_inner_edge -- --exact
cargo test right_geom_puts_the_separator_on_the_outer_edge -- --exact
```

- [ ] **Step 5: Commit**

```bash
git add src/ui/side_panel.rs src/ui/project_panel.rs src/app.rs src/main.rs
git commit -m "$(cat <<'EOF'
fix(idun): frame full-screen lists with a bar on both edges

The move button has nothing to do when the list already covers the terminal.

EOF
)"
```

---

### Task 2: Ignore move and resize keys, and record the rule

**Files:**
- Modify: `src/main.rs` (`handle_panel_key`)
- Modify: `AGENTS.md` (the Idun C64 mode bullet)
- Modify: `docs/Todo-List.md` (the Idun sidebar bullet)
- Modify: `docs/superpowers/specs/2026-12-01-idun-panel-frame-design.md` (status line)
- Test: `src/main.rs` tests, next to `idun_panel_covers_the_terminal_and_esc_closes_it`

**Interfaces:**
- Consumes: `App.idun`, `handle_panel_key`, `panel_widths`, `PanelKind::Functions`
- Produces: no new function. The four keys return `true` from `handle_panel_key` without changing state.

- [ ] **Step 1: Write the failing test**

Add this test in `src/main.rs` immediately after `idun_panel_covers_the_terminal_and_esc_closes_it`. `sample_symbols` is already in that module.

```rust
#[test]
fn idun_list_ignores_move_and_resize_keys() {
    use crate::ui::side_panel::{PanelKind, Side, PANEL_COLS};
    let mut app = App::new(&[], true);
    app.symbol_override = Some(sample_symbols());
    app.toggle_symbol_list(PanelKind::Functions);
    assert_eq!(app.left_panel, Some(PanelKind::Functions));
    assert_eq!(app.panel_focus, Some(Side::Left));
    let width = app.panel_widths.get(PanelKind::Functions);
    assert_eq!(width, PANEL_COLS);
    for code in [
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Char('['),
        KeyCode::Char(']'),
    ] {
        let key = crossterm::event::KeyEvent::new(code, KeyModifiers::NONE);
        assert!(handle_panel_key(&key, &mut app));
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        assert!(app.right_panel.is_none());
        assert_eq!(app.panel_focus, Some(Side::Left));
        assert_eq!(app.panel_widths.get(PanelKind::Functions), width);
        assert_eq!(app.active_buffer().text(), "");
    }
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test idun_list_ignores_move_and_resize_keys -- --exact`

Expected: FAIL. Left or Right moves the list off the left side, or `[` / `]` changes `panel_widths`.

- [ ] **Step 3: Consume the four keys**

In `handle_panel_key`, after `panel_focus` is unwrapped and before the `match key.code` block:

```rust
if app.idun
    && matches!(
        key.code,
        KeyCode::Left | KeyCode::Right | KeyCode::Char('[') | KeyCode::Char(']')
    )
{
    return true;
}
```

Leave the existing Left, Right, `[`, and `]` arms in place. They still run on the desktop. The Idun plain-character arm still closes the list for every other character.

- [ ] **Step 4: Run the key tests**

Run each of these with `-- --exact`:

- `idun_list_ignores_move_and_resize_keys`
- `idun_typed_character_closes_the_list_and_inserts`
- `right_arrow_swaps_the_two_lists`
- `bracket_keys_resize_the_focused_panel_only`

Expected: all four PASS.

- [ ] **Step 5: Record the rule**

In `AGENTS.md`, in the Idun C64 mode bullet, after the sentence that ends `no persistent side panel.`, add:

```text
An open Function List, Variables List, or project tree fills the terminal and draws `|` on both edges. Its header is the title and `[x]`. Left, Right, `[`, and `]` do nothing while it is open.
```

In `docs/Todo-List.md`, check the bullet that starts `In idun mode the [<] and [>] buttons`. Change its leading `- [ ]` to `- [x]`.

In `docs/superpowers/specs/2026-12-01-idun-panel-frame-design.md`, change the status line to `**Status:** Implemented`.

- [ ] **Step 6: Format, lint, and run the suite**

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

Expected: fmt is clean, clippy reports no warnings, and the test suite passes.

- [ ] **Step 7: Commit**

```bash
git add src/main.rs AGENTS.md docs/Todo-List.md docs/superpowers/specs/2026-12-01-idun-panel-frame-design.md
git commit -m "$(cat <<'EOF'
fix(idun): ignore sidebar move and resize keys on a full-screen list

Those keys only slid the frame from one edge of the screen to the other.

EOF
)"
```
