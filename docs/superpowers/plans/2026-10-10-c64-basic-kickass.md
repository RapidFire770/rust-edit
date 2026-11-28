# C64 BASIC and KickAss Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Open `.bas` as Commodore/VS64 BASIC and `.asm` as KickAssembler, with highlighting, status-bar names, Help and README rows, spellcheck in comments and strings, and Ctrl+/.

**Architecture:** Add `Language::Basic` and `Language::KickAsm` beside the existing languages. Two self-contained `sublime-syntax` files supply color; `build.rs` already packs that directory. BASIC comment toggle is its own buffer function so a leading line number stays in front of `REM`. Batch keeps the generic `REM` path. No symbol scanner and no external formatter.

**Tech Stack:** Rust 2021, syntect 5.3 (Oniguruma grammars, no Sublime `extends`), existing `spellcheck` scope rules. Cargo is `$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo` (`/usr/bin/cargo` is the broken zcode proxy). Tests are `cargo test --bin rust-edit`. Commits stay on local `main`. Do not push.

**Spec:** `docs/superpowers/specs/2026-10-10-c64-basic-kickass-design.md`

---

## File structure

- Create: `assets/syntaxes/BASIC.sublime-syntax` — Commodore BASIC V2 plus VS64 labels, `{CLR}`, and `#` directives.
- Create: `assets/syntaxes/KickAss.sublime-syntax` — KickAssembler 6502: `//`, `/* */`, mnemonics, dot-directives, `* =`, numbers, labels.
- Modify: `src/buffer.rs` — variants, detection, prefixes, `toggle_basic_line_comment`.
- Modify: `src/syntax.rs` — `syntax_name` plus color tests.
- Modify: `src/format.rs` — both languages join the builtin-only arms.
- Modify: `src/spellcheck.rs` — region tests only. No `spell_kind` arm.
- Modify: `src/app.rs` — `toggle_line_comment` dispatches BASIC.
- Modify: `src/ui/popups/help.rs` — language rows.
- Modify: `README.md`, `AGENTS.md`, `docs/Todo-List.md`.
- Do not edit: `build.rs`, `src/symbols.rs`, `newline_with_indent`.

Set this once per shell:

```bash
CARGO="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo"
```

---

### Task 1: Register both languages

**Files:**
- Create: `assets/syntaxes/BASIC.sublime-syntax`
- Create: `assets/syntaxes/KickAss.sublime-syntax`
- Modify: `src/buffer.rs` (enum, `ALL`, `label`, `from_path`, `line_comment_prefix`, tests)
- Modify: `src/syntax.rs` (`syntax_name`)
- Modify: `src/format.rs` (both `match language` arms and the builtin test)

These stubs exist so `every_language_resolves_to_a_real_syntax` passes. Tasks 4 and 5 replace the files with the real grammars.

- [ ] **Step 1: Write the failing tests**

In `language_detection` in `src/buffer.rs`, add these pairs to the `cases` array:

```rust
("main.bas", Language::Basic),
("MAIN.BAS", Language::Basic),
("basic-ide.asm", Language::KickAsm),
("file.ASM", Language::KickAsm),
("file.s", Language::Plain),
("file.inc", Language::Plain),
("file.a65", Language::Plain),
("file.prg", Language::Plain),
```

In `comment_tokens_cover_every_language`, add these rows after the Batch row:

```rust
(Language::Basic, Some("REM"), None),
(Language::KickAsm, Some("//"), None),
```

In `languages_without_a_stdin_tool_use_the_builtin_pass` in `src/format.rs`, add `Language::Basic` and `Language::KickAsm` to the list.

- [ ] **Step 2: Run the tests to verify they fail**

```bash
"$CARGO" test --bin rust-edit language_detection -- --test-threads=8
```

Expected: compile error, no variant `Basic` on `Language`.

- [ ] **Step 3: Add the variants and the stub grammars**

At the end of `enum Language`, after `Batch`, add `Basic` and `KickAsm`.

Append both to `Language::ALL` after `Language::Batch`.

In `label`:

```rust
Language::Basic => "BASIC",
Language::KickAsm => "KickAss",
```

In `from_path`, before the `_` arm:

```rust
"bas" => Language::Basic,
"asm" => Language::KickAsm,
```

In `line_comment_prefix`, change the Batch arm and the end of the `//` arm to:

```rust
Language::Jsonc | Language::KickAsm => Some("//"),
```

```rust
Language::Batch | Language::Basic => Some("REM"),
```

