# Idun C64 compatibility mode

**Date:** 28 November 2026
**Status:** Design, not implemented
**Target:** The C64 Ultimate driving the Idun cartridge's software 80-column terminal

The editor process runs on the cartridge's Raspberry Pi. The Commodore is the screen and the keyboard. This design covers that screen. The C128's hardware 80-column display (the VDC) is a later pass.

## What was measured

Checked on the cartridge at 192.168.100.39 on 28 November 2026, and against `cbm/cmd/tty.asm` and `cbm/sys/acecon.asm` in the Idun cartridge tree.

The Pi is a Raspberry Pi Zero 2 W with 415 MB of RAM, running Alpine Linux 3.24.4, aarch64, musl libc. `gcompat` is installed. The binary for this mode is `aarch64-unknown-linux-musl`, cross-compiled on the workstation. A build on the Zero 2 is the wrong place to compile this program. The Pi already has rustc 1.100.1 for that same musl target, which is useful for a later on-device check and is not the build machine.

The Commodore session that was open (`pts/2`, `bash --rcfile ~/.newshell`) had:

| Item | Value |
| --- | --- |
| `TERM` | `vt100`, set by `idunio` |
| Locale | `LANG=C`, `LC_ALL=C` |
| Size | 80 columns by 24 rows |
| Flow control at the prompt | `ixon` and `isig` on |

`idunrc.toml` lists 27 lines under `[vdc]`. That number is the C128 display. This C64 session is 24 rows. The size comes from the pty at runtime. The mode does not hard-code 24, and it does not look at the hostname. An SSH login from a PC does not receive `TERM=vt100`.

A cyan window bar sits above the 24 rows. It shows the program name, a memory figure, and the clock. The editor cannot draw there. The 24 rows are the whole application area. One menu row and one status row leave 22 rows for the text, 20 while Find is open.

`ls` on that screen paints file names green and directory names blue on black. ANSI foreground color works. The cartridge font is `CHRSET-STANDARD`. `~` draws as a solid block. `^` is the unshifted `↑` key next to RESTORE, and it draws correctly. `{ } [ ] | \ _` and the backtick survived a typed echo. The cursor is a solid green block.

From the terminal source:

- Cursor keys arrive as lowercase `ESC [ a`, `ESC [ b`, `ESC [ c`, and `ESC [ d`. In application-cursor mode they arrive as lowercase `ESC O` sequences. Crossterm 0.29 accepts only the uppercase forms and, on the lowercase byte, clears its input buffer. The arrows never become key events.
- Shift plus a cursor key is the other direction. Shift+Down is Up. There is no selection modifier on the arrows.
- There is no Alt key and no Ctrl+Shift. F1 through F8 are swallowed by the terminal. Commodore+letter is handled inside the terminal and never reaches Linux. Commodore+Q quits the terminal. Commodore+Z pauses its output.
- The `←` key is Esc. Ctrl+I is Tab. The DEL key sends `0x08`. The HOME key sends `0x7F`. STOP sends `0x03` (Ctrl+C). Ctrl+/ does not exist on the matrix. Shift+CLR blanks the C64 screen and sends nothing.
- Mouse-tracking, bracketed paste, and the alternate screen are ignored. Bytes above 127 are drawn as PETSCII graphics. Switching on the VT100 special-graphics charset is a no-op in `tty.asm`.
- Named foreground colors are written as SGR 30–37 and 90–97. Crossterm's `38;5` form is not sent. Truecolor and 256-color sequences are ignored. Every built-in theme, including monochrome, is stored as RGB, so those themes paint with the default color on this terminal. Reverse and underline use different bits in `tty.asm` than in the software 80-column renderer, so this mode does not depend on either attribute.

Crossterm's raw mode clears `IXON` and `ISIG`. Ctrl+S and Ctrl+Q reach the editor after it starts. At the shell prompt they are still eaten.

## How the mode turns on

A flat config key, matching the current `config.toml` shape:

```toml
idun = "auto"   # "auto" | "on" | "off"
```

`auto` is the default. The mode is on when `idun` is `on`, or when `idun` is `auto` and `TERM` is exactly `vt100`. `--idun` forces it on for a run. `--no-idun` forces it off. The hostname is not a signal.

Turning the mode on does not write the config. The saved theme and the saved word-wrap setting stay as they are. For this session, word wrap is on, and painting uses the ANSI palette below instead of the saved theme.

## Screen

ASCII only. A character the font draws as a block is kept out of the chrome. `~` is one of those, so a path in a dialog shows the directory name and never a leading tilde.

Borders are `+`, `-`, and `|`. A clipped tab name ends with `>`. A modified buffer marks the tab with `*`. The Find hint, menu labels, and dialog buttons are ASCII and fit in 80 columns. Ratatui's unicode border set is not used while the mode is on.

