# Syntax highlighting toggle

**Date:** 1 December 2026
**Status:** Design
**Todo:** `docs/Todo-List.md` (unchecked until this is implemented)

Syntax highlighting is always on. Turning it off paints the buffer in the plain text color and skips the color parse, so a large file does not pay for syntect when the colors are not drawn. The choice is one saved setting, default on. Spellcheck parses on its own only when highlighting is off and spellcheck is on. No new crate. No new chord. No per-file switch.

## Setting

`Config.syntax_highlighting` is a `bool`, default `true`. `#[serde(default)]` on `Config` already fills a missing key from `Default`, so an older `config.toml` stays highlighted.

`set_syntax_highlighting` writes the file the same way `set_spellcheck` does: the save is behind `cfg(not(test))`. Round-trip tests use `from_toml_str` and do not touch disk.

## Where it is toggled

Settings → Configure gains a last row, index 5, label `Syntax highlighting`, value `[x]` or `[ ]`. `ROW_COUNT` becomes 6. `ROW_SYNTAX` is 5 and stays after `ROW_SPELLCHECK`. Enter and a click call `configure_adjust` for that row, which flips the setting. The label column grows from 16 to 19 so `Syntax highlighting` fits and the other values stay aligned. `POPUP_W` stays 46. `POPUP_H` becomes 12. `footer_row_y` and `row_ys` follow the extra row. Idun Configure is still the whole terminal.

Tools gains `Toggle Syntax Highlighting` with no chord, placed after `Toggle Word Wrap` and before `Toggle Comment`. The label is the same in Idun. The menu dispatcher matches that full string. Choosing it again turns highlighting back on. The dropdown already sizes to its longest label, and this label fits. `MENU_BLOCK_COLS` stays 34.

Alt+H stays horizontal scroll. Help does not name a chord.

Both paths call one `App` method, `toggle_syntax_highlighting`, which flips the setting and applies the cache rules below. A click and Enter are the mouse and keyboard paths. No other chord is added.

## What the screen does

While the setting is on, paint is unchanged: the editor reads `HighlightCache::line_spans` and `paint_line_spans` still applies horizontal scroll, wrap clip, selection, and spell underlines.

While it is off:

- Each visible logical line is one span of that line's text, without the trailing newline, in the text color. On a normal terminal that is `theme.editor_fg`. In Idun it is `IdunRole::Text`. The gutter, wrap continuation indent, and base fill stay as they are.
- That span goes through `paint_line_spans`, so a selection still splits it, a wrapped sub-row still clips, horizontal scroll still drops columns, and a spell underline still marks bytes inside it. A blank line still passes an empty span, so a selection on an empty line keeps today's space.
- The paint path does not read `line_spans` and does not assert that the color cache covers the row.
- Line numbers, the caret, menus, the status bar, the find bar, and side panels are unchanged. The current find match is a selection, so it stays in the selection color.
- Symbol lists, comment toggle, and Format Document do not read this setting.

Themes Edit keeps painting its sample chrome from the draft theme, including keyword and spell-underline samples. Idun Colors still edits the fourteen foregrounds. Neither screen reads `syntax_highlighting`. Those syntax colors show in the buffer again when highlighting is turned on. A text-color change is read at paint time, so plain text updates without a parse.

## Color cache

`refresh_highlight_cache` is the only color fill.

While the setting is on it behaves as it does today, including clearing `local_edit_from` and `force_rehighlight` after the fill.

While the setting is off it does not call `ensure_window_edited` and does not clear those two flags. The toggle off invalidates the color cache immediately, and the off fill leaves it invalidated, so `line_spans` is `None` for every line. A frame cannot paint stale keyword colors. `lines_parsed` does not increase.

Turning highlighting back on leaves the color cache empty. The next draw fills the visible window from the color cache's own checkpoints, which start empty, so that fill resumes from line 0 for the window and its overscan only.

## Spellcheck

Three states:

| Highlighting | Spellcheck | Parse |
| --- | --- | --- |
| On | On or off | Spellcheck keeps today's path and resumes from the color cache. The spell-only checkpoints are not used. |
| Off | Off | No parse. The spell cache is cleared. Underlines are gone. |
| Off | On | Spellcheck parses on its own. It does not build color spans and does not read the color cache. |

The own parse lives on the spell cache. It stores parse state and the scope stack, not highlight state. It starts from the highlighter's initial parse snapshot for the buffer language and advances with the same line feed `regions_on_line` already uses. A syntect error on a line yields no regions for that line and does not open a popup.

Checkpoints are every 64 lines, the same constant the color cache uses. Overscan is the color cache's overscan: three view heights, and at least 64. One definition of each number, shared, so the two paths cannot drift. The stored window is keyed by language, generation, buffer id, and the covered line range. A scroll that stays inside that window, with the same generation, does not parse again. A generation change is not a blind drop: the edit-flag rules below decide whether checkpoints survive.

Edit flags, read only on this off-and-spell-on path:

- `force_rehighlight`, or a generation change with no `local_edit_from`, drops the spell checkpoints.
- A generation change with `local_edit_from` keeps checkpoints at or before that line and drops the rest.
- After the spell pass, both flags are cleared.

While highlighting is off and spellcheck is off, `refresh_spell_cache` still clears both flags so they cannot sit until highlighting is turned back on.

Turning highlighting on drops the spell-only checkpoints. The next spell pass uses the color cache again. Turning spellcheck off clears them as well.

Loading the dictionary is unchanged: the first spell pass still loads Hunspell, and a load failure still sets the status notice and clears the spell cache.

## Help and docs

Desktop help, View & Tools, gains a row whose left cell is `Toggle Syntax Highlighting` and whose right cell says it is the Tools item and paints plain text. Configure & Themes gains a row `Syntax highlighting` / `Configure or Tools: color code, or plain text`.

Idun help does not gain a row. `idun_help_is_one_commodore_page` stays green: the body still fits one 80×24 page, and the existing `Save As, lists, spelling` line remains the menu pointer.

README: the Configure sentence names syntax highlighting, and the settings table gains `Syntax highlighting`, default On, key `syntax_highlighting`.

`AGENTS.md` records the setting, the two controls, the plain-text paint, the spell-only parse, and that there is no chord. Section 7 gains one manual item: Configure and Tools both flip it, a Rust or Markdown file goes plain and back, selection and a spell underline still show while it is off, and quit and relaunch keep the choice.

`docs/Todo-List.md` points at this spec and stays unchecked until the feature is implemented. The implementation checks it off.

## Tests

- A config string with no `syntax_highlighting` key loads `true`. `true` and `false` round-trip through `from_toml_str`. The setter's save stays behind `cfg(not(test))`, matching `set_spellcheck`.
- With the setting off, a draw of a Rust buffer leaves `line_spans` empty and does not increase `lines_parsed`. Turning it on fills the visible window. Turning it off makes `line_spans` empty again.
- A Rust line containing `fn` paints as one span in the text color. A selection still splits that span. A spell range still underlines bytes inside a plain span. An empty selected line still emits the selection space.
- Highlighting off and spellcheck off stores no misspellings. Highlighting off and spellcheck on underlines a typo in a Rust comment and does not underline an identifier on the same line. A scroll that stays inside the spell window does not parse from line 0. An edit drops spell checkpoints after that line. Undo sets `force_rehighlight` and the next spell pass does not reuse a checkpoint from the undone text.
- Configure row 5 and the Tools label both flip `syntax_highlighting`. The Idun tools list contains `Toggle Syntax Highlighting`. Desktop help contains that label and does not contain a chord for it.
- Idun paint of a plain line uses `IdunRole::Text`.

## Out of scope

A chord. A session-only or per-buffer switch. Skipping symbol scans, comment toggle, or format. Changing the theme preview or the Idun color screen. A background parse thread. Spellchecking the whole buffer with no scope rules.
