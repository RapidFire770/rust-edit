# Large-file performance Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Stop the editor from rebuilding a large wrapped file on an idle timer, and stop a keystroke from rewrapping and re-highlighting that whole file.

**Architecture:** A timeout draws only for an edge drag, a spell underline that just settled, or a disk stamp that changed. A caret blink flips the hardware cursor and does not draw. Idun does not blink. The buffer keeps one `WrapLayout` and splices the lines an edit touched. Syntax checkpoints at or before that line stay; the paint resumes from the nearest one. Undo, redo, reload, and replace-all still drop both caches.

**Tech Stack:** Rust 2021, ratatui 0.30, crossterm 0.29, ropey, syntect. No new crate.

## Global Constraints

- No new crate. No extra thread. No Rayon. Syntect stays single-threaded and on the UI thread.
- Do not change `DISK_POLL` (500 ms), `BLINK_INTERVAL` (533 ms), or `SPELL_SETTLE` (750 ms).
- Idun never has a blink deadline. `AnsiBackend` cursor hide and show stay no-ops.
- A checkpoint at line L is kept when the edit is on line L or later. Drop checkpoints with line greater than the edit. Do not keep a checkpoint past the edit.
- Undo, redo, `replace_document` (reload), and `replace_all` call `discard_local_edit`. They may rebuild the layout once and re-parse from line 0.
- `visible_logical_window`'s signature and tests stay. Production uses `logical_window` on the cached layout.
- An `&App` reader uses the cache on a hit and may call `compute_layout` only on a miss, without storing it. `render_wrapped` does not miss and does not call `compute_layout`.
- Cloning a `WrapLayout` is allowed. Calling `compute_layout` on the whole rope to avoid the clone is not, once the cache matches.
- Spellcheck grows no checkpoint store of its own. It resumes from `HighlightCache::resume_at`.
- Spec: `docs/superpowers/specs/2026-12-01-pi-performance-design.md`.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` must pass. If `cargo` is the broken zcode proxy, use `$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo`.

---

### Task 1: Timeout plan

**Files:**
- Modify: `src/main.rs` (next to `blink_is_due`)
- Test: `src/main.rs` `mod cursor_blink_tests`

**Interfaces:**
- Consumes: nothing
- Produces:
  - `TimeoutWake { blink_due: bool, dragging_edge: bool, spell_due: bool, disk_due: bool }`
  - `WakePlan { check_disk: bool, toggle_cursor: bool, redraw: bool }`
  - `fn plan_timeout(wake: TimeoutWake) -> WakePlan`

- [ ] **Step 1: Write the failing test**

Add to `cursor_blink_tests`:

```rust
#[test]
fn timeout_redraws_for_edge_and_spell_only() {
    let idle = plan_timeout(TimeoutWake {
        blink_due: false,
        dragging_edge: false,
        spell_due: false,
        disk_due: false,
    });
    assert_eq!(
        idle,
        WakePlan {
            check_disk: false,
            toggle_cursor: false,
            redraw: false,
        }
    );
    let disk = plan_timeout(TimeoutWake {
        blink_due: false,
        dragging_edge: false,
        spell_due: false,
        disk_due: true,
    });
    assert!(disk.check_disk);
    assert!(!disk.redraw);
    assert!(!disk.toggle_cursor);
    let blink = plan_timeout(TimeoutWake {
        blink_due: true,
        dragging_edge: false,
        spell_due: false,
        disk_due: false,
    });
    assert!(blink.toggle_cursor);
    assert!(!blink.redraw);
    let edge = plan_timeout(TimeoutWake {
        blink_due: true,
        dragging_edge: true,
        spell_due: false,
        disk_due: true,
    });
    assert!(edge.redraw && edge.check_disk && edge.toggle_cursor);
    let spell = plan_timeout(TimeoutWake {
        blink_due: false,
        dragging_edge: false,
        spell_due: true,
        disk_due: false,
    });
    assert!(spell.redraw);
    assert!(!spell.check_disk);
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib timeout_redraws_for_edge_and_spell_only -- --exact`

This crate is a binary. Run: `cargo test timeout_redraws_for_edge_and_spell_only -- --exact`

Expected: FAIL, `plan_timeout` not found.

- [ ] **Step 3: Write the function**

Place above `cursor_blink_tests`. Both types derive `Clone, Copy, Debug, PartialEq, Eq`.

```rust
fn plan_timeout(wake: TimeoutWake) -> WakePlan {
    WakePlan {
        check_disk: wake.disk_due,
        toggle_cursor: wake.blink_due,
        redraw: wake.dragging_edge || wake.spell_due,
    }
}
```

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test timeout_redraws_for_edge_and_spell_only -- --exact`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/main.rs
git commit -m "$(cat <<'EOF'
test(ui): plan which idle timeouts redraw

EOF
)"
```

### Task 2: Idle wait uses the plan

**Files:**
- Modify: `src/main.rs` `run_app`

**Interfaces:**
- Consumes: `plan_timeout`, `TimeoutWake`, `WakePlan` from Task 1
- Produces: the wait loop behavior in the spec. No new public API.

- [ ] **Step 1: Track the last disk stat**

In `run_app`, next to `last_blink`:

```rust
let mut last_disk_check = Instant::now();
```

- [ ] **Step 2: Blink at the top of the wait does not draw**

Replace the block that begins `let cursor_should_blink` and `break 'wait` on blink. Cursor blinks only outside Idun:

