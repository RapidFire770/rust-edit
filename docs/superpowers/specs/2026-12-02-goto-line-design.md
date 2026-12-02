# Go to Line

**Date:** 2 December 2026
**Status:** Approved design, not implemented

Go to Line is a one-row bar in the find bar's slot. The user types a line number, counting from 1. Enter or a click on `[ Go ]` moves the caret to column 0 of that logical line and closes the bar. An empty field, `0`, or a number past the last line leaves the caret where it is, keeps the bar open, and shows `No such line`. No new crate. No column, no relative jump, and no chord on Idun.

## The bar

The row is full width, under the editor and above the status bar, in the rect `split_editor_band` already calls `find`. Opening Go to Line clears `find_state`. Opening find clears `goto_state`. The open methods never leave both set. If both are set anyway, paint draws find. The bar does not open while a popup has focus. `Ctrl+G` is handled in the control block, which already returns before the chord when a popup is open.

Desktop and Idun share one row. Idun find stays two rows. The existing `find_rows` height is 1 when only Go to Line is open, and is unchanged when find is open.

The row is fixed columns so `[ Go ]` does not move as digits are typed:

| Columns | Text |
| --- | --- |
| 0..13 | ` Go to line: ` |
| 13..14 | `[` |
| 14..22 | the field, 8 columns, padded with spaces |
| 22..23 | `]` |
| 23..24 | one space |
| 24..30 | `[ Go ]` |
| 31.. | ` No such line` only while `rejected` is set |

`go_button_range` returns `24..30`, clamped to the bar width. It is the only hit test for the button. Paint and the click use that range.

The field starts empty on a fresh open. The caret cell is `text_field::field_spans` with the caret at `input.chars().count()`, then spaces out to 8 columns. The cell is always shown, because this field is always the focused one. The hardware cursor stays where `compute_cursor_position` puts it today. That function does not hide the cursor for find, and it does not hide it for this bar.

Digits append. Any other character is ignored. Backspace deletes the last digit. A paste keeps ASCII digits in order and drops everything else. A paste with no digits leaves the field as it is. Left and Right do not move inside the field.

`007` is line 7. Enter, or a click on `[ Go ]`, jumps when `parse_line` returns a number from 1 through `Buffer::line_count`. The caret becomes `rope.line_to_byte` of that line minus 1. `clear_selection` runs. The line is scrolled into view with the ensure helper a caret move already uses: `ensure_cursor_visible_wrapped` when word wrap is on, `ensure_cursor_visible` when it is off. The bar closes. The move does not push an undo entry and does not bump `generation`.

`parse_line` returns `None` for an empty string, a non-digit, `0`, or a digit string that does not fit in `usize`. That result, and a number greater than `line_count`, set `rejected` and do not move the caret. `No such line` is the notice. The next change to `input` clears `rejected`. A Backspace or a paste that does not change `input` leaves it set.

Esc closes the bar and leaves the caret. On the desktop, `Ctrl+G` toggles the bar. Choosing **Tools → Go to Line** calls `open_goto`. If the bar is already open, the digits stay and `rejected` clears. While the bar is open, `any_modal_open` is true, so leftover keys and the editor scrollbars do not act. A click in the editor text still moves the caret, matching find. `Ctrl+A` does nothing while this bar is open. Edit → Select All still selects the buffer and leaves the bar open. Other Ctrl chords keep their meaning. `Ctrl+F` still opens find, which closes this bar.

Switching tabs leaves the bar and the typed digits up. Enter jumps in the active buffer.

On the desktop the bar uses the same chrome styles the find bar already paints (`Rgb(50, 50, 70)` background, white and dim foreground, accent on the brackets). It does not add a theme role and it does not restyle find. On Idun the bar uses the named foregrounds find uses: `editor_fg` for the label, button, and notice, and the accent for the brackets. No `Color::Rgb`. The button uses the accent while the pointer is on `go_button_range`. `App.goto_go_hover` stores that, set from the mouse-move path, and Idun leaves it false.

## State and wiring

`src/ui/goto.rs` is presentation and the pure parse. `src/ui/mod.rs` declares it next to `find`.

```rust
pub struct GotoState {
    pub input: String,
    pub rejected: bool,
}

pub fn parse_line(input: &str) -> Option<usize>
pub fn go_button_range(width: usize) -> std::ops::Range<usize>
pub fn render_bar(frame, area, state, theme, idun, go_hover: bool)
```

`App.goto_state: Option<GotoState>` sits beside `find_state`.

