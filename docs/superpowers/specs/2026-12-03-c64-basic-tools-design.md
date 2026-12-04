# C64 BASIC tools

**Date:** 3 December 2026
**Status:** Draft for review

Two Tools items appear while the active file is Commodore BASIC (`.bas`). **Renumber Lines** rewrites the source. **Compile to PRG** writes a program the C64 can `LOAD` and `RUN`. The same compiler runs from the command line and exits before the editor opens. No new crate.

The compiler follows VS64 2.6.2 (`rosc.vs64`) for tokens, labels, strings, and braces. Line numbers in the PRG are a step the user chooses, filled in as 10. `REM` comments stay unless the user asks to strip them. Spaces stay either way. On 3 December 2026 `dice-roll/src/main.bas` compiled with VS64's non-crunch path and produced 14603 bytes, numbered 1, 2, 3. The PRG already in `dice-roll/build/` is 7812 bytes, and a fresh VS64 release build of the same source is 7915 bytes. This tool's default step of 10 writes a third numbering. A program from any of the three still loads and runs.

## What the user sees

A `.bas` tab adds two rows at the bottom of Tools, on the desktop and on Idun:

- `Renumber Lines...`
- `Compile to PRG...`

A Rust, KickAss, or plain-text tab does not show them. There is no chord. Alt+T and a click still open Tools. On an 80×24 screen the menu is 14 rows plus its border, which fits under the header and above the status line.

**Renumber Lines** opens a dialog. The step field is filled with `10`. Enter or **Renumber** rewrites the open buffer as one undo step and the status line says `Renumbered`. Esc, **Cancel**, or a click outside closes the dialog and leaves the text. A bad step or a bad program leaves the dialog open and shows the reason on its notice line.

**Compile to PRG** opens a dialog. The path starts as the `.prg` next to the current file (`src/main.bas` becomes `src/main.prg`; an untitled buffer starts as `untitled.prg`). The step field is filled with `10`. **Strip REM** shows `[ Yes ]` and `[ No ]`, with **No** selected. Enter or **Compile** writes that file from the buffer as it is now, including unsaved edits, then closes the dialog. The source text is left as it was. The status line says `Wrote main.prg`. An existing file is replaced. A bad step, a bad program, or a failed write leaves the dialog open and shows the reason.

```
rust-edit --bas2prg src/main.bas
rust-edit --bas2prg -o /tmp/dice.prg --step 10 --strip-rem src/main.bas
```

Either command writes a PRG and exits. The terminal is not put into raw mode. Omitting `--step` uses 10. Omitting `--strip-rem` keeps comments. Success prints `wrote /tmp/dice.prg` to stdout. Failure prints one line to stderr and exits 1.

## Approaches

1. **Shell out to VS64's `bc.py`.** Byte-identical to that compiler, and tied to a Python install plus the VS64 extension directory. The Idun cartridge image does not have that layout.
2. **Port the non-crunch BASIC V2 path into `src/basic.rs`.** One library for the dialog and the command. Tests lock the bytes against VS64 2.6.2. No new crate. This is the one to build.
3. **Call VICE `petcat`.** `petcat` does not number VS64 labels, and it is not part of the cartridge image.

Crunch stays out: spaces are kept, and `REM` is removed only when the user says so. Tuned Simon's BASIC, source maps, and decompiling a PRG stay out. A keyword abbreviation such as `pR` stays out. Full words in any ASCII case, and `?` for `PRINT`, are in.

## Menu

`tools_menu_items`, `menu_items`, `menu_len`, `dropdown_rect`, and `render_dropdown` take a `basic: bool`. Callers pass `active_buffer().language == Language::Basic`. The two labels are appended only when that is true, after Variables List. `dispatch_label` plus the existing `trim_end_matches('.')` turns them into `Renumber Lines` and `Compile to PRG`.

`MENU_BLOCK_COLS` stays 34. Both labels fit. The dropdown width stays driven by the longest current label.

## Shared dialog

One popup, `PopupFocus::BasicTool`. It does not open while another popup has focus. Quit confirm and the reload prompt still stack on top, as they do for every other popup.

| | Renumber | Compile |
| --- | --- | --- |
| Title | `Renumber` | `Compile to PRG` |
| Fields | `Step`, 5 columns, digits, filled with `10` | `File`, then `Step` (5 columns, digits, filled with `10`), then `Strip REM` |
| Strip REM | none | `[ Yes ]` and `[ No ]`, **No** selected |
| Primary button | `[ Renumber ]` | `[ Compile ]` |
| Other button | `[ Cancel ]` | `[ Cancel ]` |