```rust
let cursor_should_blink = !app.idun
    && idun_focus_cursor(app).is_none()
    && compute_cursor_position(app).is_some();
if blink_is_due(last_blink, BLINK_INTERVAL, cursor_should_blink) {
    cursor_blink_on = !cursor_blink_on;
    last_blink = Instant::now();
    apply_hardware_cursor(terminal, app, cursor_blink_on);
}
```

Add this function next to `compute_cursor_position`. It is the same cursor placement the outer loop already does after a draw. It does not call `terminal.draw`.

```rust
fn apply_hardware_cursor<B: Backend>(terminal: &mut Terminal<B>, app: &App, blink_on: bool) {
    if let Some((x, y)) = idun_focus_cursor(app) {
        terminal.set_cursor_position((x, y)).ok();
        terminal.show_cursor().ok();
    } else if let Some((x, y)) = compute_cursor_position(app) {
        if blink_on {
            terminal.set_cursor_position((x, y)).ok();
            terminal.show_cursor().ok();
        } else {
            terminal.hide_cursor().ok();
        }
    } else {
        terminal.hide_cursor().ok();
    }
    terminal.backend_mut().flush().ok();
}
```

The poll timeout still uses `next_blink_timeout(..., cursor_should_blink)`, so Idun waits on disk, spell, edge, or `IDLE_POLL`, not on the 533 ms blink.

- [ ] **Step 3: Replace the timeout branch**

`spell_due` is true only when this wait was armed with a remain and that remain is now zero. Capture the remain before polling:

```rust
let spell_remain = app.spell_settle_timeout(Instant::now());
let spell_armed = spell_remain.is_some();
if let Some(remain) = spell_remain {
    poll_timeout = poll_timeout.min(remain);
}
```

Remove the old unconditional `spell_settle_timeout` min that this replaces. After `timed_out` is true, replace the body that always `break 'wait`s. Keep the edge-scroll mutations that already run when `edge` is `Some`. Then:

```rust
let disk_due = app.buffers.iter().any(|b| b.path.is_some())
    && last_disk_check.elapsed() >= DISK_POLL;
let spell_due = spell_armed && app.spell_settle_timeout(Instant::now()).is_none();
let plan = plan_timeout(TimeoutWake {
    blink_due: blink_is_due(last_blink, BLINK_INTERVAL, cursor_should_blink),
    dragging_edge: edge.is_some(),
    spell_due,
    disk_due,
});
let mut redraw = plan.redraw;
if plan.check_disk {
    if app.check_external_changes() {
        redraw = true;
    }
    last_disk_check = Instant::now();
}
if plan.toggle_cursor {
    cursor_blink_on = !cursor_blink_on;
    last_blink = Instant::now();
    if !redraw {
        apply_hardware_cursor(terminal, app, cursor_blink_on);
    }
}
if redraw {
    break 'wait;
}
continue 'wait;
```

Delete the old "always redraw on timeout" `check_external_changes` plus `break 'wait`. A real input batch below this branch is unchanged, including the cursor-moved blink reset and `batch_needs_redraw`.

- [ ] **Step 4: Run the blink tests and a wrap cursor test**

Run: `cargo test cursor_blink_tests -- --test-threads=8`

Expected: PASS. The existing blink timeout tests do not start the loop. They still pass.

Run: `cargo test compute_cursor_position -- --test-threads=8`

Expected: PASS. This task does not change cursor math.

- [ ] **Step 5: Commit**

```bash
git add src/main.rs
git commit -m "$(cat <<'EOF'
fix(ui): do not redraw a frame to blink or to stat an unchanged file

EOF
)"
```

