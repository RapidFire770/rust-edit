# Large-file performance on a slow core

**Date:** 1 December 2026
**Status:** Implemented
**Measurements:** `docs/superpowers/notes/2026-12-01-pi-performance.md`

A 7098-line Rust file pegs one core of the Pi Zero 2 W while the editor sits still, and a typed character near the bottom of that file takes about three seconds. The same work is about 17× faster on the workstation, which is why it is easy to miss there. This design covers the three changes the measurements support. A background highlighter is out of scope. No new crate. No extra threads.

The bar, on that Pi, with `src/main.rs` open and word wrap on:

- Idle: the process is blocked in the wait. A `metadata` stat every 500 ms is fine. A frame rebuild on that timer is not.
- An arrow key or one scroll step, once the nearby lines have been highlighted: no full-file wrap walk.
- One typed character: the UI thread re-parses from the checkpoint at or before the edited line, not from line 0, and rewraps the lines that edit touched, not the file.
- The first scroll into an unparsed region may parse that gap once. The next character must not parse the prefix again.

Undo, redo, reload, format, and replace-all may rebuild the wrap layout once and re-parse from line 0. Those are not the typing path.

## 1. Wake the loop only for a real change

`run_app` draws, then waits. The wait is capped at 500 ms (`DISK_POLL`) whenever any buffer has a path, and at 533 ms (`BLINK_INTERVAL`) while the hardware cursor blinks. Both wakes break out of the wait, and the outer loop always calls `terminal.draw`. `check_external_changes` is a stat. An unchanged stamp still redraws. On Idun, `AnsiBackend::hide_cursor` and `show_cursor` do nothing, so the blink redraw does not blink.

After this change a timeout does not draw by itself.

`last_disk_check` starts at `Instant::now()` when the loop starts. A buffer with a path makes the disk deadline due every 500 ms from that instant. The spell deadline is due when the active buffer's composing-word hold has reached `SPELL_SETTLE` (750 ms). The edge-drag deadline stays 30 ms while a text drag is on an edge. The blink deadline is due only when all of these hold: the app is not in Idun mode, `compute_cursor_position` returns a cell, no popup is parking the cursor (`idun_focus_cursor` is `None`, which is also how a normal-mode popup hides the editor caret today), and 533 ms have passed since the last blink phase change. Idun never has a blink deadline.

On a timeout, in this order:

1. If the edge deadline is due, scroll and extend the drag as today. This timeout redraws.
2. If the disk deadline is due, call `check_external_changes` and set `last_disk_check` to now. This timeout redraws only when that call returns true.
3. If the spell deadline is due, this timeout redraws. Spell is due on the timeout that reaches the hold's settle time. It is not due on later timeouts while that same hold stays settled, so a quiet misspelling does not redraw again. A new hold (the next edit that stays in a word) arms it again.
4. If the blink deadline is due, flip `cursor_blink_on`, set `last_blink` to now, and show or hide the hardware cursor with `set_cursor_position` plus `show_cursor` or `hide_cursor`, then flush. This does not draw. If this same timeout is already redrawing, skip the direct cursor call. The draw path applies the new phase.

If none of those asked for a redraw, stay in the wait. Do not clear `last_blink` on a disk or spell wake. A key, paste, mouse action, resize, or `FocusGained` still leaves the wait through `batch_needs_redraw` and the cursor-moved check, unchanged. `Ctrl+L` / Idun `Ctrl+L` still sets `redraw_all` and draws on the next outer-loop pass.

The pure decision is `plan_timeout` in `src/main.rs`, so the wait loop does not grow a second copy of the rules:

```rust
struct TimeoutWake {
    blink_due: bool,
    dragging_edge: bool,
    spell_due: bool,
    disk_due: bool,
}

struct WakePlan {
    check_disk: bool,
    toggle_cursor: bool,
    redraw: bool,
}

fn plan_timeout(wake: TimeoutWake) -> WakePlan {
    WakePlan {
        check_disk: wake.disk_due,
        toggle_cursor: wake.blink_due,
        redraw: wake.dragging_edge || wake.spell_due,
    }
}
```

The loop ORs `check_external_changes()` into `redraw` only when `check_disk` is set. `blink_due` is false in Idun mode before `plan_timeout` is called.

