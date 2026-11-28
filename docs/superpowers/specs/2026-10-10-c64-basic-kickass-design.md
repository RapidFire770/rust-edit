# C64 BASIC and KickAss language support

Date: 2026-10-10
Status: approved, not yet implemented

## Goal

Open the text sources under `~/Documents/Programming/C64` as real languages. `.bas` is Commodore BASIC as used by VS64. `.asm` is KickAssembler 6502. Both get syntax color, a status-bar name, a Help and README row, spellcheck inside comments and strings, and Ctrl+/.

## What the user sees

- `hello world/src/main.bas` and `guessing game/src/main.bas` are line-numbered BASIC (`10 REM`, `GOTO 110`, `{CLR}` inside strings). The status bar says `BASIC`.
- `dice-roll/src/main.bas` is the same language without line numbers (`labelSetup:`, `GOTO labelMenu`, `REM`). The status bar says `BASIC`.
- `BASIC-IDE/**/*.asm` is KickAssembler (`.cpu _6502`, `.const`, `.byte`, `.text`, `* = $0801`, `//` comments). The status bar says `KickAss`.
- Help → Languages and the README language table list both, in alphabetical order.
- `.c` files in that folder are already C. This work does not change them.

## Names and detection

Add two variants to `Language` in `src/buffer.rs`, and to `Language::ALL`:

| Variant | `label()` | syntect `name` | Extensions |
|---|---|---|---|
| `Basic` | `BASIC` | `BASIC` | `.bas` |
| `KickAsm` | `KickAss` | `KickAss` | `.asm` |

`Language::from_path` already lowercases the extension. Only those two extensions map to the new variants. `.s`, `.inc`, `.a65`, `.prg`, and every other extension stay on their current language. A `.prg` that is not valid UTF-8 keeps the existing refusal and does not become an empty tab.

`syntax_name` in `src/syntax.rs` returns the syntect names above. The grammar `name:` field must match that string exactly. Detection stays on `from_path`. Do not call syntect's extension finder.

Help (`languages_rows` in `src/ui/popups/help.rs`) and the README language table insert:

- `BASIC` / `.bas` between Bash and Batch (`BASIC` sorts before `Batch`)
- `KickAss` / `.asm` between JSONC and LaTeX

Each Help name is at most 16 columns, and each row fits the 58-column help body. The existing `language_rows_fit_the_narrow_help_body` test covers that.

## Highlighting

syntect 5.3's default newlines set has neither language. Add two self-contained grammars:

- `assets/syntaxes/BASIC.sublime-syntax`
- `assets/syntaxes/KickAss.sublime-syntax`

`build.rs` already loads every `*.sublime-syntax` in that directory into the packdump. Do not edit `build.rs`. Do not use Sublime `extends`. Do not add a crate.

Scopes the editor already understands:

- `comment` and `comment.*` for comments. Spellcheck reads these.
- `string` and `string.*` for quoted text. Spellcheck reads these.
- `keyword` for keywords, mnemonics, and directives.
- `constant.numeric` for numbers, including a BASIC line number.
- `entity.name.label` for a label name.
- `variable` for a PETSCII brace code. Spellcheck turns off on a `variable` scope, which is how `{CLR}` stays un-underlined inside a string.

Strings are their own context, pushed before comments and keywords, so a `REM` or `//` inside quotes stays a string. Comments are matched before keywords, so the rest of a `REM` or `//` line is not colored as code.

### BASIC

Case-insensitive Commodore BASIC V2, plus the VS64 forms in the C64 projects.

Comments. `REM` runs to the end of the line, including after a colon (`POKE 1,2: REM note`). Match any ASCII case. The match must end on a non-identifier, so `REMOTE` is not a comment. `REM` inside a string is not a comment.

Keywords, as whole words. `$` and `#` are part of the keyword when they belong to it (`CHR$`, `PRINT#`), and the match must not continue into another identifier after that sigil. `?` is the `PRINT` abbreviation.

Commands: `END`, `FOR`, `NEXT`, `DATA`, `INPUT#`, `INPUT`, `DIM`, `READ`, `LET`, `GOTO`, `RUN`, `IF`, `RESTORE`, `GOSUB`, `RETURN`, `REM`, `STOP`, `ON`, `WAIT`, `LOAD`, `SAVE`, `VERIFY`, `DEF`, `POKE`, `PRINT#`, `PRINT`, `CONT`, `LIST`, `CLR`, `CMD`, `SYS`, `OPEN`, `CLOSE`, `GET`, `NEW`.

Other tokens: `TAB`, `TO`, `FN`, `SPC`, `THEN`, `NOT`, `STEP`, `AND`, `OR`.