### Task 3: Splice a wrap layout

**Files:**
- Modify: `src/wrap.rs`
- Test: `src/wrap.rs` `mod tests`

**Interfaces:**
- Consumes: `compute_layout`, `WrapLayout`
- Produces:
  - `pub fn logical_window(layout: &WrapLayout, scroll_screen_row: usize, visible_screen_rows: usize) -> (usize, usize)`
  - `pub fn replace_lines(layout: &mut WrapLayout, rope: &Rope, start_line: usize, old_count: usize, new_count: usize, width: usize, tab_size: u8, byte_delta: isize) -> bool`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn replace_lines_matches_a_full_layout() {
    let mut rope = Rope::from_str("one two three four\nsecond line here\nthird\n");
    let width = 8usize;
    let mut layout = compute_layout(&rope, 0, rope.len_lines(), width, 4);
    rope.insert(rope.line_to_char(1), "YY\n");
    assert!(replace_lines(&mut layout, &rope, 1, 1, 2, width, 4, 3));
    let full = compute_layout(&rope, 0, rope.len_lines(), width, 4);
    assert_eq!(layout.breaks, full.breaks);
    assert_eq!(layout.total_screen_rows, full.total_screen_rows);

    let mut rope = Rope::from_str("alpha\nbeta\ngamma\n");
    let mut layout = compute_layout(&rope, 0, rope.len_lines(), 40, 4);
    let nl = rope.line_to_char(1) - 1;
    rope.remove(nl..nl + 1);
    assert!(replace_lines(&mut layout, &rope, 0, 2, 1, 40, 4, -1));
    let full = compute_layout(&rope, 0, rope.len_lines(), 40, 4);
    assert_eq!(layout.breaks, full.breaks);
    assert_eq!(layout.total_screen_rows, full.total_screen_rows);
}