The renumber dialog is 62 columns by 9 rows, centered. The rows inside the border are a blank, the step, a blank, the notice, a blank, and the buttons. The compile dialog is 62 columns by 11 rows. The rows inside the border are a blank, the file, the step, `Strip REM  [ Yes ] [ No ]`, the notice, a blank, and the buttons. Idun uses the full terminal for either dialog, `+ - |` borders, and `>` on the focused button. When Strip REM is focused, `>` marks the selected word.

The first field starts focused: the step on Renumber, the file on Compile. Its caret cell is `text_field::field_spans`. Left and Right move the caret inside a text field. Home and End move to the ends of that field. Backspace and Delete edit at the caret. A digit is the only character a step field accepts. The path field accepts a normal path character. A paste into a step field keeps ASCII digits in order. A paste into the path field drops control characters, the same way the file-dialog path does.

Tab and Shift+Tab cycle the controls. Renumber cycles the step, **Renumber**, and Cancel. Compile cycles the file, the step, Strip REM, **Compile**, and Cancel. On the Strip REM stop, Left and Right switch Yes and No, and so does Space. A click on `[ Yes ]` or `[ No ]` selects that word and focuses the stop. On Idun, Left and Right cycle once a button is focused, and Up and Down do too, matching the project-folder dialog. Enter on a text field or the primary button runs the action. Enter on Cancel cancels. Enter on Strip REM runs the compile. Esc cancels. A click on a button runs it. A click in a text field moves the caret and focuses that field. A click outside cancels. The button geometry lives in `src/ui/popups/basic_tool.rs` and is the only hit test.

The notice line is empty until a submit fails. The next edit of the field clears it. A notice wider than the inner row is cut on the left and starts with `…`, so the message at the right end stays on screen.

## Renumber

`basic::renumber(source, step) -> Result<String, BasicError>`.

`step` is an integer from 1 to 63999. The dialog's empty field, `0`, and a number past 63999 fail in the dialog with `Step must be 1 to 63999` and do not call `renumber`. The library returns the same error if a caller passes 0 or a value past 63999.

A numbered line is a line whose first non-whitespace characters are a decimal integer. Blank lines, label lines, and lines whose first non-whitespace character is `#` or `;` are not given a new number. A `#` or `;` line is copied through and is not scanned for jumps. Every other line is scanned, so `MENU: GOTO 10` keeps the label and still rewrites the `10`.

The new numbers follow source order. The first numbered line becomes `step`, the second `step * 2`, and so on. A product past 63999 fails with `Line number too big` and the buffer is unchanged. The same error is used when an existing number is past 63999.

The same existing number on two lines fails with `Duplicate line 10` (the number that was repeated). A file with no numbered line fails with `No line numbers`. Labels are left for Compile. Renumber does not invent numbers for them and does not rewrite `GOTO MENU` into `GOTO 40`.

Quotes, `REM`, and `DATA` follow the compiler. A number inside quotes, after `REM`, or inside `DATA` is text. `DATA` ends at a colon that is outside quotes. `REM` eats the rest of the line, colon included. A number that is the operand of `GOTO`, `GOSUB`, `THEN`, `GO TO`, or `GO SUB`, or a further number in that list after a comma, is an operand. `ON A GOTO 20,30` rewrites both numbers because the comma keeps the jump. `RUN` and `ELSE` are operands as well, even though the compiler stores them as text: `RUN 100` and `ELSE 20` name a line.

An operand whose integer value is in the old-to-new map is replaced with the new decimal number and no leading zeros. `GOTO 010` becomes `GOTO 20` when old line 10 moved to 20. An operand that is not in the map fails with `Line 4: no line 99` and the buffer is unchanged.

The line's own number is the integer at the start, after whitespace. Only those digits change. `10PRINT` becomes `20PRINT`. `  10 PRINT` keeps the two spaces.

Lines split on LF, CR, or CRLF. A Commodore or VS64 source is CR-only, and each CR is its own line. The result uses `\n`, and it ends with `\n` when the source ended with a line break.

On success `Buffer::replace_document` installs the new text. That is one undo, the modified flag, a generation bump, and the caret kept on the same visual line and column. The status notice is `Renumbered` even when the text was already in that shape and `replace_document` does nothing.