What still redraws: a real key or mouse change, a drag-edge step, a spell underline becoming due, a disk stamp that changed (reload, prompt, or the deleted-file notice), and the first draw when the editor starts. What stops redrawing: an unchanged stat, and a caret phase change.

## 2. One wrap layout, patched on the edit

Word wrap builds a `WrapLayout` by walking every character. One idle frame does that four times (`apply_editor_viewport`, `visible_logical_window`, `render_wrapped`, the vertical scrollbar). A cursor key or a typed character does it once more (`active_wrap_layout` or `adjust_scroll`). The layout of line N does not depend on any other line. An edit replaces a contiguous run of logical lines.

`Buffer` holds:

```rust
struct CachedWrap {
    width: usize,
    tab_size: u8,
    layout: WrapLayout,
}
```

`ensure_wrap_layout(&mut self)` rebuilds with `compute_layout` when `word_wrap` is on and the cache is missing or its width or tab size disagrees with `visible_width.max(1)` and `tab_size`. `cached_wrap(&self) -> Option<&WrapLayout>` returns the layout when width and tab match. Callers that must mutate the buffer while they look at the layout clone that value. `WrapLayout` is already `Clone`. The clone is the borrow break. It is not another character walk. A cold cache on an `&mut Buffer` path calls `ensure_wrap_layout` first. `active_wrap_layout` takes `&mut App` so it can ensure, then clones.

`wrap::replace_lines(layout, rope, start_line, old_count, new_count, width, tab_size, byte_delta) -> bool` splices `compute_layout` of just `[start_line, start_line + new_count)` over `old_count` entries of `layout.breaks`, and fixes `total_screen_rows` by the difference in screen rows. After the splice every absolute offset in the tail (from `start_line + new_count` on) shifts by `byte_delta`. It returns false, and leaves the layout untouched, when `new_count == 0`, `start_line` is past the end of `breaks`, or a negative `byte_delta` would underflow a tail offset. The caller drops the cache on false. A true result must equal `compute_layout` of the whole rope at the same width and tab size, including when a later line wraps. That equality is the test.

`Buffer::record_edit(start_line, old_count, new_count, byte_delta)` patches the cache when it matches the current width and tab, and records the highlight line from section 3. `byte_delta` is the rope's byte length after the edit minus its length before, and it is the value passed to `replace_lines`. `Buffer::discard_local_edit()` drops the wrap cache and records a full highlight invalidation. Whole-buffer replacements use `discard_local_edit`: undo, redo, `replace_document` (and therefore reload), and `replace_all`.

Every other text mutation records one local edit after the rope is final. `start_line` is the line that contained the first removed byte, or the insertion point when nothing was removed. `old_count` is the number of logical lines that contained the removed bytes, or 1 when nothing was removed. A removal whose last byte is a newline also counts the following line when one exists, so a join is `old_count` 2 and `new_count` 1. `new_count` is `old_count + (len_lines after − len_lines before)`. That covers a typed character, backspace and delete (including joining a line), a newline, a paste, a selection replace, indent, dedent, and both comment toggles. The methods are `insert` (which `insert_char` uses), `backspace`, `delete`, `replace_byte_range`, `newline_with_indent`, `indent`, `dedent`, `toggle_line_comment`, `toggle_basic_line_comment`, and `toggle_block_comment`.

An `&mut` path ensures, then uses the cache: `Buffer::adjust_scroll`, `App::apply_editor_viewport`, `jump_to_byte`, `toggle_word_wrap`, `jump_to_match_index`, `active_wrap_layout`, the wheel and drag-edge totals, and the mouse-drag totals. `apply_editor_viewport` ensures every open buffer, then `ui/editor.rs` `render` and `render_wrapped` read `cached_wrap` and do not build a second layout. An `&App` reader that cannot ensure (`compute_cursor_position`, `scrollbar_target_for_row`) uses `cached_wrap` when it matches and, on a miss only, calls `compute_layout` for that answer without storing it. After the first viewport ensure, those readers hit. A miss is the pre-paint and unit-test case, not the idle frame.

`visible_logical_window` keeps its signature and its tests. The part after it has built a layout moves to `logical_window(layout, scroll_screen_row, visible_screen_rows) -> (usize, usize)`. Production calls `logical_window` with the cached layout. `visible_logical_window` becomes compute-then-`logical_window`, so the tests still describe the same window.