#[test]
fn replace_lines_rejects_an_empty_splice_and_a_start_past_the_end() {
    let rope = Rope::from_str("ab\ncd\n");
    let mut layout = compute_layout(&rope, 0, rope.len_lines(), 10, 4);
    let before = layout.clone();
    assert!(!replace_lines(&mut layout, &rope, 0, 1, 0, 10, 4, 0));
    assert!(!replace_lines(&mut layout, &rope, 9, 1, 1, 10, 4, 0));
    assert_eq!(layout.breaks, before.breaks);
    assert_eq!(layout.total_screen_rows, before.total_screen_rows);
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test replace_lines_ -- --test-threads=8`

Expected: FAIL, `replace_lines` not found.

- [ ] **Step 3: Extract `logical_window` and add `replace_lines`**

Change `visible_logical_window` so it computes the layout and returns `logical_window(&layout, scroll_screen_row, visible_screen_rows)`. Move the body from `if layout.total_screen_rows == 0` through the return into:

```rust
pub fn logical_window(
    layout: &WrapLayout,
    scroll_screen_row: usize,
    visible_screen_rows: usize,
) -> (usize, usize) {
    let n = layout.breaks.len();
    if layout.total_screen_rows == 0 {
        return (0, 1);
    }
    let vis = visible_screen_rows.max(1);
    let max_scroll = layout.total_screen_rows.saturating_sub(vis);
    let scroll_screen_row = scroll_screen_row.min(max_scroll);
    let start_line = first_logical_line_for_screen_row(layout, scroll_screen_row);
    let mut prefix = 0usize;
    for line_breaks in layout.breaks.iter().take(start_line) {
        prefix += line_breaks.len() + 1;
    }
    let target_end_row = scroll_screen_row + vis;
    let mut acc = prefix;
    let mut end_line = start_line;
    for (i, line_breaks) in layout.breaks.iter().enumerate().skip(start_line) {
        let rows = line_breaks.len() + 1;
        if acc + rows >= target_end_row {
            end_line = i + 1;
            break;
        }
        acc += rows;
        end_line = i + 1;
    }
    let count = end_line
        .saturating_sub(start_line)
        .max(1)
        .min(n.saturating_sub(start_line).max(1));
    (start_line, count)
}
```

`n` used to be `rope.len_lines()`. A full layout has one `breaks` entry per logical line, which is the same count.

```rust
pub fn replace_lines(
    layout: &mut WrapLayout,
    rope: &Rope,
    start_line: usize,
    old_count: usize,
    new_count: usize,
    width: usize,
    tab_size: u8,
    byte_delta: isize,
) -> bool {
    if new_count == 0 || start_line > layout.breaks.len() {
        return false;
    }
    let end = start_line.saturating_add(old_count).min(layout.breaks.len());
    if start_line > end {
        return false;
    }
    let old_rows: usize = layout
        .breaks
        .iter()
        .skip(start_line)
        .take(end - start_line)
        .map(|breaks| breaks.len() + 1)
        .sum();
    let fresh = compute_layout(rope, start_line, new_count, width, tab_size);
    layout.breaks.splice(start_line..end, fresh.breaks);
    layout.total_screen_rows = layout
        .total_screen_rows
        .saturating_sub(old_rows)
        .saturating_add(fresh.total_screen_rows);
    true
}
```

- [ ] **Step 4: Run wrap tests**

Run: `cargo test wrap:: -- --test-threads=8`

Expected: PASS, including the existing `visible_logical_window_*` tests.

- [ ] **Step 5: Commit**

```bash
git add src/wrap.rs
git commit -m "$(cat <<'EOF'
feat(wrap): splice edited lines into an existing layout

EOF
)"
```

### Task 4: Buffer cache and local edits

**Files:**
- Modify: `src/buffer.rs` (`Buffer`, `new`, `placeholder`, `adjust_scroll`, the mutation methods named in the spec)
- Test: `src/buffer.rs` `mod tests`

**Interfaces:**
- Consumes: `wrap::replace_lines`, `wrap::compute_layout`, `WrapLayout`
- Produces:
  - `Buffer::ensure_wrap_layout(&mut self)`
  - `Buffer::cached_wrap(&self) -> Option<&WrapLayout>`
  - `Buffer::record_edit(&mut self, start_line: usize, old_count: usize, new_count: usize, byte_delta: isize)`
  - `Buffer::discard_local_edit(&mut self)`
  - `local_edit_from: Option<usize>`, `force_rehighlight: bool` (read by Task 6)

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn typed_character_and_newline_patch_the_wrap_cache() {
    let mut b = Buffer::from_str("alpha beta gamma\nsecond\nthird\n", None);
    b.word_wrap = true;
    b.visible_width = 8;
    b.tab_size = 4;
    b.ensure_wrap_layout();
    b.insert_char('Z');
    let patched = b.cached_wrap().unwrap().clone();
    let full = crate::wrap::compute_layout(&b.rope, 0, b.line_count(), 8, 4);
    assert_eq!(patched.breaks, full.breaks);
    assert_eq!(patched.total_screen_rows, full.total_screen_rows);
    b.newline_with_indent(4);
    let patched = b.cached_wrap().unwrap().clone();
    let full = crate::wrap::compute_layout(&b.rope, 0, b.line_count(), 8, 4);
    assert_eq!(patched.breaks, full.breaks);
    assert_eq!(patched.total_screen_rows, full.total_screen_rows);
    b.undo();
    assert!(b.cached_wrap().is_none());
    b.ensure_wrap_layout();
    let rebuilt = b.cached_wrap().unwrap().clone();
    let full = crate::wrap::compute_layout(&b.rope, 0, b.line_count(), 8, 4);
    assert_eq!(rebuilt.breaks, full.breaks);
}
```

`Buffer::from_str` is the existing constructor tests use. If its signature differs, build the buffer the way `make_wrapping_buffer` does and then `insert` the text.

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test typed_character_and_newline_patch_the_wrap_cache -- --exact`

Expected: FAIL, `ensure_wrap_layout` not found.

- [ ] **Step 3: Store the cache and record every local edit**

Add to `Buffer`, and initialize both `new` and `placeholder` with `wrap_cache: None`, `local_edit_from: None`, `force_rehighlight: false`:

```rust
wrap_cache: Option<CachedWrap>,
/// First logical line of edits since the last highlight fill.
/// `None` with `force_rehighlight` means the next fill starts at line 0.
local_edit_from: Option<usize>,
force_rehighlight: bool,
```

```rust
struct CachedWrap {
    width: usize,
    tab_size: u8,
    layout: crate::wrap::WrapLayout,
}
```

```rust
pub fn ensure_wrap_layout(&mut self) {
    if !self.word_wrap {
        return;
    }
    let width = self.visible_width.max(1);
    let tab = self.tab_size;
    let matches = self
        .wrap_cache
        .as_ref()
        .is_some_and(|cache| cache.width == width && cache.tab_size == tab);
    if matches {
        return;
    }
    self.wrap_cache = Some(CachedWrap {
        width,
        tab_size: tab,
        layout: crate::wrap::compute_layout(&self.rope, 0, self.line_count(), width, tab),
    });
}

