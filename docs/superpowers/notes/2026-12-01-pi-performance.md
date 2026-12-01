# Pi performance findings (1 Dec 2026)

Investigation of the large-file stall on the Idun cartridge and over SSH. Measurements are from the cartridge itself. The design for the three recommended changes is `docs/superpowers/specs/2026-12-01-pi-performance-design.md`. The implementation plan is `docs/superpowers/plans/2026-12-01-pi-performance.md`.

## What was measured

Cartridge: Raspberry Pi Zero 2 W, Alpine, aarch64 musl, 415 MB RAM, Cortex-A53 (`CPU part 0xd03`), 4 cores. During the run `cpu0` was at 900 MHz of a 1000 MHz cap. The installed editor is `~/.local/bin/rust-edit` (29 Nov, 8.7 MB). These timings are not from that binary. They are a release `aarch64-unknown-linux-musl` build of the current wrap and syntect paths, run on the Pi against its copy of `src/main.rs` (7098 lines, 277524 bytes, same file as the workstation).

The same probe on the workstation (Ryzen 7 7800X3D, release, glibc) is the desktop column. The Pi is about 17× slower on both the wrap walk and the Rust highlighter, which is why this is invisible on the desktop and unusable on the Zero 2.

Width is 73 columns: an 80-column Idun screen minus the 6-column gutter and the vertical bar. "Four layouts" is one idle frame. The frame builds the full wrap layout four times (see below).

| Work, on `src/main.rs` unless noted | Pi Zero 2 W | Desktop |
| --- | ---: | ---: |
| One full wrap layout (7815 screen rows) | 71 ms | 3.9 ms |
| Four wrap layouts, the whole file | 250 ms | 15 ms |
| Four wrap layouts, 500 lines | 16 ms | 0.85 ms |
| Four wrap layouts, 200 lines | 5.8 ms | 0.29 ms |
| Rust syntax, first 120 lines | 78 ms | 3.8 ms |
| Rust syntax, first 500 lines | 170 ms | 9.2 ms |
| Rust syntax, first 2000 lines | 729 ms | 40 ms |
| Rust syntax, first 4000 lines | 1.45 s | 78 ms |
| Rust syntax, all 7098 lines | 2.56 s | 143 ms |
| Plain syntax, whole file | 67 ms | 2.7 ms |
| Longest-line scan (once per edit, then cached) | 37 ms | 2.0 ms |
| Rust symbol scan (once per edit, then cached) | 43 ms | 2.4 ms |

120 lines is the stand-in for a screen plus the highlight overscan. Idun shows about 20 editor rows. Overscan is `max(64, view × 3)`, so a window at the top of the file is on the order of 80–120 logical lines. It is not a trace of one real frame.

## The cartridge config

`~/.config/rust-edit/config.toml` on the Pi has `word_wrap = true`, `spellcheck = false`, `auto_reload_all = true`. Idun mode forces word wrap in memory even when that setting is false, so both ways of running the editor on this Pi take the wrap path. Spellcheck is not part of this report. A machine with spellcheck on (the workstation config is on) pays a second syntect walk on each edit, through `SpellCache::sync`, because an edit wipes the checkpoints it would resume from.

## Why sitting still burns a core

`run_app` draws, then waits. The wait is capped at 500 ms whenever any buffer has a path (`DISK_POLL` in `src/main.rs`). The caret blink is 533 ms. Both wakes redraw the whole UI:

- A blink that is due breaks out of the wait and the outer loop calls `terminal.draw`.
- A timeout always breaks out too, after `check_external_changes`, even when the stamp is unchanged and the caret phase did not flip.

`FileStamp::of` is a `metadata` call. The stat is cheap. The redraw is not. On Idun, `AnsiBackend::hide_cursor` and `show_cursor` are no-ops, so the blink redraw does not blink anything. The hardware cursor stays put. The frame is still rebuilt.

Each of those rebuilds, with word wrap on, walks the whole buffer four times:

1. `App::apply_editor_viewport` calls `total_screen_rows` for every open buffer.
2. `wrap::visible_logical_window` builds the layout again for the active buffer.
3. `ui/editor.rs` `render_wrapped` builds it again. The comment there already says this is O(buffer bytes) per frame.
4. The vertical scrollbar calls `total_screen_rows` again.

On this file that is 250 ms per idle frame. A 500-line file is 16 ms, which matches "fine up to a few hundred lines, bad on `main.rs`". On the desktop the same frame is 15 ms, lost inside the 500 ms sleep. The disk poll and the blink also stack: a timeout redraw can make the blink due by the time the draw finishes, so the next wait redraws immediately and the core does not sleep between them. That is one core, and only the UI thread. The other three cores stay idle, which is the "about 20% of the CPU, one core pegged" shape in btop. Nothing here is a spin loop. The editor is redrawing a large computation on a timer.

## Why a key is slow

Cursor movement and typing do that wrap work and then draw. Up and Down build one more layout in `active_wrap_layout` before the frame. Left, Right, and a typed character build one more in `Buffer::adjust_scroll`, which calls `compute_layout` on the whole rope whenever wrap is on. A cursor step on this file is about 320 ms of wrap (one extra layout plus the frame) with a warm highlight cache. That is a sluggish arrow key. It is not the multi-second delay.

The multi-second delay is syntect, and it happens because an edit throws away the checkpoints. `Buffer::bump_generation` runs from every text change. `HighlightCache::ensure_window` treats a new generation as a full invalidate, then walks from line 0 to the bottom of the visible window, storing checkpoints every 64 lines as it goes. Those checkpoints survive scrolling. They do not survive the next character. Typing near the top of `main.rs` re-parses on the order of 120 lines (78 ms) plus the 320 ms of wrap. Typing at line 4000 re-parses 1.45 s of Rust plus the wrap. Typing at the bottom re-parses 2.56 s. That is "a letter takes several seconds", and it gets worse the further down the file the caret is. Scrolling into a region that has never been parsed pays the gap once. The next edit makes the following paint pay from line 0 again.