Functions: `ABS`, `ASC`, `ATN`, `CHR$`, `COS`, `EXP`, `FRE`, `INT`, `LEFT$`, `LEN`, `LOG`, `MID$`, `PEEK`, `POS`, `RIGHT$`, `RND`, `SGN`, `SIN`, `SQR`, `STR$`, `TAN`, `USR`, `VAL`.

Strings. Double quotes. No escape processing. Inside a string, a brace code `{CLR}` is `variable.other`: an opening `{`, a letter, then letters, digits, spaces, or hyphens, then `}`. That covers `{CLR}`, `{GRN}`, `{YEL}`, and `{shift-space}`.

Numbers. Decimal digit runs are `constant.numeric`. BASIC V2 has no hex or binary literals, so `$` is not a number in this grammar.

Line numbers and labels. A leading decimal integer is a number. A label is an identifier (`[A-Za-z_][A-Za-z0-9_]*`) followed by `:`, at the start of a statement after optional whitespace and an optional line number (`labelSetup:`, `labelMenuCurs: POKE ...`). The name is `entity.name.label`. A keyword inside a longer identifier is not a keyword (`PRINTER` is not `PRINT`).

Preprocessor. A line whose first non-whitespace character is `#` followed by a word (`#lowercase`, `#linestep`, `#lineskip`) is one directive for the rest of the line.

Out of this grammar: Simon's BASIC tokens, illegal opcodes, and any BASIC other than this one.

### KickAss

The subset used by `BASIC-IDE`, plus the neighboring directives named here.

Comments. `//` runs to the end of the line. `/*` starts a block comment that ends at `*/` and may cross lines. Neither form starts inside a string.

Mnemonics. The official 6502 set, any ASCII case, as whole words: `ADC`, `AND`, `ASL`, `BCC`, `BCS`, `BEQ`, `BIT`, `BMI`, `BNE`, `BPL`, `BRK`, `BVC`, `BVS`, `CLC`, `CLD`, `CLI`, `CLV`, `CMP`, `CPX`, `CPY`, `DEC`, `DEX`, `DEY`, `EOR`, `INC`, `INX`, `INY`, `JMP`, `JSR`, `LDA`, `LDX`, `LDY`, `LSR`, `NOP`, `ORA`, `PHA`, `PHP`, `PLA`, `PLP`, `ROL`, `ROR`, `RTI`, `RTS`, `SBC`, `SEC`, `SED`, `SEI`, `STA`, `STX`, `STY`, `TAX`, `TAY`, `TSX`, `TXA`, `TXS`, `TYA`. Illegal and 65C02 opcodes stay plain text.

Directives. A leading dot and one of these names, any ASCII case: `byte`, `word`, `text`, `fill`, `const`, `var`, `label`, `macro`, `function`, `importonce`, `import`, `cpu`, `if`, `else`, `for`, `while`, `return`. Try `importonce` before `import` so the shorter name does not win. Also color `* =` with optional whitespace between the star and the equals.

Numbers. `$` plus hex digits, `%` plus binary digits, and a decimal digit run. An immediate `#` directly before one of those (`#$02`, `#%10`, `#2064`) is part of that number or the punctuation in front of it. Either painting is fine as long as the marker and the digits are not left as plain text.

Labels. An identifier at the start of a line, after optional whitespace, followed by `:`, is `entity.name.label` (`main:`).

Strings. Double quotes, as their own context.