Leave `block_comment_pair` on `_ => None`.

In `syntax_name` in `src/syntax.rs`:

```rust
Language::Basic => "BASIC",
Language::KickAsm => "KickAss",
```

In both `dummy_filename` and `command_spec` in `src/format.rs`, add `| Language::Basic | Language::KickAsm` beside `| Language::Batch`.

Create `assets/syntaxes/BASIC.sublime-syntax`:

```yaml
%YAML 1.2
---
name: BASIC
file_extensions:
  - bas
scope: source.basic
contexts:
  main:
    - match: '$'
```

Create `assets/syntaxes/KickAss.sublime-syntax`:

```yaml
%YAML 1.2
---
name: KickAss
file_extensions:
  - asm
scope: source.kickass
contexts:
  main:
    - match: '$'
```

The `name:` values must be exactly `BASIC` and `KickAss`. Do not edit `build.rs`.

- [ ] **Step 4: Run the tests to verify they pass**

```bash
"$CARGO" test --bin rust-edit language_detection comment_tokens_cover_every_language every_language_resolves_to_a_real_syntax languages_without_a_stdin_tool -- --test-threads=8
```

Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/buffer.rs src/syntax.rs src/format.rs assets/syntaxes/BASIC.sublime-syntax assets/syntaxes/KickAss.sublime-syntax
git commit -m "$(cat <<'EOF'
feat(lang): detect Commodore BASIC and KickAss files

.bas and .asm get status-bar names and comment tokens. Stub grammars
keep the syntax lookup green until the real rules land.
EOF
)"
```

---

### Task 2: BASIC comment placement

**Files:**
- Modify: `src/buffer.rs` (`toggle_basic_line_comment` and tests)

`toggle_line_comment("REM")` stays the Batch path. A BASIC line number is handled only by the new function.

- [ ] **Step 1: Write the failing test**

Add this test next to `toggle_batch_comment_matches_any_case_but_not_a_longer_word`:

```rust
#[test]
fn toggle_basic_line_comment_keeps_a_leading_line_number() {
    let round_trip = [
        ("10 PRINT \"HI\"", "10 REM PRINT \"HI\""),
        ("10  PRINT \"HI\"", "10 REM  PRINT \"HI\""),
        ("labelSetup:", "REM labelSetup:"),
        ("POKE 1,2: REM note", "REM POKE 1,2: REM note"),
        ("    10 PRINT \"HI\"", "    10 REM PRINT \"HI\""),
    ];
    for (src, commented) in round_trip {
        let mut b = Buffer::from_str(src, None);
        assert!(b.toggle_basic_line_comment(), "{src}");
        assert_eq!(b.text(), commented, "{src}");
        assert!(b.toggle_basic_line_comment(), "{src}");
        assert_eq!(b.text(), src, "{src}");
    }

    let mut glued = Buffer::from_str("10PRINT \"HI\"", None);
    assert!(glued.toggle_basic_line_comment());
    assert_eq!(glued.text(), "10 REM PRINT \"HI\"");
    assert!(glued.toggle_basic_line_comment());
    assert_eq!(glued.text(), "10 PRINT \"HI\"");

    let mut already = Buffer::from_str("10REM PRINT \"HI\"", None);
    assert!(already.toggle_basic_line_comment());
    assert_eq!(already.text(), "10PRINT \"HI\"");
    assert!(already.toggle_basic_line_comment());
    assert_eq!(already.text(), "10 REM PRINT \"HI\"");

    let mut lower = Buffer::from_str("10 rem PRINT \"HI\"", None);
    assert!(lower.toggle_basic_line_comment());
    assert_eq!(lower.text(), "10 PRINT \"HI\"");

    let mut remote = Buffer::from_str("REMOTE = 1", None);
    assert!(remote.toggle_basic_line_comment());
    assert_eq!(remote.text(), "REM REMOTE = 1");

    let mut kick = Buffer::from_str("    lda #$02\n", None);
    assert!(kick.toggle_line_comment("//"));
    assert_eq!(kick.text(), "    // lda #$02\n");
    assert!(kick.toggle_line_comment("//"));
    assert_eq!(kick.text(), "    lda #$02\n");

    let mut batch = Buffer::from_str("10 ECHO hi", None);
    assert!(batch.toggle_line_comment("REM"));
    assert_eq!(batch.text(), "REM 10 ECHO hi");
}