`10 GOTO 20` then `20 END`, with step 5, becomes `5 GOTO 10` then `10 END`. Source order wins over numeric order: a file whose first numbered line is 30 and whose second is 10 becomes 10 then 20, and a jump to the old 10 follows the line that used to be numbered 10.

## Compile

`basic::compile(source, name, read, step, strip_rem) -> Result<Vec<u8>, BasicError>`.

`step` is an integer from 1 to 63999. `0` and a value past 63999 fail with `step must be 1 to 63999` and no file is written. `strip_rem` is a bool. `name` is the buffer path or `untitled`, and on the command line it is the input path. `read` loads an included file. The dialog's `read` reads from disk. An included file that is also a dirty tab is read from disk.

The PRG starts with the load address `01 08`. Each line is a little-endian link to the next line, a little-endian line number, the token bytes, and a `00`. The file ends with `00 00`. The link is the absolute address of the next line. The first line starts at `$0801`. A link that would pass `$FFFF` fails with `Program too big` and no file is written. An empty source, or a source of only blank and directive lines, writes `01 08 00 00`.

### Lines, numbers, and labels

The compiler strips each line, then skips an empty line. A line whose first character is `#` or `;` is a directive. Every other line is BASIC.

Every emitted statement line is numbered `step`, then `2 * step`, then `3 * step`, in source order. A product past 63999 fails with `line number too big` and no file is written. The open buffer is not edited. A decimal integer at the start of a source line is the old number. It is not copied into the PRG. A jump to that old number uses the new number of the first emitted line that wore it. A jump to an old number that no line wore fails with `no line 99`.

A label is `[A-Za-z_][A-Za-z0-9_]+` followed by `:`, at least two characters, and the name is not exactly a V2 keyword in any ASCII case. `PRINT:` is a statement. `PRINT1:` is a label. `A:` is a statement, because one character is too short. Names are matched without regard to case.

A label with nothing after the colon names the next BASIC line. Several of those in a row share that line. A label with code on the same line (`MENUCURS: POKE 1,2`) names that line. A label still waiting at the end of the file becomes its own line at the next step number, so `GOTO trailing` still has a line to land on. With `strip_rem` off that line is `REM`. With `strip_rem` on it has no statement bytes.

A line with no number and no label still takes the next step number. `10 A=1` then `PRINT A` then `50 B=2` at step 10 is lines 10, 20, and 30. The old numbers 10 and 50 are only a jump map.

Two source lines may wear the same old number. Both are emitted, at two new numbers. A jump uses the first. Renumber is the tool that rejects the duplicate in the source.

### Tokens

Keywords are the V2 table in Appendix A, longest first. Equal lengths use that table's order, so `INPUT#` wins over `INPUT` and `PRINT#` wins over `PRINT`. `?` is `PRINT` (`$99`). Match is a prefix, in any ASCII case: `PRINTER` is the `PRINT` token plus the letters `ER`, which is how the C64 tokenizer and VS64 both read it.

`+ - * / ^ = < >` are tokens. `<=` is the `<` token then the `=` token. `TAB(` and `SPC(` include the parenthesis. `PI` is `$FF`.

A keyword byte is stored as that one byte. A space is stored only when the line already has bytes and the previous stored byte was not a space. A tab outside a string is dropped. A colon is a statement separator and is stored. Colons left at the end of the line are removed, so `PRINT:` compiles as a line whose only byte is the `PRINT` token.

`REM` (`$8F`) stores the rest of the line as PETSCII and stops the line, unless `strip_rem` is on. Stripping runs before tokenization. A `REM` in any ASCII case, outside quotes and outside `DATA`, is removed, and the rest of that line goes with it. The colon that introduced it is removed. `REMEMBER` stays. A `REM` inside quotes stays. A `REM` inside `DATA` stays, and `DATA REM` still contains the `REM` token. A line that was only a `REM` is still emitted at its new number with no statement bytes, so a jump to its old number still lands. `start: REM menu` becomes the label `start`. `10 PRINT "HI": REM note` at step 10 becomes the token bytes of `PRINT "HI"` on line 10.

`DATA` (`$83`) keeps going, and a following `+` or `-` is stored as a character rather than a token. Other keywords inside `DATA` still become tokens.

