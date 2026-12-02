# Idun full-screen list frame

**Date:** 1 December 2026
**Status:** Design, not implemented
**Amends:** `docs/superpowers/specs/2026-11-28-idun-compat-design.md`

Function List, Variables List, and the project tree already cover the whole terminal in Idun mode. The header still paints `[>]` or `[<]`, and Left, Right, `[`, and `]` still move or resize the list. The only visible result of a move is the `|` jumping from one edge of the screen to the other. A resize changes a width this mode never draws, and it swallows `[` and `]` so the list stays open.

This design turns those controls off and draws the `|` on both edges, so the three lists look the same.

## Keys

While a list is focused and `app.idun` is set, Left, Right, `[`, and `]` are consumed. `move_panel` and `resize_focused_panel` do not run. The open side, `panel_widths`, `panel_focus`, and the buffer stay as they were. The list stays open.

Up, Down, `j`, `k`, Enter, Esc, `x`, and project `r` stay as they are. Any other plain character still closes the list and returns to the editor so the character is inserted.

On a normal terminal those four keys still move or resize the focused list.

## Header

The Idun header is the title, padded, then `[x]`. It does not contain `[<]` or `[>]`. `[x]` is the last three columns of the header. The move-button range is empty, so a hit on the title is the header and a hit on `[x]` is close.

A normal terminal header is unchanged: `[>][x]` on the left, `[<][x]` on the right.

## Frame

`panel_geom` is still the only geometry for paint and hit-testing. It takes the Idun flag. `side_panel::render` and `project_panel::render_project` both use that geometry, and both paint every rule it reports. The rule character in this mode is `|`, in the line-number foreground on the editor background. A normal terminal still paints one `│` on the inner edge, and that column is still a resize hit.

When the flag is set and the outer width is at least 4, Left and Right produce the same rects. The left rule is `outer.x`, the right rule is the last column, and the scrollbar is the column just inside the right rule. Content starts one column in and is three columns narrower than the outer width (left rule, scrollbar, right rule). For an outer rect at `(0, 0)` of `80×24`:

| Field | Rect or column |
| --- | --- |
| Left rule | column 0, all 24 rows |
| Content | `(1, 0, 77, 24)` |
| Header | `(1, 0, 77, 1)` |
| List | `(1, 1, 77, 23)` |
| Scrollbar | `(78, 1, 1, 23)` |
| Right rule | column 79, all 24 rows |

The header label is 77 columns and ends with `[x]`. Column 78 on the header row is the scrollbar column, and the scrollbar starts on the first list row, so that header cell stays blank. A short list still draws both rules. A hit on column 0 or column 79 is a miss. A hit on the `[x]` cell range is close.

Below 4 columns the same formula is used with saturating subtraction, so the content width is 0. The move-button range stays empty, and the call does not panic. The cartridge is 80 columns; the 80-column table is the contract.

The hardware cursor stays one column into the list text. That cell is the space after the row's `>` mark.

## Tests

- Desktop geometry tests keep today's numbers, `[>][x]` / `[<][x]`, and a resize hit on the inner edge.
- Idun geometry at `80×24` matches the table for both sides. The header ends with `[x]` and has no `[<]` or `[>]`. Columns 0 and 79 are misses. The `[x]` range is close. No column is a move hit.
- With Functions open in an Idun app, Left and Right leave the side, the focus, and the widths alone.
- `[` and `]` leave the widths and the buffer alone, return consumed, and leave the list open.
- A typed `a` still closes the list so the editor can insert it.
- An Idun geometry call with width 3 does not panic, and its move-button range is empty.

## Docs

The Idun bullet in `AGENTS.md` records that a full-screen list draws `|` on both edges, the header is the title and `[x]`, and Left, Right, `[`, and `]` do nothing. The todo line is checked when the fix lands.

## Out of scope

Filling the blank header cell above the scrollbar. Changing which side a list opens on. Desktop move, resize, and the single inner edge. Idun help text, which does not mention these keys.