#[test]
fn toggle_basic_line_comment_selection_is_one_undo() {
    let mut b = Buffer::from_str("10 PRINT \"A\"\n\n20 GOTO 10\n", None);
    b.selection = Some(0..b.rope.len_bytes());
    b.selection_anchor = Some(0);
    assert!(b.toggle_basic_line_comment());
    assert_eq!(b.text(), "10 REM PRINT \"A\"\nREM \n20 REM GOTO 10\n");
    b.undo();
    assert_eq!(b.text(), "10 PRINT \"A\"\n\n20 GOTO 10\n");
}
```

The `lda` and Batch assertions use functions that already exist. They pin those paths in the same test.

- [ ] **Step 2: Run the test to verify it fails**

```bash
"$CARGO" test --bin rust-edit toggle_basic_line_comment -- --test-threads=8
```

Expected: compile error, no method `toggle_basic_line_comment`.

- [ ] **Step 3: Implement the BASIC placement**

Add this helper next to `comment_prefix_len`. Digit bytes are ASCII, so the index stays on a char boundary.

```rust
/// Where a BASIC `REM` starts. After ASCII indent, skip a leading line
/// number and one space that is already there. Otherwise the first
/// non-whitespace byte, matching `toggle_line_comment`.
fn basic_comment_at(body: &str) -> usize {
    let ws_len = leading_ascii_ws_len(body);
    let rest = &body[ws_len..];
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 {
        return ws_len;
    }
    let gap = usize::from(rest[digits..].starts_with(' '));
    ws_len + digits + gap
}
```

Add the method next to `toggle_line_comment`:

```rust
/// BASIC `REM` toggle. Same span, undo, and word-boundary rules as
/// `toggle_line_comment`, but a leading line number stays in front of `REM`.
pub fn toggle_basic_line_comment(&mut self) -> bool {
    const PREFIX: &str = "REM";
    let (start_line, end_line) = self.comment_line_span();
    let uncomment = self.span_is_basic_commented(start_line, end_line);
    self.push_undo();
    for line_idx in (start_line..=end_line).rev() {
        let line_start = self.rope.line_to_byte(line_idx);
        let raw = self.line(line_idx);
        let body = raw.trim_end_matches(['\n', '\r']);
        let at = basic_comment_at(body);
        if uncomment {
            if body[at..].trim().is_empty() {
                continue;
            }
            let Some(n) = comment_prefix_len(&body[at..], PREFIX) else {
                continue;
            };
            let remove_at = line_start + at;
            self.remove_byte_range(remove_at, remove_at + n);
            self.shift_positions_after_edit(remove_at, n, false);
        } else {
            let insert_at = line_start + at;
            // `10PRINT` has no space after the digits. Insert one with the
            // token so the result is `10 REM PRINT`. A spaced line already
            // sits past that space, so it still gets `REM ` only. A bare
            // `10` gets `REM ` with no extra leading space, and uncomment
            // returns `10`.
            let glued = at > leading_ascii_ws_len(body)
                && !body[..at].ends_with(' ')
                && !body[at..].is_empty();
            let text = if glued { " REM " } else { "REM " };
            self.insert_at_byte(insert_at, text);
            self.shift_positions_after_edit(insert_at, text.len(), true);
        }
    }
    self.is_modified = true;
    self.bump_generation();
    self.adjust_scroll();
    true
}

fn span_is_basic_commented(&self, start: usize, end: usize) -> bool {
    let mut saw_code = false;
    for line_idx in start..=end {
        let raw = self.line(line_idx);
        let body = raw.trim_end_matches(['\n', '\r']);
        let at = basic_comment_at(body);
        if body[at..].trim().is_empty() {
            continue;
        }
        saw_code = true;
        if comment_prefix_len(&body[at..], "REM").is_none() {
            return false;
        }
    }
    saw_code
}
```

- [ ] **Step 4: Run the test to verify it passes**

```bash
"$CARGO" test --bin rust-edit toggle_basic_line_comment toggle_batch_comment -- --test-threads=8
```

Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/buffer.rs
git commit -m "$(cat <<'EOF'
feat(comment): put BASIC REM after a leading line number

10 PRINT becomes 10 REM PRINT. Batch still inserts REM in front of
a line that happens to start with digits.
EOF
)"
```

---

### Task 3: Ctrl+/ uses the BASIC function

**Files:**
- Modify: `src/app.rs` (`App::toggle_line_comment` and a test)

- [ ] **Step 1: Write the failing test**

Add this next to `toggle_comment_markdown_wraps_html_and_json_notices`:

```rust
#[test]
fn toggle_comment_basic_keeps_the_line_number() {
    let mut app = App::new(&[]);
    app.buffers[0] = Buffer::from_str("10 PRINT \"HI\"\n", Some(PathBuf::from("main.bas")));
    app.toggle_line_comment();
    assert_eq!(app.active_buffer().text(), "10 REM PRINT \"HI\"\n");
    assert!(app.format_status.is_none());
    app.toggle_line_comment();
    assert_eq!(app.active_buffer().text(), "10 PRINT \"HI\"\n");

    let mut kick = App::new(&[]);
    kick.buffers[0] = Buffer::from_str("    lda #$02\n", Some(PathBuf::from("basic-ide.asm")));
    kick.toggle_line_comment();
    assert_eq!(kick.active_buffer().text(), "    // lda #$02\n");
}
```

- [ ] **Step 2: Run the test to verify it fails**

```bash
"$CARGO" test --bin rust-edit toggle_comment_basic_keeps_the_line_number -- --test-threads=8
```

Expected: FAIL. The text is `REM 10 PRINT "HI"\n` because `line_comment_prefix` still takes the generic path.

- [ ] **Step 3: Dispatch BASIC before the generic prefix**

Replace the start of `App::toggle_line_comment` so BASIC is chosen first:

```rust
pub fn toggle_line_comment(&mut self) {
    let lang = self.active_buffer().language;
    let changed = if lang == crate::buffer::Language::Basic {
        self.active_buffer_mut().toggle_basic_line_comment()
    } else if let Some(prefix) = lang.line_comment_prefix() {
        self.active_buffer_mut().toggle_line_comment(prefix)
    } else if let Some((open, close)) = lang.block_comment_pair() {
        self.active_buffer_mut().toggle_block_comment(open, close)
    } else {
        self.format_status = Some("No comment for this file".to_string());
        return;
    };
    if changed && self.is_find_active() {
        self.update_find_matches();
    }
}
```

Update the doc comment on the method to say BASIC inserts `REM` after a leading line number, and KickAss uses `//`.

- [ ] **Step 4: Run the test to verify it passes**

```bash
"$CARGO" test --bin rust-edit toggle_comment_basic_keeps_the_line_number toggle_comment_markdown -- --test-threads=8
```

Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/app.rs
git commit -m "$(cat <<'EOF'
feat(comment): route Ctrl+/ for BASIC through the line-number rule

KickAss still uses the // toggle. Markdown and JSON are unchanged.
EOF
)"
```

---

### Task 4: BASIC grammar

**Files:**
- Modify: `assets/syntaxes/BASIC.sublime-syntax` (replace the stub)
- Modify: `src/syntax.rs` (color test)
- Modify: `src/spellcheck.rs` (region test)

- [ ] **Step 1: Write the failing tests**

Add this test in `src/syntax.rs` next to `added_grammars_use_more_than_one_color`. `distinct_fg_count` and `fg_containing` are already in that module.

```rust
#[test]
fn basic_grammar_colors_code_strings_and_comments() {
    let sh = SyntaxHighlighter::new();
    assert!(distinct_fg_count(&sh, "10 PRINT \"HI\"\nREM note\n", Language::Basic) > 1);

    let quoted = sh.highlight("10 PRINT \"REM {CLR}\"\n", Language::Basic);
    let inside = fg_containing(&quoted[0], "REM");
    let keyword = fg_containing(&quoted[0], "PRINT");
    assert_ne!(inside, keyword, "REM inside quotes stays a string");

    let comment = sh.highlight("POKE 1,2: REM note\n", Language::Basic);
    let poke = fg_containing(&comment[0], "POKE");
    let note = fg_containing(&comment[0], "note");
    assert_ne!(poke, note, "a trailing REM starts a comment");
    assert_eq!(
        fg_containing(&comment[0], "REM"),
        note,
        "the REM token is part of the comment"
    );

    let remote = sh.highlight("REMOTE = 1\n", Language::Basic);
    assert_ne!(
        fg_containing(&remote[0], "OTE"),
        note,
        "REMOTE is not a REM comment"
    );
}
```

Add this test in `src/spellcheck.rs` next to `json_is_off_and_jsonc_checks_comments`:

```rust
#[test]
fn basic_spellcheck_reads_comments_and_strings_not_keywords_or_petscii() {
    let highlighter = SyntaxHighlighter::new();
    let basic = "10 PRINT \"HELLO {CLR} teh\"";
    let regions = checkable_regions(&highlighter, Language::Basic, &[basic]);
    let covers = |needle: &str| {
        let at = basic.find(needle).unwrap();
        regions[0]
            .iter()
            .any(|range| range.start <= at && range.end >= at + needle.len())
    };
    assert!(!covers("PRINT"), "PRINT {:?}", regions[0]);
    assert!(!covers("CLR"), "CLR {:?}", regions[0]);
    assert!(covers("teh"), "teh {:?}", regions[0]);

    let rem = "10 REM teh";
    let rem_regions = checkable_regions(&highlighter, Language::Basic, &[rem]);
    let at = rem.find("teh").unwrap();
    assert!(
        rem_regions[0]
            .iter()
            .any(|range| range.start <= at && range.end >= at + 3),
        "{:?}",
        rem_regions[0]
    );
}
```

- [ ] **Step 2: Run the tests to verify they fail**

```bash
"$CARGO" test --bin rust-edit basic_grammar_colors basic_spellcheck_reads -- --test-threads=8
```

Expected: FAIL. The stub grammar paints one color, and `teh` is not in a spellcheck region.

- [ ] **Step 3: Replace the BASIC grammar**

Write `assets/syntaxes/BASIC.sublime-syntax` with this exact file. Strings are a context, so `REM` inside quotes is not a comment. Comments are matched before keywords. `INPUT#` and `PRINT#` are listed before `INPUT` and `PRINT`. An unclosed quote ends at the line so it does not paint the rest of the file.