pub fn cached_wrap(&self) -> Option<&crate::wrap::WrapLayout> {
    let width = self.visible_width.max(1);
    self.wrap_cache.as_ref().and_then(|cache| {
        (cache.width == width && cache.tab_size == self.tab_size).then_some(&cache.layout)
    })
}

fn record_edit(&mut self, start_line: usize, old_count: usize, new_count: usize, byte_delta: isize) {
    self.local_edit_from = Some(
        self.local_edit_from
            .map_or(start_line, |prev| prev.min(start_line)),
    );
    let width = self.visible_width.max(1);
    let tab = self.tab_size;
    let Some(cache) = self.wrap_cache.as_mut() else {
        return;
    };
    if cache.width != width || cache.tab_size != tab {
        self.wrap_cache = None;
        return;
    }
    if !crate::wrap::replace_lines(
        &mut cache.layout,
        &self.rope,
        start_line,
        old_count,
        new_count,
        width,
        tab,
        byte_delta,
    ) {
        self.wrap_cache = None;
    }
}

pub(crate) fn discard_local_edit(&mut self) {
    self.wrap_cache = None;
    self.local_edit_from = None;
    self.force_rehighlight = true;
}
```

Helper, used before the rope changes:

```rust
fn lines_touched(rope: &Rope, start: usize, removed: usize) -> (usize, usize) {
    let len = rope.len_bytes();
    let start = start.min(len);
    let start_line = if len == 0 {
        0
    } else {
        rope.byte_to_line(start)
    };
    let old_count = if removed == 0 || len == 0 {
        1
    } else {
        let last = (start + removed - 1).min(len - 1);
        let mut old_count = rope.byte_to_line(last).saturating_sub(start_line) + 1;
        let next = last + 1;
        if next < len && rope.byte(last) == b'\n' {
            let follow = rope.byte_to_line(next);
            if follow >= start_line + old_count {
                old_count += 1;
            }
        }
        old_count
    };
    (start_line, old_count)
}
```

In `insert`, `backspace`, `delete`, `replace_byte_range`, and `newline_with_indent`: capture `(start_line, old_count)`, `len_lines()`, and `self.rope.len_bytes()` before the rope change, using the byte start of the removal (or the insertion point when `removed == 0`) and the removed byte length. After the rope change and before `bump_generation`:

```rust
let new_count = (old_count as isize + self.line_count() as isize - lines_before as isize).max(0) as usize;
let byte_delta = self.rope.len_bytes() as isize - bytes_before as isize;
self.record_edit(start_line, old_count, new_count, byte_delta);
```

Selection replace counts the selected byte length as `removed`. A plain insert uses `removed = 0`.

`indent` and `dedent` already know `start_line` and `end_line` before they edit. Line count does not change, but the byte length may. Capture `self.rope.len_bytes()` before the loop. After the loop:

```rust
let byte_delta = self.rope.len_bytes() as isize - bytes_before as isize;
self.record_edit(start_line, end_line - start_line + 1, end_line - start_line + 1, byte_delta);
```

`toggle_line_comment` and `toggle_basic_line_comment` same, with their `start_line` and `end_line`. `toggle_block_comment` can insert lines. Capture `lines_before`, `self.rope.len_bytes()`, and `(start_line, old_count)` from `comment_line_span()` before the edit. `old_count` is `end_line - start_line + 1`. After the edit use the `new_count` formula above and pass `self.rope.len_bytes() as isize - bytes_before as isize`.

`undo`, `redo`, and `replace_document` call `discard_local_edit()` immediately before `bump_generation()`. `App::replace_all` does too, in `src/app.rs`, on the buffer it just replaced.

`adjust_scroll` under wrap replaces its `compute_layout` call with:

```rust
self.ensure_wrap_layout();
let layout = self
    .wrap_cache
    .as_ref()
    .expect("ensure_wrap_layout fills the cache")
    .layout
    .clone();
self.ensure_cursor_visible_wrapped(&layout, self.visible_lines.max(1));
```

The clone happens because `ensure_cursor_visible_wrapped` borrows `self`.

- [ ] **Step 4: Run the new test and the wrap buffer tests**

Run: `cargo test typed_character_and_newline_patch_the_wrap_cache -- --exact`

Expected: PASS

Run: `cargo test buffer::tests:: -- --test-threads=8`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/buffer.rs src/app.rs
git commit -m "$(cat <<'EOF'
feat(buffer): patch the wrap layout on a local edit

EOF
)"
```

### Task 5: Frame and input use the cache