After `GOTO` (`$89`), `GOSUB` (`$8D`), `GO` (`$CB`), or `THEN` (`$A7`):

- Digits are an old line number. The stored bytes are the decimal digits of its new number. An old number that no line wore fails with `no line 99` and no file is written.
- `GO TO` is the `GO` token, a space, the `TO` token (`$A4`). `GO SUB` is the `GO` token, a space, the `GOSUB` token (`$8D`). The number or label after either form is then read as a jump.
- `THEN GOTO`, `THEN GOSUB`, and `THEN GO` are those tokens and the jump continues.
- An identifier is a label. The stored bytes are the decimal digits of its line. An unknown label fails with `undefined label 'missing'` and the file is not written.
- `THEN` followed by a name and then `=`, `$`, `%`, `(`, `[`, or `{` is an assignment, not a label. `IF A THEN B=1` stays an assignment. `THEN` followed by `#` (as in `GET#`) is parsed again as a keyword.

A comma does not end a jump, so `ON A GOTO 20,30` stores both new numbers. `RUN` and `ELSE` are not tokens that open a jump, and their following digits are still old line numbers: `RUN 20` stores the new number of old line 20. A missing old number fails the same way.

Letters outside strings are stored in the active case, then as PETSCII. The default case is the uppercase/graphics set: `a`–`z` are stored as `A`–`Z`. `#lowercase`, `#lower`, and `#cset1` switch to the other set, where `A`–`Z` are stored 32 higher and `a`–`z` are stored 32 lower. `#uppercase`, `#upper`, and `#cset0` switch back. The directive line itself emits nothing. The choice lasts until the next case directive, including across an include.

### Strings and braces

`"` and `'` both store a `"` byte (`$22`). `'` is raw: the characters inside are not case-flipped. `"` uses the active case. An unclosed string runs to the end of the line.

Inside either quote, `{...}` is a control code. A decimal, `$hex`, `0xhex`, `%binary`, or `0bbinary` is that byte. A name is Appendix B, matched without regard to case. `{2 right}` repeats the code. An unknown name is `$3F`. A `{` with no `}` eats the rest of the string as the name and then applies that rule.

U+2191 (↑) stores `$1E`. U+00A3 (£) stores `$5C`. Any other non-ASCII character fails with `bad character` and no file is written.

### Includes

`#include`, then an optional quote, then a path. The compiler tries an absolute path, then the path beside the file that contains the directive, then the process current directory. The first one `read` can load is compiled in place. A miss fails with `include file not found 'name'`. Including a file that is already on the include stack fails with `include cycle`.

### Dialog and command output

The dialog writes the bytes with `create` and `write`. Parent directories are created when they are missing. The io error's message is the notice. The status line uses the file name: `Wrote dice.prg`.

The command parses before raw mode, in `startup_from_args`. `--version` and `-V` still win and print the version. `--` still ends flags, so a later `--bas2prg` is a filename for the editor. `--bas2prg` takes one input file. `-o` and `--output` take the output path. `--step` takes the line step. A missing value, or a value that is not all digits, is a usage error. A numeric step of 0 or past 63999 is the library error and exits 1. `--strip-rem` turns stripping on. The default output uses `basic::prg_path`: a final extension of `bas`, in any ASCII case, is replaced with `prg`, and any other name gains `.prg`. `--idun`, `--no-idun`, a missing input, a second input, or a missing `-o` or `--step` value prints a usage line to stderr and exits 2. The usage line is:

```
rust-edit --bas2prg [-o output.prg] [--step N] [--strip-rem] file.bas
```

## Help

Desktop Shortcuts gains a **BASIC** group immediately after **Go to Line**:

| Left | Right |
| --- | --- |
| `Renumber Lines` | `Tools, on a .bas file` |
| (blank key) | `Step starts at 10` |
| `Compile to PRG` | `Tools, on a .bas file` |
| (blank key) | `Step 10, asks about REM` |
| `--bas2prg` | `Compile a file and exit` |

Each row fits the 58-column help body. The key column stays 28.

Idun help is one full-screen list, and that list may be longer than the 21 body rows on an 80×24 screen. The window already scrolls and already draws the overflow bar. The one-page cap goes away. Three rows are inserted after `Save As, lists, spelling`:

| Left | Right |
| --- | --- |
| `Renumber Lines` | `Tools on a .bas file. Step starts at 10` |
| `Compile to PRG` | `Tools on a .bas file. Step 10, asks REM` |
| `--bas2prg` | `Compile a .bas file, then exit` |