```yaml
%YAML 1.2
---
name: BASIC
file_extensions:
  - bas
scope: source.basic
contexts:
  main:
    - match: '^[ \t]*#[A-Za-z_][A-Za-z0-9_]*'
      scope: keyword.control.preprocessor.basic
      push:
        - meta_scope: keyword.control.preprocessor.basic
        - match: '$'
          pop: true
    - include: string
    - match: '(?i)(?<![A-Za-z0-9_])REM(?![A-Za-z0-9_])'
      scope: punctuation.definition.comment.basic
      push:
        - meta_scope: comment.line.rem.basic
        - match: '$'
          pop: true
    - match: '(?i)^[ \t]*([0-9]+)([ \t]+)(?!(?:RESTORE|RETURN|GOSUB|VERIFY|PRINT|INPUT|CLOSE|OPEN|THEN|NEXT|READ|DATA|STEP|STOP|WAIT|LOAD|SAVE|POKE|GOTO|CONT|LIST|DEF|DIM|FOR|GET|LET|NEW|NOT|RUN|SYS|TAB|SPC|AND|END|CLR|CMD|VAL|ABS|ASC|ATN|COS|EXP|FRE|INT|LEN|LOG|PEEK|POS|RND|SGN|SIN|SQR|TAN|USR|OR|FN|IF|ON|TO|REM)(?![A-Za-z0-9_]))([A-Za-z_][A-Za-z0-9_]*)[ \t]*(:)'
      captures:
        1: constant.numeric.basic
        3: entity.name.label.basic
        4: punctuation.separator.basic
    - match: '(?i)^[ \t]*(?!(?:RESTORE|RETURN|GOSUB|VERIFY|PRINT|INPUT|CLOSE|OPEN|THEN|NEXT|READ|DATA|STEP|STOP|WAIT|LOAD|SAVE|POKE|GOTO|CONT|LIST|DEF|DIM|FOR|GET|LET|NEW|NOT|RUN|SYS|TAB|SPC|AND|END|CLR|CMD|VAL|ABS|ASC|ATN|COS|EXP|FRE|INT|LEN|LOG|PEEK|POS|RND|SGN|SIN|SQR|TAN|USR|OR|FN|IF|ON|TO|REM)(?![A-Za-z0-9_]))([A-Za-z_][A-Za-z0-9_]*)[ \t]*(:)'
      captures:
        1: entity.name.label.basic
        2: punctuation.separator.basic
    - match: '(?i)(?<![A-Za-z0-9_])(?:(?:INPUT#|PRINT#|CHR\$|LEFT\$|RIGHT\$|MID\$|STR\$)(?![A-Za-z_])|(?:RESTORE|RETURN|GOSUB|VERIFY|PRINT|INPUT|CLOSE|OPEN|THEN|NEXT|READ|DATA|STEP|STOP|WAIT|LOAD|SAVE|POKE|GOTO|CONT|LIST|DEF|DIM|FOR|GET|LET|NEW|NOT|RUN|SYS|TAB|SPC|AND|END|CLR|CMD|VAL|ABS|ASC|ATN|COS|EXP|FRE|INT|LEN|LOG|PEEK|POS|RND|SGN|SIN|SQR|TAN|USR|OR|FN|IF|ON|TO)(?![A-Za-z0-9_]))'
      scope: keyword.control.basic
    - match: '(?<![A-Za-z0-9_])\?(?![A-Za-z0-9_])'
      scope: keyword.control.basic
    - match: '(?<![A-Za-z0-9_])[0-9]+(?![A-Za-z0-9_])'
      scope: constant.numeric.basic

  string:
    - match: '"'
      scope: punctuation.definition.string.begin.basic
      push:
        - meta_include_prototype: false
        - meta_scope: string.quoted.double.basic
        - match: '"'
          scope: punctuation.definition.string.end.basic
          pop: true
        - match: '\{[A-Za-z][A-Za-z0-9 -]*\}'
          scope: variable.other.petscii.basic
        - match: '$'
          pop: true
```

