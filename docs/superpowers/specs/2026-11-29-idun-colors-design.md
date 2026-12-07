# Idun color choices

**Date:** 29 November 2026
**Status:** Design, not implemented
**Amends:** `docs/superpowers/specs/2026-11-28-idun-compat-design.md`

Idun mode keeps one fixed ANSI palette today. This design adds a Colors screen so the user can change every foreground that screen uses. The desktop theme editor stays out of this mode. A normal terminal does not gain this screen, and its `theme` setting is left alone.

Backgrounds stay black. Black is not a choice. Chosen colors are foreground only, with no bold. SGR 1 flips the low bit of the color on this terminal, so a bold cell would not match the name the user picked. Focus stays a `>` mark.

## Screen

Settings in Idun mode is Configure..., Colors..., Help (Ctrl+G). Colors... is absent on a normal terminal, where Themes... stays. There is no chord. The Idun help page gains one row: key `Colors`, description `Settings. Recolor text and the UI`.

Colors... opens a full-screen popup, the same shape as Configure and Help in this mode. The rect is the whole terminal. The border is `+ - |`. The title is `Colors`. One popup owns the keyboard. Quit confirm can stack on top. Confirming quit does not write the color keys. Declining quit leaves Colors open on the same draft.

The role rows are a list, in the order below. A later role is another entry, another config key, and another paint site. The two sample lines and the footer stay put. When the rows no longer fit above them, the list scrolls to keep the highlight on screen and uses the same overflow bar as the other full-screen lists. Fourteen rows fit on 24 lines, so the bar stays hidden in this pass.

```
+-- Colors ----------------------------------------------------------------+
|> Text            green                                                   |
|  Comment         blue                                                    |
|  ...                                                                     |
|  Chrome          green                                                   |
|                                                                          |
|  text  // comment  var  fn()  key  Type  "s"  42                         |
|  menu  status  1234  spell  select  chrome                               |
|                                                                          |
|> [ Save ]   [ Reset ]   [ Cancel ]                                       |
+--------------------------------------------------------------------------+
```

The diagram is the opening state: the list is focused, so the `>` is on Text. The footer mark appears when the footer is focused.

The label on the left uses the chrome color. The focused row uses the selection color, and so does the focused footer button. The color name on the right is painted in that role's color, with no bold and no background. The first sample line is hand-painted syntax: `text`, `// comment`, `var`, `fn()`, `key`, `Type`, `"s"`, and `42`, two spaces apart, each in its role color. The second line is `menu`, `status`, `1234`, `spell`, `select`, and `chrome`, two spaces apart, in the menu, status, line-number, spelling, selection, and chrome colors.

The popup opens with the list focused on Text. Up and Down move the row. Left and Right step that row through the fifteen colors, wrapping at both ends. Enter on a row does not save and does not close. Tab and Shift+Tab move between the list and the footer. On the footer, the arrow keys move among Save, Reset, and Cancel and wrap. Enter runs the focused button. The hardware cursor sits on the `>` of the focused row or button. Esc is Cancel from either place.

Save copies the draft into config, writes `config.toml`, and closes. Cancel and Esc throw the draft away and close. While the popup is open, painting uses the draft, under the full-screen popup. Save leaves that palette on screen. Cancel puts the opening palette back.

Reset copies the built-in defaults onto the draft and refreshes the names and both sample lines. It does not write the file and it does not close. Esc after Reset still restores the palette from when the popup opened.

## Colors

The names are the colors the cartridge shows, from `escAttribColors` / `escAttribColor1` in `cbm/cmd/tty.asm` through `seRgbi2vicTab` in `cbm/sys/acesoft80.asm`. The code is the SGR `classic_fg` already sends. Black (30) is omitted because the background stays black.

| Name | SGR | Ratatui color |
| --- | --- | --- |
| white | 97 | `White` |
| light grey | 37 | `Gray` |
| grey | 36 | `Cyan` |
| dark grey | 90 | `DarkGray` |
| light green | 92 | `LightGreen` |
| green | 32 | `Green` |
| light blue | 94 | `LightBlue` |
| blue | 34 | `Blue` |
| cyan | 96 | `LightCyan` |
| yellow | 93 | `LightYellow` |
| brown | 33 | `Yellow` |
| orange | 35 | `Magenta` |
| light red | 91 | `LightRed` |
| red | 31 | `Red` |
| purple | 95 | `LightMagenta` |

Left and Right walk this list from the row's current color. The stored name is the lowercase name in the table, spaces included. Loading compares case-insensitively after trimming. `Light Grey` is `light grey`. `light_grey` is not a name.

## What each row paints

Defaults are the current Idun theme. Variable is the exception: it has no color of its own today, and it starts as yellow.