Turning wrap off leaves the cache in place and does not consult it. Turning wrap on, changing width, or changing tab size misses and rebuilds once on the next `ensure_wrap_layout`. A resize or a panel open is that one rebuild.

## 3. Keep syntax checkpoints across a local edit

A checkpoint at line L is the parse state that starts line L. It stays valid when the edit is on line L or later, because lines `[0, L)` did not change. `HighlightCache::ensure_window` gains no new rules for a same-generation call. A new method takes the edit:

```rust
pub fn ensure_window_edited(
    /* the existing ensure_window arguments */,
    edit_from: Option<usize>,
    full: bool,
)
```

`ensure_window` calls it with `edit_from: None` and `full: false`. Existing tests keep calling `ensure_window`.

When language, buffer id, or the Idun palette key changes, the cache still drops everything, including checkpoints. When only `generation` changes:

- `full` is true, or `edit_from` is `None`: drop everything, as today.
- `edit_from` is `Some(line)`: drop checkpoints whose line is greater than `line`. Keep the checkpoint at `line` and every earlier one. Clear `spans` and `frontier`. Do not clear checkpoints. The fill that already follows then resumes from the last checkpoint at or before the window.

An edit at line 0 keeps only checkpoint 0. An edit while the caret is on line 5000 keeps the checkpoints at or before 5000, so the paint walks from the checkpoint just above the viewport. An edit at line 10 while the viewport is on line 5000 drops the later checkpoints and walks from the last one at or before line 10. That walk is the cost of changing text above the window. Do not keep a checkpoint past the edit to avoid it. The state it stores is stale.

`Buffer` stores `local_edit_from: Option<usize>` and `force_rehighlight: bool`. `record_edit` sets `local_edit_from` to the minimum of the new start line and any line already stored. `discard_local_edit` sets `force_rehighlight` and clears `local_edit_from`. `App::refresh_highlight_cache` passes those two values into `ensure_window_edited` and then clears both. A generation bump with both clear is a full invalidation, which is how an un-noted mutation stays correct.

Spellcheck does not grow its own checkpoints. `SpellCache::sync` already replays from `HighlightCache::resume_at`. After a local edit the resume point is the kept checkpoint, so the spell walk is the same tail as the highlight walk. A test counts `line_at` calls and asserts the replay starts at that checkpoint rather than at line 0. Spellcheck stays off by default. This only removes the second full-file walk on a config that turned it on.

A local edit still bumps `generation`. The span window is still dropped and rebuilt for the visible lines. Scrolling with no edit is still a hit. Two buffers still cannot alias: a buffer-id change is a full drop.

## Out of scope

- A background or parallel highlighter. Syntect parses one buffer in order. Join-before-paint would still block the key.
- Turning wrap or syntax off on the Pi.
- Changing `DISK_POLL`, `BLINK_INTERVAL`, or `SPELL_SETTLE`.
- Caching `max_line_width` or the symbol scan differently. Both already run once per generation.

## Tests

Unit tests, not a Pi run, gate the change:

- `plan_timeout`: edge and spell set `redraw`. Disk sets `check_disk` and does not set `redraw`. Blink sets `toggle_cursor` and does not set `redraw`. All-false stays idle.
- `replace_lines` on a multi-line rope, for a one-line replacement, an inserted newline, and a deleted newline, equals `compute_layout` of the whole rope.
- `record_edit` through `insert_char` and `newline_with_indent` leaves `cached_wrap` equal to a full layout. `undo` leaves the cache empty until `ensure_wrap_layout`.
- A generation change with `edit_from: Some(line)` inside a block comment parses fewer lines than the buffer and the spans on both sides of the edit match a full `highlight`. A generation change with `full: true` still parses from line 0.
- Spell `sync` after that edited ensure does not call `line_at` for a line before the checkpoint it resumed from.

`cargo fmt` and `cargo clippy --all-targets -- -D warnings` pass. Existing wrap, highlight, blink, and spell tests stay green. `visible_logical_window` tests are unchanged because that function still computes a layout and then uses `logical_window`.

On the cartridge, after the build is installed: open `src/main.rs`, sit on it, and confirm one core is not held busy. Press an arrow. Type a character near the bottom. Neither one walks the whole file. Retake the four-layout and full-file syntax numbers from the findings note if the idle or typing cost is still in question. The desktop blink, the reload prompt, and wrap scrolling stay as they are.