`INPUT#`, `PRINT#`, and the `$` functions use `(?![A-Za-z_])`. A following digit is the channel or the argument (`PRINT#1`, `CHR$65`), not another identifier. Letter keywords keep `(?![A-Za-z0-9_])`, so `PRINTER` and `GOTO10` are not keywords. The label rules use the same letter list plus `REM`, because a match at column 0 would otherwise swallow `10 REM:` and `10 PRINT:` before the comment and keyword rules. Do not add `REM` to the keyword group. Do not add `GET#`. The comment rule already owns `REM`.

- [ ] **Step 4: Run the tests to verify they pass**

```bash
"$CARGO" test --bin rust-edit basic_grammar_colors basic_spellcheck_reads every_language_resolves -- --test-threads=8
```

Expected: PASS. If `REMOTE` picks up the comment color, the `REM` lookahead is wrong. If `teh` inside `{CLR}` is covered, the brace rule is not `variable`.

- [ ] **Step 5: Commit**

```bash
git add assets/syntaxes/BASIC.sublime-syntax src/syntax.rs src/spellcheck.rs
git commit -m "$(cat <<'EOF'
feat(syntax): highlight Commodore BASIC

Colors V2 keywords, REM comments, strings, {CLR} codes, labels, and
VS64 preprocessor lines. Spellcheck stays on comments and strings.
EOF
)"
```

---

### Task 5: KickAss grammar

**Files:**
- Modify: `assets/syntaxes/KickAss.sublime-syntax` (replace the stub)
- Modify: `src/syntax.rs`
- Modify: `src/spellcheck.rs`

- [ ] **Step 1: Write the failing tests**

Add this test in `src/syntax.rs`:

```rust
#[test]
fn kickass_grammar_colors_mnemonics_numbers_and_comments() {
    let sh = SyntaxHighlighter::new();
    assert!(
        distinct_fg_count(&sh, "main:\n    lda #$02\n", Language::KickAsm) > 1
    );

    let quoted = sh.highlight("lda \"// not\"\n", Language::KickAsm);
    let slash = fg_containing(&quoted[0], "//");
    let word = fg_containing(&quoted[0], "not");
    let mnem = fg_containing(&quoted[0], "lda");
    assert_eq!(slash, word, "// inside a string stays a string");
    assert_ne!(slash, mnem);

    let block = sh.highlight("/*\nstill\n*/\n", Language::KickAsm);
    assert_eq!(
        fg_containing(&block[0], "/*"),
        fg_containing(&block[1], "still"),
        "a block comment continues onto the next line"
    );
}
```

Add this test in `src/spellcheck.rs`:

```rust
#[test]
fn kickass_spellcheck_reads_comments_not_mnemonics() {
    let highlighter = SyntaxHighlighter::new();
    let kick = "    lda #$02 // teh";
    let regions = checkable_regions(&highlighter, Language::KickAsm, &[kick]);
    let lda_at = kick.find("lda").unwrap();
    assert!(
        !regions[0]
            .iter()
            .any(|range| range.start <= lda_at && range.end >= lda_at + 3),
        "{:?}",
        regions[0]
    );
    let teh_at = kick.find("teh").unwrap();
    assert!(
        regions[0]
            .iter()
            .any(|range| range.start <= teh_at && range.end >= teh_at + 3),
        "{:?}",
        regions[0]
    );
}
```