**Files:**
- Modify: `src/app.rs` (`apply_editor_viewport`, `jump_to_byte`, `toggle_word_wrap`, `jump_to_match_index`)
- Modify: `src/main.rs` (`active_wrap_layout`, `compute_cursor_position`, wheel totals, drag-edge totals, mouse wrap totals, `scrollbar_target_for_row`)
- Modify: `src/ui/editor.rs` (`render`, `render_wrapped`)

**Interfaces:**
- Consumes: `ensure_wrap_layout`, `cached_wrap`, `logical_window` from Tasks 3 and 4
- Produces: one layout build per cold buffer, zero full walks on a warm frame

- [ ] **Step 1: Point the viewport at the cache**

In `apply_editor_viewport`, inside the per-buffer wrap branch, replace `total_screen_rows(...)` with:

```rust
b.ensure_wrap_layout();
let total = b.cached_wrap().map(|layout| layout.total_screen_rows).unwrap_or(0);
b.clamp_scroll_wrapped(total);
```

Replace the `visible_logical_window(...)` call with:

```rust
self.active_buffer_mut().ensure_wrap_layout();
let (start, count) = {
    let buf = self.active_buffer();
    let layout = buf.cached_wrap().expect("wrap cache filled for the viewport");
    crate::wrap::logical_window(layout, scroll_row, vis_h)
};
```

`jump_to_byte`, `toggle_word_wrap`, and `jump_to_match_index` call `ensure_wrap_layout` and clone `cached_wrap()` instead of `compute_layout` / `total_screen_rows`. `toggle_word_wrap` does this for every buffer when turning wrap on.

- [ ] **Step 2: Point input and paint at the cache**

`active_wrap_layout` becomes `fn active_wrap_layout(app: &mut App) -> Option<WrapLayout>`. Callers already pass `&mut App`. Body:

```rust
if !app.config.word_wrap {
    return None;
}
let tab = app.config.tab_size;
let buf = app.active_buffer_mut();
buf.tab_size = tab;
buf.ensure_wrap_layout();
buf.cached_wrap().cloned()
```

Update the four call sites (`Up`, `Down`, `editor_page`, and the mouse path around the wrap layout local). They keep using the owned layout.

`compute_cursor_position` and `scrollbar_target_for_row` are `&App`. Use `cached_wrap` when it is `Some`. On `None`, keep today's `compute_layout` / `total_screen_rows` call. Do not store that result.

Wheel, drag-edge, and mouse-drag totals have `&mut App`. `ensure_wrap_layout`, then `cached_wrap().map(|layout| layout.total_screen_rows)`.

In `render_wrapped`, delete the full-buffer `compute_layout`. The first lines become:

```rust
let full_layout = buf
    .cached_wrap()
    .expect("apply_editor_viewport fills the wrap cache before paint");
```

The vertical scrollbar in `render` uses `buf.cached_wrap().map(|layout| layout.total_screen_rows).unwrap_or(0)` instead of `total_screen_rows(...)`.

- [ ] **Step 3: Run the wrap and cursor suites**

Run: `cargo test wrap:: buffer::tests:: cursor_blink_tests -- --test-threads=8`

Expected: PASS. Existing tests that call `compute_cursor_position` under wrap without a frame take the miss path and still return a cell.

- [ ] **Step 4: Commit**

```bash
git add src/app.rs src/main.rs src/ui/editor.rs
git commit -m "$(cat <<'EOF'
fix(ui): reuse one wrap layout for the frame and the caret

EOF
)"
```

### Task 6: Checkpoints survive a local edit

**Files:**
- Modify: `src/highlight_cache.rs`
- Modify: `src/app.rs` `refresh_highlight_cache`
- Modify: `src/buffer.rs` (fields already added in Task 4; this task reads and clears them)
- Test: `src/highlight_cache.rs` `mod tests`, `src/spellcheck.rs` `mod tests`

**Interfaces:**
- Consumes: `local_edit_from`, `force_rehighlight` on `Buffer`
- Produces:
  - `HighlightCache::ensure_window_edited(..., edit_from: Option<usize>, full: bool)`
  - `ensure_window` delegates with `edit_from: None, full: false`

- [ ] **Step 1: Write the failing highlight test**

Add next to `generation_change_invalidates`. Use `comment_across_checkpoint_lines`, which puts `/*` on line 63 and `*/` on line 100.