A row is at most 77 columns, so the overflow bar does not cover a character and a row does not wrap. The footer is `Esc closes. Up/Down scroll.` Up, Down, `j`, and `k` move one row. Ctrl+T and Ctrl+D page by the body height while help is open, and they do not move the editor caret. While any other popup is open they still page the editor. The bar shows the position. Idun has no mouse, so the bar is not a click target there. The desktop help's wheel and scrollbar drag are unchanged.

21 existing rows plus these 3 is 24. The 80×24 body is 21 rows, so the list overflows and the maximum scroll is 3.

## Errors

`BasicError` carries the file name, an optional 1-based line, and a message. A compile error displays as `name:line: message`, or `name: message` when there is no line. Renumber leaves the file name empty, and an empty name displays as `Line 4: no line 99`, or as the message alone when there is no line. The dialog's notice is that display. The command prints it to stderr.

Library messages, lowercase after the line number:

- `undefined label 'missing'`
- `line number too big`
- `bad character`
- `include file not found 'x.bas'`
- `include cycle`
- `program too big`
- `no line numbers`
- `duplicate line 10`
- `no line 99`
- `step must be 1 to 63999`

## Docs

The implementation updates these. This spec does not.

- `README.md` Menus: the two Tools items, when they appear, and the two commands. The Idun section: help scrolls, Up and Down move a row, Ctrl+T and Ctrl+D page it.
- `AGENTS.md`: the module, the command, the VS64 subset, and the Idun help scroll.
- `docs/Todo-List.md`: check off the BASIC-tools item in the implementation commit.

## Tests

Unit tests live in `src/basic.rs` and do not invoke Python. The hex below is the PRG for `step` 10 and `strip_rem` off. Token bytes match VS64 2.6.2 with crunch off. Line numbers are the step sequence, and a jump stores the new number. A one-line program whose only old number is 10 keeps the VS64 bytes, because its new number is also 10.

| Source | PRG hex |
| --- | --- |
| `10 PRINT "HI"\n` | `01080c080a00992022484922000000` |
| `10 ?"HI"\n` | `01080b080a009922484922000000` |
| `10 PRINT "{clr}HI"\n` | `01080d080a0099202293484922000000` |
| `10 PRINT "{$93}"\n` | `01080b080a009920229322000000` |
| `10 PRINT "{2 right}X"\n` | `01080d080a009920221d1d5822000000` |
| `10 PRINT "{nope}"\n` | `01080b080a009920223f22000000` |
| `10 print "Ab"\n` | `01080c080a00992022414222000000` |
| `#lowercase\n10 print "Ab"\n` | `01080c080a00992022614222000000` |
| `10 PRINT 'Ab'\n` | `01080c080a00992022416222000000` |
| `label1:\n    A$="HELLO"\n    PRINT A$\n    GOTO label1\n` | `010810080a004124b22248454c4c4f220019081400992041240022081e0089203130000000` |
| `10 A=1\nPRINT A\n50 B=2\n` | `010809080a0041b23100110814009920410019081e0042b232000000` |
| `PRINT:\n` | `010807080a0099000000` |
| `10 PRINT "HI": REM note\n` | `010814080a009920224849223a208f204e4f5445000000` |
| `PRINT "X"\ntrailing:\n` | `01080b080a00992022582200110814008f000000` |
| `10 DATA 1,-2,REM\n` | `01080e080a008320312c2d322c8f000000` |
| `10 GOTO 20\n20 END\n` | `01080a080a0089203230001008140080000000` |
| `10 IF A THEN 20\n20 END\n` | `01080e080a008b204120a7203230001408140080000000` |
| `10 GO TO 20\n20 END\n` | `01080c080a00cb20a4203230001208140080000000` |
| `10 GO SUB 20\n20 RETURN\n` | `01080c080a00cb208d20323000120814008e000000` |
| `10 ON A GOTO 20,30\n20 END\n30 END\n` | `010811080a0091204120892032302c3330001708140080001d081e0080000000` |
| `10 IF K$="" GOTO MENU\nMENU: END\n` | `010812080a008b204b24b222222089203230001808140080000000` |
| `10 IF A THEN B=1\n` | `01080f080a008b204120a72042b231000000` |
| `10 IF A THEN10\n10 END\n` | `01080d080a008b204120a73130001308140080000000` |
| `SETUP:\nPRINT "A"\nGOSUB SETUP\n` | `01080b080a00992022412200140814008d203130000000` |
| `MENUCURS: POKE 1,2\nGOTO MENUCURS\n` | `01080b080a009720312c32001408140089203130000000` |
| `start:\nEND\nGO TO start\n` | `010807080a00800012081400cb20a4203130000000` |
| `; comment\n10 END\n` | `010807080a0080000000` |
| `#not a thing\n10 END\n` | `010807080a0080000000` |
| `PRINT1:\nGOTO PRINT1\n` | `01080a080a0089203130000000` |
| `\n\n` | `01080000` |
| `10 PRINT PI\n` | `010809080a009920ff000000` |
| `10 RUN 20\n20 END\n` | `01080a080a008a203230001008140080000000` |
| `10 TAB(4)\n` | `010809080a00a33429000000` |
| `10 PRINT SPC(2)\n` | `01080b080a009920a63229000000` |
| `10 IF A<=B THEN 20\n20 END\n` | `010811080a008b2041b3b24220a7203230001708140080000000` |
| `0 REM\n` | `010807080a008f000000` |
| `10 PRINT\n10 END\n` | `010807080a0099000d08140080000000` |