- [ ] **Step 2: Run the tests to verify they fail**

```bash
"$CARGO" test --bin rust-edit kickass_grammar_colors kickass_spellcheck_reads -- --test-threads=8
```

Expected: FAIL on the stub grammar.

- [ ] **Step 3: Replace the KickAss grammar**

Write `assets/syntaxes/KickAss.sublime-syntax`. `importonce` is listed before `import`. Illegal opcodes are absent. Script keywords such as `function` are absent. Comments and strings are tried before mnemonics.

```yaml
%YAML 1.2
---
name: KickAss
file_extensions:
  - asm
scope: source.kickass
contexts:
  main:
    - match: '/\*'
      scope: punctuation.definition.comment.begin.kickass
      push:
        - meta_scope: comment.block.kickass
        - match: '\*/'
          scope: punctuation.definition.comment.end.kickass
          pop: true
    - match: '//'
      scope: punctuation.definition.comment.kickass
      push:
        - meta_scope: comment.line.double-slash.kickass
        - match: '$'
          pop: true
    - include: string
    - match: '^[ \t]*([A-Za-z_][A-Za-z0-9_]*)[ \t]*:'
      captures:
        1: entity.name.label.kickass
    - match: '\*\s*='
      scope: keyword.operator.kickass
    - match: '(?i)\.(importonce|byte|word|text|fill|const|var|label|macro|function|import|cpu|if|else|for|while|return)\b'
      scope: keyword.control.directive.kickass
    - match: '(#\$[0-9A-Fa-f]+|#%[01]+|#[0-9]+|\$[0-9A-Fa-f]+|%[01]+|(?<![A-Za-z0-9_])[0-9]+(?![A-Za-z0-9_]))'
      scope: constant.numeric.kickass
    - match: '(?i)(?<![A-Za-z0-9_])(?:ADC|AND|ASL|BCC|BCS|BEQ|BIT|BMI|BNE|BPL|BRK|BVC|BVS|CLC|CLD|CLI|CLV|CMP|CPX|CPY|DEC|DEX|DEY|EOR|INC|INX|INY|JMP|JSR|LDA|LDX|LDY|LSR|NOP|ORA|PHA|PHP|PLA|PLP|ROL|ROR|RTI|RTS|SBC|SEC|SED|SEI|STA|STX|STY|TAX|TAY|TSX|TXA|TXS|TYA)(?![A-Za-z0-9_])'
      scope: keyword.control.mnemonic.kickass

  string:
    - match: '"'
      scope: punctuation.definition.string.begin.kickass
      push:
        - meta_include_prototype: false
        - meta_scope: string.quoted.double.kickass
        - match: '"'
          scope: punctuation.definition.string.end.kickass
          pop: true
        - match: '$'
          pop: true
```

- [ ] **Step 4: Run the tests to verify they pass**

```bash
"$CARGO" test --bin rust-edit kickass_grammar_colors kickass_spellcheck_reads every_language_resolves -- --test-threads=8
```

Expected: PASS. A `//` inside quotes that matches the comment color means the string context is not winning. A second line of `/* */` that is plain text means the block push popped at the newline.

- [ ] **Step 5: Commit**

```bash
git add assets/syntaxes/KickAss.sublime-syntax src/syntax.rs src/spellcheck.rs
git commit -m "$(cat <<'EOF'
feat(syntax): highlight KickAssembler 6502

Colors // and block comments, official mnemonics, dot-directives,
* =, and hex, binary, and decimal numbers.
EOF
)"
```

---

### Task 6: Help, README, and agent notes

**Files:**
- Modify: `src/ui/popups/help.rs`
- Modify: `README.md`
- Modify: `AGENTS.md`
- Modify: `docs/Todo-List.md`

- [ ] **Step 1: Write the failing test**

Add this test in `src/ui/popups/help.rs` next to `language_rows_fit_the_narrow_help_body`:

```rust
#[test]
fn help_lists_basic_and_kickass() {
    let rows = languages_rows();
    assert!(rows.contains(&("BASIC", ".bas")));
    assert!(rows.contains(&("KickAss", ".asm")));
    let basic = rows.iter().position(|row| row.0 == "BASIC").unwrap();
    let batch = rows.iter().position(|row| row.0 == "Batch").unwrap();
    assert!(basic < batch);
    let kick = rows.iter().position(|row| row.0 == "KickAss").unwrap();
    let jsonc = rows.iter().position(|row| row.0 == "JSONC").unwrap();
    let latex = rows.iter().position(|row| row.0 == "LaTeX").unwrap();
    assert!(jsonc < kick && kick < latex);
}
```