Colors are ANSI foreground indexes. The body text matches the screen that is already there.

| Role | Color |
| --- | --- |
| Text | green (32) |
| Keyword, function | bright green (92) |
| String, number | cyan (36) |
| Comment | blue (34) |
| Selection, caret cell in a text field | bright white (97) |
| Menu row, status row, active tab | bright white (97) |
| Misspelling | bright red (91) |

Selection is bright white on the green body, which stays visible if background color is ignored. The editor caret is the terminal cursor. A text field paints the cell under its caret bright white. A misspelling is bright red text. The underline attribute is not sent, because this terminal does not apply it to the software 80-column screen.

Syntax highlighting still uses the existing syntect pass. The mode remaps each span's role onto the table above. It does not send RGB, italic, underline, or reverse.

The status row is the file name, `*` when modified, the line and column, and the hint `Ctrl+Q quit  Ctrl+G help`.

## Keyboard

The mode reads stdin itself and emits the same `Event::Key` values the rest of the editor already handles. The main loop does not also call crossterm's `event::read`, because that reader would take the same bytes and drop the lowercase arrow sequences. Crossterm still owns raw mode and the screen. Printable bytes become that character. The reader also accepts these sequences, in either case:

| Bytes | Key |
| --- | --- |
| `ESC [ a` or `ESC O a` | Up |
| `ESC [ b` or `ESC O b` | Down |
| `ESC [ c` or `ESC O c` | Right |
| `ESC [ d` or `ESC O d` | Left |
| `0x08` | Backspace |
| `0x7F` | Delete |
| `0x09` | Tab |
| `0x1B` | Esc |
| `0x01`–`0x1A` | Ctrl+A through Ctrl+Z |

Anything else in a partial escape is dropped. Mouse and paste sequences are not produced by this terminal, and the reader does not wait for them.

On the C64 keyboard that mapping is:

| Key | Result |
| --- | --- |
| Cursor keys | Arrows |
| `←` | Esc |
| Ctrl+I | Tab |
| DEL | Backspace |
| HOME | Delete forward |
| STOP | Ctrl+C |
| `↑` next to RESTORE | `^` |
| Shift+`↑` | `~`, which displays as a block |

Chords that already exist and that this keyboard can send stay on their current actions: Ctrl+Q quit, Ctrl+S save, Ctrl+O open, Ctrl+N new tab, Ctrl+W close tab, Ctrl+F find, Ctrl+Z undo, Ctrl+Y redo, Ctrl+X cut, Ctrl+C copy, Ctrl+V paste, Ctrl+A select all (or replace-all while Find is open).

These chords exist only in this mode, because the usual key does not arrive:

| Chord | Action |
| --- | --- |
| Ctrl+P | Open the File menu. Left and Right move across File, Edit, Tools, and Settings. Up and Down move in the menu. Enter runs the item. Esc closes it. |
| Ctrl+G | Help |
| Ctrl+K | Toggle comment |
| Ctrl+B | Toggle the selection latch |
| Ctrl+J | Dedent the line or the selection |
| Ctrl+U | Start of line |
| Ctrl+E | End of line |
| Ctrl+T | Page up |
| Ctrl+D | Page down |
| Ctrl+L | Repaint the whole screen |
| Ctrl+R | Next file tab, wrapping |

Ctrl+I still inserts `tab_size` spaces at the caret, and it still moves between Find fields. Dedent has no Shift+Tab on this keyboard, so Ctrl+J is the chord and the Edit menu still has the item.

The selection latch replaces Shift+arrow. Ctrl+B turns it on. Arrows then extend the selection. Ctrl+B again turns it off and leaves the selection in place, so copy and cut still see it. Esc clears the latch and the selection. Typing a character replaces the selection and turns the latch off.

Ctrl+H is the DEL key, so it is Backspace and does not toggle hidden files. In the file browser and the project picker, Tab reaches the Hidden button and Enter activates it.

Save As, word wrap, format, spelling, the dictionary, and the lists have no extra chord. They stay on the menus. F7 does not arrive, so Spelling is a Tools menu item. Word wrap is already on for the session. Alt chords, function keys, Ctrl+arrow, and page keys are not advertised in this mode's help. Word-at-a-time movement is not available, because those chords do not arrive.

Help in this mode is one full-screen page. It includes the selection latch (Ctrl+B, then arrows; Esc clears it), Ctrl+R for the next tab, and Left/Right/Tab then Enter for dialog buttons. Esc closes it.

Cursor-hide is ignored. A menu or popup parks the hardware cursor on the `>` of the focused row or button instead of leaving it in the editor.

## Layout