| Row | Default | Paints |
| --- | --- | --- |
| Text | green | Spans that are not a comment, string, number, keyword, type, function, or variable. Plain text. The editor area's base foreground. |
| Comment | blue | A scope whose name starts with `comment`, including a keyword written inside it. |
| Variable | yellow | A scope whose name starts with `variable`, except `variable.function`. |
| Function | light green | `entity.name.function`, `support.function`, and `variable.function`. |
| Keyword | light green | Keyword and storage scopes that are not a type or a function. |
| Type | light green | Type, class, struct, and enum name scopes. |
| String | grey | A scope whose name starts with `string`. |
| Number | grey | A numeric scope. |
| Spelling | light red | A misspelling's foreground. It replaces the syntax color. |
| Line number | green | The gutter. The vertical and horizontal scrollbar track, ends, and thumb. |
| Status | white | The status bar. |
| Menu | white | Menu labels, and dropdown rows and borders. |
| Selection | white | Selected buffer text, the text-field caret cell, a find match, the active find toggle, the focused popup row, the focused button, and the active file tab. |
| Chrome | green | Popup borders, titles, unfocused labels, unfocused buttons, the find bar, and file tabs that are not active. |

Comment and string checks stay ahead of the other syntax roles. `variable.function` is a function, not a variable.

The menu color covers the dropdown as well as the bar. Unfocused dropdown rows are green today. They become the menu color, and the `>` marks the focused row. That is the one place a single row does not reproduce today's split. The cartridge draws foreground only, so a black background cannot mark the current file tab. The active tab uses the selection color and the other tabs use chrome.

The scrollbar thumb is white today. It follows the line-number color, track included, so one row owns the gutter and both bars.

Selection stays its own row. It is white today, and chrome is green. One row cannot reset to both.

## Storage

One table on `Config`. A missing table, or a missing key inside it, uses the default for each role. The desktop `theme` key is not written by this screen.

```toml
[idun_colors]
text = "green"
comment = "blue"
variable = "yellow"
function = "light green"
keyword = "light green"
type = "light green"
string = "grey"
number = "grey"
spelling = "light red"
line_number = "green"
status = "white"
menu = "white"
selection = "white"
chrome = "green"
```

An unrecognized name is replaced in memory with that role's default. The file is rewritten only when something calls `Config::save`. Colors Save is one of those calls. `Config::save` already swallows a failed write. After a failed Save the session shows the new colors and the file still has the old keys.

The session palette is what painting uses. Opening Colors stores a snapshot of it. Left, Right, and Reset change the session palette. Cancel copies the snapshot back. The config table stays at the last saved names until Save, which writes the table and replaces the snapshot with the palette just saved.

Startup in Idun mode builds the session palette from `[idun_colors]`. A normal terminal ignores the table. `Theme::idun()` remains the default palette Reset copies. It is not a second theme the user picks.

## Code

The fifteen-color table and the session palette live in `src/idun.rs`, next to `classic_fg`. The popup is `src/ui/popups/idun_colors.rs`. It draws. The row selection and the opening snapshot live on `App`. The draft is the session palette. Settings adds `Colors...` only when `idun` is on, and choosing it sets the new popup focus.

`idun_line` today builds `Theme::idun()` itself. It takes the session palette instead. Menu, status, gutter, scrollbar, selection, spelling, find, and popup chrome read that same palette. `App` copies it onto the highlighter before a cache fill. The highlight-cache key gains the syntax colors, beside language, generation, and buffer id. A mismatch drops the old spans and checkpoints and refills. UI colors are read at paint time, so a menu change does not depend on that cache.

## Tests

- Each of the fifteen names resolves to the SGR in the table. Black is not in the cycle. A swatch style has no bold.
- A missing `[idun_colors]` table, and one bad name, use the defaults. Saving does not change `theme`. The save test asserts the serialized TOML and does not write the user's `config.toml`.
- A `variable` scope uses the variable color. `variable.function` uses the function color. A comment keeps the comment color when it contains either word. A string keeps the string color. A keyword and a type use their own colors.
- The gutter and the scrollbar track and thumb use the line-number color. The status bar uses the status color. Menu labels and dropdown rows use the menu color and are not bold. A misspelling uses the spelling color.
- Left changes only the focused row and wraps. Reset restores every default and does not write. Esc after Reset restores the opening palette and leaves the file alone. Save sets the in-memory table.
- Idun settings lists `Colors...`. A normal terminal's settings do not.

## Docs

Implementing this updates the Idun bullet in `AGENTS.md` with the Colors screen, the `[idun_colors]` table, and the row meanings. The todo line in `docs/Todo-List.md` is checked off in that same change.

## Out of scope

- The desktop theme editor, RGB roles, and named desktop themes.
- Background colors, black as a foreground, bold, and underline.
- A mouse path. This screen exists only in Idun mode.
- More than one Idun palette, or a different palette per language.