- `open_goto` clears find, and if the bar is already open it keeps `input` and clears `rejected`. Otherwise it stores an empty `GotoState`. On the desktop it clears `panel_focus` and leaves the panels open, so the next digit reaches the field. On Idun it calls `close_open_list` first, the same close `Ctrl+F` uses, so a full-screen panel is gone and the row is visible.
- `close_goto` sets `goto_state` to `None` and clears `goto_go_hover`.
- `toggle_goto` closes it when open and calls `open_goto` when closed. The desktop `Ctrl+G` arm is `KeyCode::Char('g') if !app.idun`. On Idun that arm does not run, and `idun_ctrl` still treats `Ctrl+G` as help.
- `goto_insert_digit`, `goto_backspace`, and `goto_paste_digits` edit `input` and clear `rejected` only when `input` changes.
- `goto_submit` is Enter and the button click.

`toggle_find` and the Find & Replace menu arm clear `goto_state` before they show find. `apply_bracketed_paste` feeds the goto field when `goto_state` is `Some`, including when a menu is also open, and does not insert that paste into the buffer.

Key order matches find. `Ctrl+G` and `Ctrl+F` run in the control block, so they still fire when a side panel has the keyboard. Digits and Backspace edit the field before menu keys, including while a menu is open. Enter submits only when no menu is open. Esc closes this bar before the menu Esc arm. While a side panel has `panel_focus`, its other keys still win, matching find. A fresh open has cleared that focus.

`tools_menu_items` inserts the item immediately after `Find & Replace (Ctrl+F)`. The desktop label is `Go to Line (Ctrl+G)`. The Idun label is `Go to Line`. `dispatch_label` strips the chord, and the menu arm matches `Go to Line` and calls `open_goto`. `MENU_BLOCK_COLS` stays 34.

The click handler, on left down, before the editor click: if `goto_state` is `Some`, the row is the single row above the status bar (`height - 2`), and the column is inside `go_button_range`, call `goto_submit` and skip the editor.

## Help and docs

Desktop help, Shortcuts, gains a **Go to Line** group immediately after **Find & Replace**:

| Left | Right |
| --- | --- |
| `Ctrl+G` | `Open the bar. Tools does too` |
| `Enter / [ Go ]` | `Jump. A missing line stays` |
| `Esc` | `Close the bar` |

Idun help does not gain a row. `idun_help_is_one_commodore_page` stays green. The `Save As, lists, spelling` line stays the menu pointer.

README, under the menus: one bullet after Find & Replace. **Tools → Go to Line** opens the one-row bar. The number counts from 1. Enter or `[ Go ]` moves the caret to the start of that line and closes the bar. A missing line leaves the bar open and shows `No such line`. Esc closes it. The desktop shortcut is Ctrl+G. On the Idun terminal the Tools item opens it, and Ctrl+G stays help. The shortcut table gains a row after Find: `Go to line` / `Ctrl+G`. The Select all row says the chord applies while Find and Go to Line are closed.

`AGENTS.md` records the bar next to the find-bar notes: the slot, the mutual close, the desktop chord, the Idun menu item with no chord, the 1-based line, the stay-open notice, and the fixed `[ Go ]` columns. The text-field bullet gains one sentence: the Go to Line field always shows the caret cell. Section 7 gains one manual item: open it from `Ctrl+G` and from Tools, jump to a line, reject a missing line, close it with Esc, and on Idun open it from Tools while `Ctrl+G` still opens help.

`docs/Todo-List.md` points at this spec and stays unchecked until the feature is implemented. The implementation checks it off.

## Tests

- `parse_line("1")` is 1, `parse_line("007")` is 7, and `""`, `"0"`, `"12a"`, and a digit string that overflows `usize` are `None`.
- On a five-line buffer, submit of `5` sets the caret to the first byte of the last line, clears a selection, closes the bar, and leaves the undo stack unchanged. Submit of `6`, `0`, and an empty field sets `rejected`, does not move the caret, and leaves the bar open. A digit after that clears `rejected`.
- `open_goto` clears `find_state`. `toggle_find` clears `goto_state`. Opening when the bar is already open keeps the digits and clears `rejected`.
- A paste of `a1b2` leaves `12`. A paste of `abc` leaves the field unchanged.
- Tools order is Find & Replace, then Go to Line. The Idun label has no chord. The desktop label contains `Ctrl+G`.
- `go_button_range(80)` is `24..30`. A click on that range in the bar row submits. A click in the editor text while the bar is open moves the caret.
- The painted row contains ` Go to line: `, `[ Go ]`, and, only when `rejected`, `No such line`. The Idun spans contain no `Color::Rgb`.
- Desktop `Ctrl+G` opens the bar. Idun `Ctrl+G` still opens help and does not set `goto_state`.
- `Ctrl+A` while the bar is open does not select the buffer.

## Out of scope

A column (`120:15`) or a relative jump (`+10`). Remembering the last number after the bar closes. Selecting the jumped line. An Idun chord. A new theme role. Restyling the find bar. BASIC line renumber, which is a separate todo.