```rust
#[test]
fn edit_after_a_checkpoint_does_not_reparse_the_prefix() {
    use std::cell::Cell;
    let sh = SyntaxHighlighter::new();
    let lines = comment_across_checkpoint_lines();
    let n = lines.len();
    let mut cache = HighlightCache::new();
    cache.ensure_window(&sh, line_at(&lines), n, 150, 20, Language::Rust, 1, 1);
    let first = Cell::new(usize::MAX);
    cache.ensure_window_edited(
        &sh,
        |i| {
            first.set(first.get().min(i));
            lines[i].clone()
        },
        n,
        150,
        20,
        Language::Rust,
        2,
        1,
        Some(160),
        false,
    );
    assert!(
        first.get() >= 64,
        "resumed from line {}, checkpoint 64 was dropped",
        first.get()
    );
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let full = sh.highlight(&refs.join("\n"), Language::Rust);
    assert_eq!(
        cache.line_spans(90).and_then(|spans| spans.first().and_then(|s| s.style.fg)),
        full[90].first().and_then(|s| s.style.fg)
    );
}

#[test]
fn full_flag_reparses_from_line_zero() {
    use std::cell::Cell;
    let sh = SyntaxHighlighter::new();
    let lines = comment_across_checkpoint_lines();
    let n = lines.len();
    let mut cache = HighlightCache::new();
    cache.ensure_window(&sh, line_at(&lines), n, 150, 20, Language::Rust, 1, 1);
    let first = Cell::new(usize::MAX);
    cache.ensure_window_edited(
        &sh,
        |i| {
            first.set(first.get().min(i));
            lines[i].clone()
        },
        n,
        150,
        20,
        Language::Rust,
        2,
        1,
        Some(160),
        true,
    );
    assert_eq!(first.get(), 0);
}
```

Overscan is 64, so a view at line 150 starts the fill at line 86. The checkpoint at or before 86, and at or before the edit on line 160, is line 64 (`/*` is on line 63, so line 64 is inside the comment). Line 90 is inside that fill and inside the comment. A resume that dropped checkpoint 64 asks for line 0. `full: true` asks for line 0 even though `edit_from` is set. The strings are unchanged. This locks the resume, not a rope edit.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test edit_after_a_checkpoint_does_not_reparse_the_prefix full_flag_reparses_from_line_zero -- --test-threads=8`

Expected: FAIL, `ensure_window_edited` not found.

- [ ] **Step 3: Implement the partial drop**

```rust
pub fn ensure_window(
    &mut self,
    highlighter: &SyntaxHighlighter,
    line_at: impl Fn(usize) -> String,
    n_lines: usize,
    view_start: usize,
    view_count: usize,
    language: Language,
    generation: u64,
    source: u64,
) {
    self.ensure_window_edited(
        highlighter,
        line_at,
        n_lines,
        view_start,
        view_count,
        language,
        generation,
        source,
        None,
        false,
    );
}
```

Move the current body to `ensure_window_edited` with the two extra arguments at the end. Where the key mismatches, replace the unconditional `invalidate()`:

```rust
let same_doc = self.keys.is_some_and(|(_, _, cached_source, cached_palette)| {
    cached_source == source && cached_palette == palette_key && self.keys.unwrap().0 == language
});
if self.keys != Some((language, generation, source, palette_key)) {
    if same_doc && !full {
        if let Some(line) = edit_from {
            self.drop_checkpoints_after(line);
        } else {
            self.invalidate();
        }
    } else {
        self.invalidate();
    }
}
```

`same_doc` must not call `unwrap` on a `None` key. Write it as a match on `self.keys`. A language, source, or palette mismatch always `invalidate()`s.

```rust
fn drop_checkpoints_after(&mut self, line: usize) {
    self.checkpoints.retain(|(at, _)| *at <= line);
    self.spans.clear();
    self.frontier = None;
    self.start_line = 0;
    self.keys = None;
}
```

Clearing `keys` makes the rest of `ensure_window_edited` treat the cache as empty of spans and take `fill_from_checkpoint`, which reads the checkpoints just retained. Do not call `invalidate` from `drop_checkpoints_after`. At the end of the fill, the existing `self.keys = Some(...)` stores the new generation.

`generation_change_invalidates` calls `ensure_window` with no edit, so it still takes the full drop and still parses. Leave it.

- [ ] **Step 4: Pass the buffer flags through and clear them**

`refresh_highlight_cache` reads `local_edit_from` and `force_rehighlight` off the active buffer, calls `ensure_window_edited` with those values, then sets both back to `None` and `false`. A same-generation call still passes the flags. `ensure_window_edited` ignores them when the key already matches, and the clear means a later un-noted bump is a full drop.

- [ ] **Step 5: Write the spell replay test and make it pass**

Spell needs no new resume logic if Task 6's checkpoints are in place. Add this test in `spellcheck.rs` and run it. It fails if `sync` walks from line 0. The window starts near line 86 after overscan, so the kept checkpoint at or before that line is 64, not a later one.

```rust
#[test]
fn spell_sync_after_a_local_edit_starts_at_the_checkpoint() {
    let highlighter = SyntaxHighlighter::new();
    let engine = engine();
    let mut lines: Vec<String> = (0..200).map(|i| format!("// line {i} zz")).collect();
    let n = lines.len();
    let mut highlight = HighlightCache::new();
    highlight.ensure_window(&highlighter, |i| lines[i].clone(), n, 0, 30, Language::Rust, 1, 7);
    highlight.ensure_window(&highlighter, |i| lines[i].clone(), n, 150, 20, Language::Rust, 1, 7);
    lines[160].push_str(" qq");
    highlight.ensure_window_edited(
        &highlighter,
        |i| lines[i].clone(),
        n,
        150,
        20,
        Language::Rust,
        2,
        7,
        Some(160),
        false,
    );
    let mut seen = Vec::new();
    let mut cache = SpellCache::default();
    cache.sync(
        &engine,
        &highlighter,
        &highlight,
        Language::Rust,
        2,
        7,
        |i| {
            seen.push(i);
            lines[i].clone()
        },
        |_| 0,
    );
    let first = seen.iter().copied().min().unwrap_or(0);
    assert!(first >= 64, "replayed from line {first}");
}
```

`HighlightCache::resume_at` for a window that starts near line 86 returns checkpoint 64, because 128 is after that start. The replay's first line is that checkpoint. `>= 64` fails a walk from line 0. `Language::Rust` checks comments, and these lines are comments, so the engine runs. `engine()` is the existing test helper in this module.

Run: `cargo test edit_after_a_checkpoint_does_not_reparse_the_prefix full_flag_reparses_from_line_zero spell_sync_after_a_local_edit_starts_at_the_checkpoint generation_change_invalidates -- --test-threads=8`

Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add src/highlight_cache.rs src/app.rs src/spellcheck.rs
git commit -m "$(cat <<'EOF'
fix(highlight): keep parse checkpoints above a local edit

EOF
)"
```