The menu row stays one row tall. Its labels fit an 80-column header today (`MENU_BLOCK_COLS` 34 plus three tabs). In this mode the labels that name an Alt chord or a function key name the chord from the table above instead. Dropdown text stays inside 34 columns and uses ASCII.

Find is two rows under the text. The first row is the query, the replacement, and `| N matches`. The second row is `[c]case [x]regex [w]word` and the hint `Tab: field  n/N: move  r: replace  Esc: close`. An active option is the uppercase letter in the selection color. Both rows fit in 80 ASCII columns. Below 72 columns the hint is left off so the options stay.

These screens occupy the whole terminal, including the menu and status rows, and close with Esc:

- Unsaved-changes confirm
- Open, Save As, and the directory browser
- The external-reload prompt
- Configure, with the theme row omitted
- Colors, the Idun palette in `docs/superpowers/specs/2026-11-29-idun-colors-design.md`
- Help
- A format or save error
- Function List, Variables List, and the project tree
- Spelling suggestions, and the dictionary list with its add and edit box

Word count is a status-line message, not a popup.

Function List, Variables List, and the project tree are full-screen lists. They are closed whenever the user is typing. Enter on a symbol jumps to that name and closes the list. The first time the project list opens, it shows the existing recent-folder picker. After a folder is chosen, Enter on a file opens it and closes the list, and Enter on a folder expands it. Esc closes the list and keeps the remembered folder, so the next open goes straight to the tree. A language with no symbols shows `No symbols for this file` and does not open a list. The lists do not sit beside the editor, and they have no width to drag.

Configure keeps tab size, line numbers, word wrap, auto-reload, and the spellcheck toggle. The theme row is omitted. Idun foreground colors are the Colors screen in `docs/superpowers/specs/2026-11-29-idun-colors-design.md`. Spelling, the dictionary, and Format Document stay on the Tools menu. In the spelling list, Enter replaces the word, `a` adds it, and `i` ignores it until quit. In the dictionary, `a` and `e` open the word box, and DEL removes the selected word.

Copy and paste use the editor's own buffer. The clipboard backend already tolerates a missing display, and this mode does not call it.

## Redraw and leaving

Startup clears the screen once. The alternate-screen sequence is not sent, because this terminal ignores it and the bytes would be wasted. Shutdown clears the screen and leaves the cursor on an empty line so the shell prompt is not painted over the editor.

The frame after that is a diff, the same as a normal terminal. Ctrl+L throws away the previous frame so the next paint redraws every cell. That is how the screen comes back after Shift+CLR, which blanks the display without telling the program. The mode does not poll for that key.

## Build and run

From the workstation, after the musl target is installed:

```bash
cargo build --release --target aarch64-unknown-linux-musl
scp target/aarch64-unknown-linux-musl/release/rust-edit idun@192.168.100.39:~/.local/bin/rust-edit
```

`~/.newshell` already puts `~/.local/bin` on `PATH`. On the Commodore session the command is `rust-edit`, with no flag, because `TERM` is `vt100`. From this PC, `rust-edit --idun` is the way to exercise the mode.

No new crate. The package script's glibc tarball is unchanged. This binary is a separate artifact for the cartridge.

## Tests

Unit tests, no device required:

- `TERM=vt100` with `idun = "auto"` enables the mode. `TERM=xterm-256color` does not. `idun = "off"` does not, even when `TERM` is `vt100`. `--idun` and `--no-idun` override the config.
- The byte reader maps the lowercase cursor sequences, `0x08`, and `0x7F` onto Up/Down/Left/Right, Backspace, and Delete.
- Chrome text replaces a tab ellipsis with `>`, a modified marker with `*`, and a border with `+ - |`. A `~` is not introduced by the file dialog.

On the C64, after a musl binary is copied over:

- The menu, a few typed lines, Save, Find, comment, and quit work from the Commodore keyboard.
- Arrows move the caret. Ctrl+B then arrows extends a selection that is bright white.
- A Rust file shows green text, bright green keywords, cyan strings, and blue comments.
- Help is readable without scrolling sideways.
- Function List opens over the editor, Enter jumps, and the list is gone.
- Ctrl+L restores the screen after Shift+CLR.
- With spellcheck on, a bad word in a comment is bright red. Tools → Spelling lists suggestions, and Enter replaces the word.
- Quitting leaves a clear prompt.

## Out of scope

- The C128 VDC, including its 27-line setting.
- Changing the cartridge firmware, the charset, or `idunio`.
- Mouse, OS clipboard, bracketed paste, and the desktop theme editor. The Idun Colors screen is a separate spec.
- A persistent side panel, a width drag, or restoring open panels after quit.
- Building the binary on the Pi.
- Teaching the font to draw `~`. Source bytes are kept. The cell displays as a block until the cartridge charset changes.