`GOTO missing` fails and names `undefined label 'missing'`. `A:` then `PRINT "Z"` then `GOTO A` fails the same way, because `A:` is too short to be a label.

`#include "inc.bas"` of a file whose text is `PRINT "IN"`, followed by `PRINT "OUT"`, at step 10 is `01080c080a00992022494e2200180814009920224f555422000000`.

`strip_rem` on, still at step 10:

- `10 PRINT "HI": REM note` is `01080c080a00992022484922000000`.
- `10 REM note` and `10 rem note` are `010806080a00000000`.
- `10 PRINT "REM"` is `01080d080a0099202252454d22000000`.
- `10 DATA REM` is `010809080a0083208f000000`.
- `10 GOTO 99` fails with `no line 99`.

Renumber tests:

- `10 PRINT\n20 GOTO 10\n` at step 5 is `5 PRINT\n10 GOTO 5\n`.
- `30 GOTO 10\n10 END\n` at step 10 is `10 GOTO 20\n20 END\n`.
- `10PRINT "HI"\n` at step 20 is `20PRINT "HI"\n`.
- `10 PRINT "GOTO 10"\n` at step 20 keeps the quoted `GOTO 10` and renumbers the line.
- `10 REM GOTO 10\n` at step 20 keeps the `10` inside the remark.
- `10 DATA 10\n` at step 20 keeps the data `10`.
- `10 END\nMENU:\nGOTO 10\n` at step 10 keeps the `MENU:` line and the jump text `GOTO 10`.
- `10 END\nMENU: GOTO 10\n` at step 20 is `20 END\nMENU: GOTO 20\n`.
- `10 END\n20 RUN 10\n` at step 5 is `5 END\n10 RUN 5\n`.
- `10 END\n20 IF A THEN 10 ELSE 10\n` at step 5 is `5 END\n10 IF A THEN 5 ELSE 5\n`.
- A file of only `MENU:\nPRINT "A"\n` fails with `no line numbers`.
- `10 GOTO 99\n` fails with `no line 99`.
- Two lines numbered 10 fail with `duplicate line 10`.
- Step 0 and step 64000 fail with `step must be 1 to 63999`.

`startup_from_args` tests: `--bas2prg a.bas` is the command with input `a.bas`, no output, step 10, and `strip_rem` false. `--bas2prg -o b.prg --step 5 --strip-rem a.bas` sets those three. `--version` still wins beside `--bas2prg`. `-- --bas2prg` is an editor filename. A second input, a missing input, `--bas2prg --idun`, and `--step` with no number are usage errors.

Help tests: the desktop shortcuts text contains `Renumber Lines` and `Compile to PRG`. On 80×24 the Idun list overflows, `clamp_help_scroll` of `u16::MAX` is 3, and Ctrl+T while help is open changes the help scroll and leaves the caret byte at 0. Ctrl+T with help closed still pages the editor.

## Out of scope

Crunch, Tuned Simon's BASIC, source maps, decompiling, keyword abbreviations, and a renumber command. Machine-language bytes appended to a PRG. Writing a SEQ. Running the PRG on a C64 from the editor.