### Task 7: Docs and the full check

**Files:**
- Modify: `AGENTS.md` (the highlight-cache bullet and the manual checklist in section 7)
- Modify: `docs/Todo-List.md` (check the large-file performance item)
- Modify: `docs/superpowers/specs/2026-12-01-pi-performance-design.md` status line to `Implemented` only after the checks below pass

**Interfaces:**
- Consumes: the behavior from Tasks 2, 5, and 6
- Produces: the agent notes matching the code

- [ ] **Step 1: Update AGENTS.md**

In the highlight-cache bullet, replace the sentence that says an edit drops every checkpoint and that every wrap frame rebuilds the layout four times. State the new rules: a local edit keeps checkpoints at or before the edited line; undo, redo, reload, and replace-all drop them; the wrap layout is cached on the buffer and patched with `replace_lines`; the idle loop does not draw for an unchanged stat or for a caret blink; Idun does not schedule a blink. Keep the paths to the findings note, this spec, and this plan.

Add one manual checklist row:

```markdown
- [ ] On the Pi, open `src/main.rs` with word wrap on. Sitting on the file leaves the core idle apart from a stat. An arrow key and a typed character near the bottom of the file do not each take seconds. A 500-line file stays as responsive as before. Undo still restores the text. A reload of a file changed on disk still prompts.
```

- [ ] **Step 2: Check the todo item**

In `docs/Todo-List.md`, mark the large-file Pi performance item done, and leave the findings, spec, and plan paths on it.

- [ ] **Step 3: Format, lint, and test**

Run: `cargo fmt`

Run: `cargo clippy --all-targets -- -D warnings`

Expected: no warnings.

Run: `cargo test -- --test-threads=8`

Expected: PASS. Fix any test that still expects a full reparse on a local edit, or a redraw that the timeout plan no longer requests. Do not weaken `generation_change_invalidates`: a generation change with no edit line still parses.

- [ ] **Step 4: Commit**

```bash
git add AGENTS.md docs/Todo-List.md docs/superpowers/specs/2026-12-01-pi-performance-design.md
git commit -m "$(cat <<'EOF'
docs: record the idle-redraw and local-edit cache rules

EOF
)"
```

The cartridge check in the new checklist row is for a person at the Pi after the musl binary is installed. It is not part of `cargo test`.