KickAss script blocks (`function`, `{ ... }` used as the assembler's JavaScript-like language) stay plain text, except that top-level string and comment rules still apply inside them. Do not add a script-keyword list.

## Comments (Ctrl+/)

`Language::line_comment_prefix` returns `REM` for `Basic` and `//` for `KickAsm`. `block_comment_pair` returns `None` for both. KickAss `/* */` is highlighted and is not what the toggle inserts. That matches the existing rule that a language with a line comment uses the line token only.

KickAss calls the existing `Buffer::toggle_line_comment("//")`. No new placement rule.

BASIC does not call that function. `App::toggle_line_comment` calls a new `Buffer::toggle_basic_line_comment` when the language is `Basic`. Batch keeps `toggle_line_comment("REM")`, so a Batch line that starts with digits still gets `REM` in front of the digits.

`toggle_basic_line_comment` uses the same line span, one undo step, blank-line handling, and `comment_prefix_len` rules as `toggle_line_comment`. The token is the uppercase string `REM`. Matching is any ASCII case and stops at a word boundary.

Placement on each line, after the existing ASCII indent skip:

- If the next characters are a decimal integer, the insert and remove point is after those digits and after one space when a space is already there.
- Otherwise the point is the first non-whitespace character, as with every other line comment.

Consequences:

| Before | After one press | After the second press |
|---|---|---|
| `10 PRINT "HI"` | `10 REM PRINT "HI"` | `10 PRINT "HI"` |
| `10  PRINT "HI"` | `10 REM  PRINT "HI"` | `10  PRINT "HI"` |
| `10PRINT "HI"` | `10 REM PRINT "HI"` | `10 PRINT "HI"` |
| `10REM PRINT "HI"` | `10PRINT "HI"` | `10 REM PRINT "HI"` |
| `labelSetup:` | `REM labelSetup:` | `labelSetup:` |
| `POKE 1,2: REM note` | `REM POKE 1,2: REM note` | `POKE 1,2: REM note` |
| `    lda #$02` (KickAss) | `    // lda #$02` | `    lda #$02` |

A `REM` that is not at that point is left in place. Removing the token also removes one following space when that space is present. It does not remove the line number. Commenting a line that had no space after the line number inserts one space with the token (`10PRINT` becomes `10 REM PRINT`), and the following uncomment leaves that space (`10 PRINT`). Uncommenting a line that was already glued (`10REM`) still returns `10PRINT`, because there was no space to leave behind.

## What stays as it is

Spellcheck. `spell_kind` already returns `CommentsAndStrings` for every language other than plain text, Markdown, reStructuredText, JSON, JSONC, and Diff. No new arm. Comments and strings are checked. Keywords, mnemonics, labels, and `{CLR}` are not, because their scopes are not `comment` or `string`, and `{CLR}` is `variable`.

Format Document. Add `Basic` and `KickAsm` to the same arms as `Batch` in `dummy_filename` and `command_spec` (`src/format.rs`). There is no external formatter. The builtin cleanup still runs.

Symbol lists. `symbols::supports` stays a fixed list that does not include these two. Function List and Variables List report no symbols. No new scanner.

Indent. `newline_with_indent` still adds one indent level when the line ends in `:`. A BASIC or KickAss label keeps that behavior. Do not make indent language-aware in this change.

## Docs

Update these in the implementation, not in the spec commit:

- `README.md` language table. `BASIC` / `.bas` goes between Bash and Batch. `KickAss` / `.asm` goes between JSONC and LaTeX. Add KickAss to the `//` bullet. Add a BASIC bullet: `REM`, any ASCII case, placed after a leading line number, and a longer word such as `REMOTE` is not a comment.
- `src/ui/popups/help.rs` language rows, in that same order. The Ctrl+/ shortcut row stays the generic line. It does not list tokens per language.
- `AGENTS.md` comment-token paragraph, the syntax-grammar paragraph, and the `assets/syntaxes/` line in the tree. Record `Basic` / `KickAsm`, the extensions, `REM` after a line number, and `//` for KickAss.
- `docs/Todo-List.md` feature line "Add BASIC and Assembly as a supported programming language so projects in my ~/Documents/Programming/C64 can be opened and highlighted, commented, etc." Check it off in the implementation commit.

## Tests

Add or extend unit tests so the following hold:

- `from_path` maps `main.bas`, `MAIN.BAS`, and `basic-ide.asm` to the new variants. `file.s`, `file.inc`, `file.a65`, and `file.prg` do not become either variant.
- `line_comment_prefix` is `REM` for BASIC and `//` for KickAss. `block_comment_pair` is `None` for both.
- The BASIC round trips in the table above, including a glued `10REM` and a trailing `REM` that is not the toggled token.
- Batch `10 ECHO hi` still becomes `REM 10 ECHO hi` through `toggle_line_comment("REM")`.
- KickAss indent plus `lda #$02` round-trips through `//`.
- `every_language_resolves_to_a_real_syntax` passes, which requires the grammar `name` to match `syntax_name`.
- A BASIC sample with a keyword, a string, a `REM`, and a `{CLR}` uses more than one foreground color. `REM` inside quotes keeps the string color. The word inside `REM` keeps the comment color.
- A KickAss sample with a mnemonic, `#$02`, a label, and `//` uses more than one foreground color. `//` inside quotes keeps the string color. A `/* */` block that starts on one line still comments the next line.
- Spellcheck regions include the text of a BASIC `REM` and a KickAss `//`, and exclude `PRINT`, `lda`, and the inside of `{CLR}`.
- `command_spec` is `None` for both languages.
- Help rows for the two new languages fit the narrow body.

## Out of scope

- Function List and Variables List scanners for labels, macros, or `.const`.
- An external formatter, or a BASIC renumber command.
- ca65, NASM, ACME, 64tass, or any comment token other than `//` on `.asm`.
- Claiming `.s`, `.inc`, or `.a65`.
- Opening `.prg` bytes as source.
- Simon's BASIC, illegal opcodes, and the KickAss script language.
- Changing Enter-after-colon indent.
- macOS or Windows support.