## Appendix A — V2 tokens

`END` `$80`, `FOR` `$81`, `NEXT` `$82`, `DATA` `$83`, `INPUT#` `$84`, `INPUT` `$85`, `DIM` `$86`, `READ` `$87`, `LET` `$88`, `GOTO` `$89`, `RUN` `$8A`, `IF` `$8B`, `RESTORE` `$8C`, `GOSUB` `$8D`, `RETURN` `$8E`, `REM` `$8F`, `STOP` `$90`, `ON` `$91`, `WAIT` `$92`, `LOAD` `$93`, `SAVE` `$94`, `VERIFY` `$95`, `DEF` `$96`, `POKE` `$97`, `PRINT#` `$98`, `PRINT` `$99`, `CONT` `$9A`, `LIST` `$9B`, `CLR` `$9C`, `CMD` `$9D`, `SYS` `$9E`, `OPEN` `$9F`, `CLOSE` `$A0`, `GET` `$A1`, `NEW` `$A2`, `TAB(` `$A3`, `TO` `$A4`, `FN` `$A5`, `SPC(` `$A6`, `THEN` `$A7`, `NOT` `$A8`, `STEP` `$A9`, `+` `$AA`, `-` `$AB`, `*` `$AC`, `/` `$AD`, `^` `$AE`, `AND` `$AF`, `OR` `$B0`, `>` `$B1`, `=` `$B2`, `<` `$B3`, `SGN` `$B4`, `INT` `$B5`, `ABS` `$B6`, `USR` `$B7`, `FRE` `$B8`, `POS` `$B9`, `SQR` `$BA`, `RND` `$BB`, `LOG` `$BC`, `EXP` `$BD`, `COS` `$BE`, `SIN` `$BF`, `TAN` `$C0`, `ATN` `$C1`, `PEEK` `$C2`, `LEN` `$C3`, `STR$` `$C4`, `VAL` `$C5`, `ASC` `$C6`, `CHR$` `$C7`, `LEFT$` `$C8`, `RIGHT$` `$C9`, `MID$` `$CA`, `GO` `$CB`, `PI` `$FF`.

## Appendix B — brace codes

The byte is PETSCII. Names are matched in any ASCII case.

`null`/`nul` 0, `space`/`spaces` 32, `return` 13, `shift-return`/`shift return` 141, `clr`/`clear` 147, `home` 19, `del` 20, `inst` 148, `stop`/`run/stop` 3, `esc` 27, `shift space`/`shift-space` 160, `upper`/`uppercase`/`cset0`/`swuc`/`ctrl-/` 142, `lower`/`lowercase`/`swlc`/`cset1` 14, `dish` 8, `ensh` 9, `cursor right`/`crsr right`/`right` 29, `cursor left`/`crsr left`/`left` 157, `cursor down`/`crsr down`/`down` 17, `cursor up`/`crsr up`/`up` 145, `black`/`blk` 144, `white`/`wht` 5, `red` 28, `cyan`/`cyn` 159, `purple`/`pur` 156, `green`/`grn` 30, `blue`/`blu` 31, `yellow`/`yel` 158, `orange`/`orng` 129, `brown`/`brn` 149, `pink`/`light-red`/`lred` 150, `gray1`/`darkgrey`/`gry1` 151, `grey`/`gry2` 152, `lightgreen`/`lgrn` 153, `lightblue`/`lblu` 154, `grey3`/`lightgrey`/`gry3` 155, `rvs on`/`rvon`/`rvs` 18, `rvs off`/`rvof`/`off` 146, `f1` 133, `f3` 134, `f5` 135, `f7` 136, `f2` 137, `f4` 138, `f6` 139, `f8` 140, `ctrl-c` 3, `ctrl-e` 5, `ctrl-h` 8, `ctrl-i` 9, `ctrl-m` 13, `ctrl-n` 14, `ctrl-r` 18, `ctrl-s` 19, `ctrl-t` 20, `ctrl-q` 17, `ctrl-1` 144, `ctrl-2` 5, `ctrl-3` 28, `ctrl-4` 159, `ctrl-5` 156, `ctrl-6` 30, `ctrl-7` 31, `ctrl-8` 158, `ctrl-9` 18, `ctrl-0` 146, `c=1` 129, `c=2` 149, `c=3` 150, `c=4` 151, `c=5` 152, `c=6` 153, `c=7` 154, `c=8` 155.