Plain text highlighting of the whole file is 67 ms. A large notes file still pays the 250 ms idle wrap. It does not pay the 2.56 s Rust parse. The stall on a big `.rs` file is both costs. The stall on a big plain file is the wrap.

The symbol scan is 43 ms and runs once per edit, and only when a list is open. The longest-line scan is 37 ms once per edit. Neither is the idle cost. `auto_reload_all` being on does not reload a quiet file. A real external change would, and that reload would pay the full highlight. The idle bug is the redraw when the stat says nothing changed.

## Threads

Making the editor multithreaded does not fix this, and it should not be the first change.

The grammar is sequential. Syntect cannot split one buffer across the four cores. Joining a parallel wrap or a parallel highlight before the paint still makes the key wait, and it would busy every core instead of one. The Pi's extra cores are the same slow A53s. A 2.6 s parse spread across four of them is still a large fraction of a second, and only if the work actually splits.

A background highlighter is a different idea, and it is the one already deferred in `AGENTS.md`: paint the key immediately, highlight after. That helps only once the UI thread stops doing the full-file work itself. A worker that still re-parses 7000 lines on every character will peg a core in the background and fall behind the caret. Retain checkpoints first. Revisit a worker if a cold jump to the bottom of a huge file still hitches after that.

## Ways to fix it

These are independent. A spec should take the first three. The fourth is a follow-up, decided by a measurement after those three, not up front.

### 1. Redraw only when the screen changed

On a disk-poll timeout, stat and stay in the wait if the stamp is unchanged. On a caret blink, show or hide the hardware cursor without `terminal.draw`. On Idun, do not wake for the blink at all, because the backend ignores cursor hide and show.

This removes the idle load. A frame that costs 250 ms stops being scheduled twice a second. Arrow keys and typing are unchanged.

Keep the wakes that really do change the screen: the edge-drag autoscroll (30 ms), the spell-settle underline (750 ms, and only when spellcheck is on), and a disk stamp that actually changed. A deleted file still needs its one-shot status notice.

Risk is low. The wait loop already knows the difference between a timeout and an input batch. The bug is that every timeout is treated as a reason to draw.

### 2. Build the wrap layout once

Cache one `WrapLayout` per buffer, keyed by buffer id, generation, width, and tab size. `adjust_scroll`, `active_wrap_layout`, `apply_editor_viewport`, `render_wrapped`, and the scrollbar all use it. Today they each build a private one, so one key pays for five walks and one idle frame pays for four.

A cache hit makes idle and cursor movement the cost of the paint, which on this Pi is the 500-line case and under: about 16 ms of wrap work today, and none of it on a hit. An edit that still rebuilds the whole layout once is 71 ms on this file instead of 320 ms. That is worth doing, and it is not enough for typing, because syntect is larger.

The better form of the same fix rewraps the edited line and patches the screen-row totals. Width, tab size, and a reload still rebuild. `render_wrapped` already names this as the future work. Doing it as one shared layout also removes the chance of the scrollbar and the viewport disagreeing because they wrapped separately.

No new crate. No threads. Ropey already makes the line lookup cheap. The cost is the per-character walk and the per-line `Vec`, repeated.

### 3. Keep syntax checkpoints across an edit

Invalidate checkpoints at and after the edited line. Leave the earlier ones in place. The next paint resumes from the last checkpoint at or before the viewport, which is at most 64 lines back plus the screen and the overscan.

On this Pi that turns a keystroke at the bottom of `main.rs` from 2.56 s of parsing into something on the order of the 120-line measurement, 78 ms, plus a cache-hit wrap if (2) is in place. A cold scroll still parses the gap once. The next character does not parse it again.

This is the same rule the cache already uses for scrolling. The generation counter is what defeats it. Spellcheck, on a config where it is enabled, has to resume from those same checkpoints instead of replaying from line 0.

An edit above a checkpoint must drop that checkpoint. A multi-line string or comment that starts above the edit stays valid because its state was captured before the edit.

### 4. Highlight off the key path, later

If a profile after (2) and (3) still shows a hitch, it will be the first visit to a region, not the steady caret. That is the case `AGENTS.md` already reserves for a background thread. The UI paints with the spans it has (or plain text for the new lines) and applies the worker's spans when they match the current generation. The key path does not wait.

Do not add Rayon for this. A join before paint is a slower version of today's stall, on more cores.

Skipping syntax, or turning wrap off, on the Pi would hide the numbers and change the editor. The 500-line row is the evidence that the features are fine when the work stays on the screen.

## Bar for a later spec

On this Pi, with `src/main.rs` open:

- Idle, caret blinking or not: the process is blocked in the wait. A stat every 500 ms is fine. A 250 ms frame on that timer is not.
- An arrow key or one scroll step, once the nearby lines have been highlighted: the same league as the 500-line wrap, which measured 16 ms for four layouts. The cached layout should beat that.
- One typed character anywhere in the file: the UI thread re-parses the screen, not the prefix. The 120-line Rust highlight is 78 ms on this Pi. The key should paint in well under that once the layout is cached, not in the 1–3 s the prefix costs today.
- The first scroll to the bottom may parse once. The character typed after that scroll must not parse the file again.

Retake these numbers on the cartridge after the change. The desktop column staying near its current times is the check that the cache did not slow the fast machine.