- [ ] **Step 2: Run the test to verify it fails**

```bash
"$CARGO" test --bin rust-edit help_lists_basic_and_kickass -- --test-threads=8
```

Expected: FAIL. The rows are missing.

- [ ] **Step 3: Update the lists and the docs**

In `languages_rows`, insert `("BASIC", ".bas")` between the Bash row and the Batch row. Insert `("KickAss", ".asm")` between the JSONC row and the LaTeX row. Do not change the Ctrl+/ shortcut row.

In `README.md`, insert these table rows in the same places:

Match the existing column padding:

```markdown
| BASIC            | `.bas`                                                                 |
| KickAss          | `.asm`                                                                 |
```

`BASIC` goes between Bash and Batch. `KickAss` goes between JSONC and LaTeX.

In the Ctrl+/ bullet list, add KickAss to the `//` sentence, after JSONC. Add this bullet after the Batch `REM` bullet:

```markdown
- `REM` for BASIC, in any letter case, placed after a leading line number. `10 PRINT "HI"` becomes `10 REM PRINT "HI"`. A longer word such as `REMOTE` is not a comment
```

In `AGENTS.md`:

- Set **Last Updated** to October 10, 2026.
- In the Ctrl+/ paragraph, add KickAss to the `//` language list, and extend the `REM` sentence so it records Batch plus BASIC. BASIC inserts `REM` after a leading line number (`10 PRINT` becomes `10 REM PRINT`). `REMOTE` is not a comment. KickAss `/* */` is highlighted and is not what Ctrl+/ inserts.
- In the extra-syntaxes paragraph, record that `assets/syntaxes/BASIC.sublime-syntax` and `KickAss.sublime-syntax` are editor-written, `.bas` is Commodore/VS64 BASIC, `.asm` is KickAssembler, and `.s`, `.inc`, and `.a65` stay plain.
- Change the tree comment on `assets/syntaxes/` so it names BASIC and KickAss along with the grammars already listed.
- Add this checklist item under §7, after the Zig highlighting bullet:

```markdown
- [ ] A `.bas` file highlights `PRINT` and `REM`, and Ctrl+/ on `10 PRINT "HI"` becomes `10 REM PRINT "HI"`. A `.asm` file highlights `lda` and `//` comments. `.s` stays plain.
```

In `docs/Todo-List.md`, check off the feature line that starts `Add BASIC and Assembly as a supported programming language`.

- [ ] **Step 4: Run verification**

```bash
"$CARGO" fmt -- --check
"$CARGO" clippy --all-targets -- -D warnings
"$CARGO" test --bin rust-edit help_lists_basic_and_kickass language_rows_fit -- --test-threads=8
"$CARGO" test --bin rust-edit
```

Expected: fmt clean, clippy clean, full suite PASS. One known local failure is allowed: `project_picker_enter_opens_and_delete_removes_one_recent` when `~/.config/rust-edit/config.toml` already lists this repo. Any other failure is a real regression.

- [ ] **Step 5: Commit**

```bash
git add src/ui/popups/help.rs README.md AGENTS.md docs/Todo-List.md
git commit -m "$(cat <<'EOF'
docs: list BASIC and KickAss in help and the README

Ctrl+/ for BASIC is REM after a line number. KickAss is //. The
C64 language item on the todo list is done.
EOF
)"
```

---

## Spec coverage

- Detection of `.bas` / `.asm`, and the plain extensions, is Task 1.
- Status-bar labels and syntect names are Task 1.
- BASIC and KickAss highlighting, including strings, comments, `{CLR}`, and block comments, are Tasks 4 and 5.
- Spellcheck with no new `spell_kind` arm is Tasks 4 and 5.
- `REM` after a line number, glued `10REM`, trailing `REM`, and the Batch regression are Task 2.
- Ctrl+/ dispatch is Task 3. KickAss `//` uses the existing toggle.
- Format Document builtin-only is Task 1.
- Help, README, AGENTS.md, and the todo check-off are Task 6.
- Symbol lists, external formatters, `.s` / `.inc` / `.a65`, `.prg` decoding, Simon's BASIC, illegal opcodes, KickAss script keywords, and colon-indent are not tasks.

## Out of scope

Do not add a symbol scanner, a formatter command, or a grammar for any assembler other than KickAss. Do not change `newline_with_indent`.
