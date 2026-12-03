# C64 BASIC Tools Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add Renumber Lines and Compile to PRG for an open `.bas` file, plus `rust-edit --bas2prg`, and let Idun help scroll so those tools are documented there.

**Architecture:** `src/basic.rs` compiles and renumbers. The dialog and the command both call it. Tokens match VS64 2.6.2 with crunch off. Compile numbers every emitted line `step`, `2*step`, `3*step`, default 10, and strips `REM` only when asked. The hex table in the spec is the byte oracle for step 10 with `REM` kept. Idun help already scrolls; this drops the one-page cap and pages with Ctrl+T and Ctrl+D while help is open.

**Tech Stack:** Rust edition 2021, Ratatui 0.30, Crossterm 0.29. No new crate.

**Spec:** `docs/superpowers/specs/2026-12-03-c64-basic-tools-design.md`

## Global Constraints

- No new crate.
- No crunch, no Tuned Simon's BASIC, no source map, no decompile, no keyword abbreviations, no renumber command, no SEQ writer, no "run this PRG" action.
- `MENU_BLOCK_COLS` stays 34.
- The two Tools rows appear only when the active buffer's language is `Language::Basic`. No chord.
- Renumber's default field text is `10`. Legal steps are 1 through 63999. First new line number is the step.
- Compile numbers emitted lines `step`, `2*step`, `3*step`. A source line number is only the old number a jump maps from. Labels follow the spec. The load address is `$0801`. Default step is 10. `strip_rem` defaults off.
- Strip REM removes a `REM` in any ASCII case outside quotes and outside `DATA`, plus the rest of that line and the colon that introduced it. `REMEMBER` stays. A line that was only a `REM` is still emitted, with no statement bytes.
- `--version` and `-V` still win. `--` still ends flags.
- The command prints `wrote <path>` on stdout and exits 0. A compile or write failure prints `BasicError`'s display on stderr and exits 1. A bad invocation prints `rust-edit --bas2prg [-o output.prg] [--step N] [--strip-rem] file.bas` on stderr and exits 2.
- Idun help may be longer than one screen. Up and Down scroll one row. Ctrl+T and Ctrl+D page the help while it is the focused popup. The footer is `Esc closes. Up/Down scroll.`
- Idun help gains no tab strip. Desktop help gains a BASIC group after Go to Line.
- A row of Idun help is at most 77 columns. A desktop shortcut row fits the 58-column body.
- If `cargo` fails with `unknown proxy name: 'zcode'`, use `$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo`.

---

## File structure

- Create: `src/basic.rs` — `BasicError`, `compile`, `renumber`, `prg_path`, token table, brace table.
- Create: `src/ui/popups/basic_tool.rs` — dialog state, rects, paint, hit test.
- Modify: `src/main.rs` — `mod basic`, startup enum, command path, menu flag, dialog keys and paint.
- Modify: `src/app.rs` — `PopupFocus::BasicTool`, open/submit/cancel, `popup_focus`.
- Modify: `src/ui/header.rs` — `basic: bool` on the Tools menu helpers.
- Modify: `src/ui/popups/mod.rs` — `pub mod basic_tool`.
- Modify: `src/ui/popups/help.rs` — desktop group, Idun rows, footer, one-page test.
- Modify: `README.md`, `AGENTS.md`, `docs/Todo-List.md`.

---

### Task 1: Compiler

**Files:**
- Create: `src/basic.rs`
- Modify: `src/main.rs` (add `mod basic;` next to `mod app;`)
- Test: `src/basic.rs` (`mod tests`)

**Interfaces:**
- Consumes: nothing from later tasks
- Produces:
  - `pub struct BasicError { pub file: String, pub line: Option<usize>, pub message: String }`
  - `impl std::fmt::Display for BasicError`. A non-empty file displays as `name:line: message`, or `name: message` when `line` is `None`. An empty file displays as `Line 4: message`, or the message alone when `line` is `None`.
  - `pub fn compile(source: &str, name: &str, read: &dyn Fn(&std::path::Path) -> Result<String, String>, step: u32, strip_rem: bool) -> Result<Vec<u8>, BasicError>`
  - `pub fn prg_path(source: &std::path::Path) -> std::path::PathBuf` (used by Task 4; implement it here)

`read` is called with a candidate path. Include resolution and the byte rules are the spec's Compile section and both appendices. Push the main file's path on the include stack before the first line, and push each included path before reading it. A path already on the stack is `include cycle` and does not call `read` again. A source line that is blank is not emitted. A line that was only a `REM` and was stripped is emitted with its new number and no statement bytes. A character other than ASCII, U+2191, and U+00A3 is `bad character`.

- [ ] **Step 1: Write the failing test**

Create `src/basic.rs` with the types above returning `Err` for every compile, and `prg_path` returning an empty path. Add `mod basic;` in `src/main.rs`. Put this test module in `src/basic.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn hex(src: &str) -> String {
        compile(src, "t.bas", &|_| Err("no include".into()), 10, false)
            .unwrap()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn compile_matches_vs64_bytes() {
        let cases = [
            ("10 PRINT \"HI\"\n", "01080c080a00992022484922000000"),
            ("10 ?\"HI\"\n", "01080b080a009922484922000000"),
            ("10 PRINT \"{clr}HI\"\n", "01080d080a0099202293484922000000"),
            ("10 PRINT \"{$93}\"\n", "01080b080a009920229322000000"),
            ("10 PRINT \"{2 right}X\"\n", "01080d080a009920221d1d5822000000"),
            ("10 PRINT \"{nope}\"\n", "01080b080a009920223f22000000"),
            ("10 print \"Ab\"\n", "01080c080a00992022414222000000"),
            ("#lowercase\n10 print \"Ab\"\n", "01080c080a00992022614222000000"),
            ("10 PRINT 'Ab'\n", "01080c080a00992022416222000000"),
            (
                "label1:\n    A$=\"HELLO\"\n    PRINT A$\n    GOTO label1\n",
                "010810080a004124b22248454c4c4f220019081400992041240022081e0089203130000000",
            ),
            (
                "10 A=1\nPRINT A\n50 B=2\n",
                "010809080a0041b23100110814009920410019081e0042b232000000",
            ),
            ("PRINT:\n", "010807080a0099000000"),
            (
                "10 PRINT \"HI\": REM note\n",
                "010814080a009920224849223a208f204e4f5445000000",
            ),
            (
                "PRINT \"X\"\ntrailing:\n",
                "01080b080a00992022582200110814008f000000",
            ),
            ("10 DATA 1,-2,REM\n", "01080e080a008320312c2d322c8f000000"),
            ("10 GOTO 20\n20 END\n", "01080a080a0089203230001008140080000000"),
            (
                "10 IF A THEN 20\n20 END\n",
                "01080e080a008b204120a7203230001408140080000000",
            ),
            (
                "10 GO TO 20\n20 END\n",
                "01080c080a00cb20a4203230001208140080000000",
            ),
            (
                "10 GO SUB 20\n20 RETURN\n",
                "01080c080a00cb208d20323000120814008e000000",
            ),
            (
                "10 ON A GOTO 20,30\n20 END\n30 END\n",
                "010811080a0091204120892032302c3330001708140080001d081e0080000000",
            ),
            (
                "10 IF K$=\"\" GOTO MENU\nMENU: END\n",
                "010812080a008b204b24b222222089203230001808140080000000",
            ),
            ("10 IF A THEN B=1\n", "01080f080a008b204120a72042b231000000"),
            (
                "10 IF A THEN10\n10 END\n",
                "01080d080a008b204120a73130001308140080000000",
            ),
            (
                "SETUP:\nPRINT \"A\"\nGOSUB SETUP\n",
                "01080b080a00992022412200140814008d203130000000",
            ),
            (
                "MENUCURS: POKE 1,2\nGOTO MENUCURS\n",
                "01080b080a009720312c32001408140089203130000000",
            ),
            (
                "start:\nEND\nGO TO start\n",
                "010807080a00800012081400cb20a4203130000000",
            ),
            ("; comment\n10 END\n", "010807080a0080000000"),
            ("#not a thing\n10 END\n", "010807080a0080000000"),
            ("PRINT1:\nGOTO PRINT1\n", "01080a080a0089203130000000"),
            ("\n\n", "01080000"),
            ("10 PRINT PI\n", "010809080a009920ff000000"),
            ("10 RUN 20\n20 END\n", "01080a080a008a203230001008140080000000"),
            ("10 TAB(4)\n", "010809080a00a33429000000"),
            ("10 PRINT SPC(2)\n", "01080b080a009920a63229000000"),
            (
                "10 IF A<=B THEN 20\n20 END\n",
                "010811080a008b2041b3b24220a7203230001708140080000000",
            ),
            ("0 REM\n", "010807080a008f000000"),
            ("10 PRINT\n10 END\n", "010807080a0099000d08140080000000"),
        ];
        for (src, expect) in cases {
            assert_eq!(hex(src), expect, "{src}");
        }
    }

    #[test]
    fn undefined_label_names_the_label() {
        let err = compile("GOTO missing\n", "t.bas", &|_| Err("no".into()), 10, false).unwrap_err();
        assert!(err.to_string().contains("undefined label 'missing'"), "{err}");
        let err = compile("A:\nPRINT \"Z\"\nGOTO A\n", "t.bas", &|_| Err("no".into()), 10, false).unwrap_err();
        assert!(err.to_string().contains("undefined label 'A'"), "{err}");
        let err = compile("10 GOTO 99\n", "t.bas", &|_| Err("no".into()), 10, false).unwrap_err();
        assert!(err.to_string().contains("no line 99"), "{err}");
    }

    #[test]
    fn strip_rem_drops_comments_and_keeps_the_line() {
        let read = |_: &std::path::Path| Err("no".into());
        let hex = |src: &str| {
            compile(src, "t.bas", &read, 10, true)
                .unwrap()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        };
        assert_eq!(hex("10 PRINT \"HI\": REM note\n"), "01080c080a00992022484922000000");
        assert_eq!(hex("10 REM note\n"), "010806080a00000000");
        assert_eq!(hex("10 rem note\n"), "010806080a00000000");
        assert_eq!(hex("10 PRINT \"REM\"\n"), "01080d080a0099202252454d22000000");
        assert_eq!(hex("10 DATA REM\n"), "010809080a0083208f000000");
    }

    #[test]
    fn include_compiles_in_place_and_a_cycle_fails() {
        let read = |path: &Path| -> Result<String, String> {
            if path.ends_with("inc.bas") {
                Ok("PRINT \"IN\"\n".into())
            } else {
                Err("missing".into())
            }
        };
        let bytes = compile("#include \"inc.bas\"\nPRINT \"OUT\"\n", "main.bas", &read, 10, false).unwrap();
        let got: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            got,
            "01080c080a00992022494e2200180814009920224f555422000000"
        );

        let cycle = |path: &Path| -> Result<String, String> {
            if path.ends_with("loop.bas") {
                Ok("#include \"loop.bas\"\n".into())
            } else {
                Err("missing".into())
            }
        };
        let err = compile("#include \"loop.bas\"\n", "loop.bas", &cycle, 10, false).unwrap_err();
        assert!(err.to_string().contains("include cycle"), "{err}");
    }

    #[test]
    fn prg_path_swaps_a_bas_extension() {
        assert_eq!(prg_path(Path::new("src/main.bas")), PathBuf::from("src/main.prg"));
        assert_eq!(prg_path(Path::new("MAIN.BAS")), PathBuf::from("MAIN.prg"));
        assert_eq!(prg_path(Path::new("untitled")), PathBuf::from("untitled.prg"));
        assert_eq!(
            prg_path(Path::new("foo.bas.bak")),
            PathBuf::from("foo.bas.bak.prg")
        );
    }
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib basic::tests::compile_matches_vs64_bytes -- --test-threads=8`

Expected: FAIL. `compile` returns an error, so `unwrap` panics, or the hex differs.

- [ ] **Step 3: Implement the compiler**

Copy Appendix A into `const TOKENS: &[(&str, u8)]` in that order. Copy Appendix B into `const BRACES: &[(&str, u8)]`. Sort a keyword search longest-first, and for equal length keep Appendix A order.

`compile` splits on `\n` and strips a trailing `\r`. It runs the spec's label pass first. Emitted lines are numbered `step`, `2*step`, `3*step`. Old source numbers and labels map to those new numbers. `strip_rem` removes `REM` comments before tokenization, as the spec describes. A line that was only a `REM` is still emitted with no statement bytes. Then the second pass emits bytes. Store a space only when the line already has a byte and the previous byte was not `$20`. Drop a tab outside a string. Drop trailing `$3A` bytes. Case-flip letters as the spec describes before `petscii()`. U+2191 becomes `$1E` and U+00A3 becomes `$5C`.

`petscii` for the default set subtracts 32 from `a`–`z`. The lowercase set adds 32 to `A`–`Z` and subtracts 32 from `a`–`z`.

Jump handling after `$89`, `$8D`, `$CB`, and `$A7` follows the spec, including `GO TO`, `GO SUB`, `THEN` assignment, and comma lists. `?` emits `$99`.

Links are little-endian absolute addresses from `$0801`. Finish with `00 00`. A next link above `$FFFF` is `program too big`.

`prg_path` replaces a final extension of `bas` in any ASCII case with `prg`. Any other file name gains `.prg`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --lib basic:: -- --test-threads=8`

Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/basic.rs src/main.rs
git commit -m "$(cat <<'EOF'
feat(basic): compile a .bas file to a C64 PRG

EOF
)"
```

---

### Task 2: Renumber

**Files:**
- Modify: `src/basic.rs`
- Test: `src/basic.rs` (`mod tests`)

**Interfaces:**
- Consumes: `BasicError` from Task 1
- Produces: `pub fn renumber(source: &str, step: u32) -> Result<String, BasicError>`

The file name on these errors is empty, so the display is `Line 4: no line 99` or, with no line, the message alone. Messages are the spec's lowercase list: `no line numbers`, `duplicate line 10`, `line number too big`, `no line 99`, `step must be 1 to 63999`. `no line 99` carries the 1-based source line.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn renumber_rewrites_numbers_and_jumps() {
    let cases = [
        ("10 PRINT\n20 GOTO 10\n", 5, "5 PRINT\n10 GOTO 5\n"),
        ("30 GOTO 10\n10 END\n", 10, "10 GOTO 20\n20 END\n"),
        ("10PRINT \"HI\"\n", 20, "20PRINT \"HI\"\n"),
        ("10 PRINT \"GOTO 10\"\n", 20, "20 PRINT \"GOTO 10\"\n"),
        ("10 REM GOTO 10\n", 20, "20 REM GOTO 10\n"),
        ("10 DATA 10\n", 20, "20 DATA 10\n"),
        ("10 END\nMENU:\nGOTO 10\n", 10, "10 END\nMENU:\nGOTO 10\n"),
        ("10 END\nMENU: GOTO 10\n", 20, "20 END\nMENU: GOTO 20\n"),
        ("10 END\n20 RUN 10\n", 5, "5 END\n10 RUN 5\n"),
        (
            "10 END\n20 IF A THEN 10 ELSE 10\n",
            5,
            "5 END\n10 IF A THEN 5 ELSE 5\n",
        ),
    ];
    for (src, step, expect) in cases {
        assert_eq!(renumber(src, step).unwrap(), expect, "{src}");
    }
    assert!(renumber("MENU:\nPRINT \"A\"\n", 10)
        .unwrap_err()
        .to_string()
        .contains("no line numbers"));
    assert!(renumber("10 GOTO 99\n", 10)
        .unwrap_err()
        .to_string()
        .contains("no line 99"));
    assert!(renumber("10 PRINT\n10 END\n", 10)
        .unwrap_err()
        .to_string()
        .contains("duplicate line 10"));
    assert!(renumber("10 END\n", 0)
        .unwrap_err()
        .to_string()
        .contains("step must be 1 to 63999"));
    assert!(renumber("10 END\n", 64000)
        .unwrap_err()
        .to_string()
        .contains("step must be 1 to 63999"));
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib basic::tests::renumber_rewrites_numbers_and_jumps -- --test-threads=8`

Expected: FAIL with `renumber` not defined.

- [ ] **Step 3: Implement `renumber`**

Split on `\n` and drop a trailing `\r` per line. Remember whether the source ended with `\n` and join the result the same way.

Reject `step == 0` or `step > 63999`. Collect numbered lines in order. A line is numbered when, after whitespace, it starts with a decimal integer of at most 63999. Zero numbered lines is `no line numbers`. A repeated integer is `duplicate line N`. Assign `step`, `step * 2`, … as `u32`. A product above 63999 is `line number too big`. Build `HashMap<u32, u32>` from the old number to the new one.

Rewrite each line that does not start, after whitespace, with `#` or `;`. Replace the leading number's digits when the line is numbered. Scan the rest with the compiler's quote, `REM`, and `DATA` rules. After `GOTO`, `GOSUB`, `THEN`, `GO TO`, `GO SUB`, `RUN`, or `ELSE`, a digit run is an operand. A comma keeps the operand scan open. An operand in the map is replaced with the decimal new number. An operand missing from the map is `no line N` with that source line's 1-based index. Do this on a copy. Return the new string only after every line succeeds.

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test --lib basic::tests::renumber_rewrites_numbers_and_jumps -- --test-threads=8`

Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/basic.rs
git commit -m "$(cat <<'EOF'
feat(basic): renumber a numbered BASIC source

EOF
)"
```

---

### Task 3: Command line

**Files:**
- Modify: `src/main.rs` (`Startup`, `startup_from_args`, `main`)
- Test: `src/main.rs` (the existing startup tests)

**Interfaces:**
- Consumes: `basic::compile`, `basic::prg_path`, `BasicError`
- Produces: `Startup::Bas2Prg { input: String, output: Option<String>, step: u32, strip_rem: bool }` and `Startup::Bas2PrgUsage`

- [ ] **Step 1: Write the failing test**

Add next to `version_flags_are_not_filenames`:

```rust
#[test]
fn bas2prg_parses_an_input_and_an_output() {
    assert_eq!(
        startup_from_args(["--bas2prg", "a.bas"]),
        Startup::Bas2Prg {
            input: "a.bas".into(),
            output: None,
            step: 10,
            strip_rem: false,
        }
    );
    assert_eq!(
        startup_from_args(["--bas2prg", "-o", "b.prg", "--step", "5", "--strip-rem", "a.bas"]),
        Startup::Bas2Prg {
            input: "a.bas".into(),
            output: Some("b.prg".into()),
            step: 5,
            strip_rem: true,
        }
    );
    assert_eq!(
        startup_from_args(["src/main.bas", "--bas2prg"]),
        Startup::Bas2Prg {
            input: "src/main.bas".into(),
            output: None,
            step: 10,
            strip_rem: false,
        }
    );
}

#[test]
fn version_still_wins_and_a_double_dash_keeps_the_name() {
    assert_eq!(
        startup_from_args(["--bas2prg", "a.bas", "--version"]),
        Startup::Version
    );
    assert_eq!(
        startup_from_args(["--", "--bas2prg"]),
        Startup::Run {
            files: vec!["--bas2prg".into()],
            idun: None,
        }
    );
    assert_eq!(startup_from_args(["--bas2prg"]), Startup::Bas2PrgUsage);
    assert_eq!(
        startup_from_args(["--bas2prg", "a.bas", "b.bas"]),
        Startup::Bas2PrgUsage
    );
    assert_eq!(
        startup_from_args(["--bas2prg", "--idun", "a.bas"]),
        Startup::Bas2PrgUsage
    );
    assert_eq!(
        startup_from_args(["--bas2prg", "-o"]),
        Startup::Bas2PrgUsage
    );
    assert_eq!(
        startup_from_args(["--bas2prg", "--step", "a.bas"]),
        Startup::Bas2PrgUsage
    );
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --bin rust-edit bas2prg_parses_an_input_and_an_output -- --test-threads=8`

Expected: FAIL. `Startup` has no `Bas2Prg` variant.

- [ ] **Step 3: Parse and run the command**

Extend `Startup`:

```rust
Bas2Prg {
    input: String,
    output: Option<String>,
},
Bas2PrgUsage,
```

In `startup_from_args`, a `--bas2prg` before `--` sets a flag and is not a filename. While the flag is set, `-o` and `--output` take the next argument as `output`. `--step` takes the next argument. It must be all ASCII digits and parse as a `u32`, or the result is `Bas2PrgUsage`. `--strip-rem` sets `strip_rem`. The default step is 10 and the default `strip_rem` is false. `--idun`, `--no-idun`, a second input, a missing input, or `-o` or `--step` with no value returns `Bas2PrgUsage`. `--version` and `-V` still return `Version` immediately. With the flag clear, behavior is unchanged. A step of 0 or past 63999 is not a usage error. `compile` returns it and the command exits 1.

In `main`, before raw mode:

```rust
Startup::Bas2PrgUsage => {
    eprintln!("rust-edit --bas2prg [-o output.prg] [--step N] [--strip-rem] file.bas");
    std::process::exit(2);
}
Startup::Bas2Prg { input, output, step, strip_rem } => {
    let text = match std::fs::read_to_string(&input) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("{input}: {err}");
            std::process::exit(1);
        }
    };
    let read = |path: &std::path::Path| {
        std::fs::read_to_string(path).map_err(|err| err.to_string())
    };
    let bytes = match basic::compile(&text, &input, &read, step, strip_rem) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    };
    let out = output
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| basic::prg_path(std::path::Path::new(&input)));
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(err) = std::fs::create_dir_all(parent) {
                eprintln!("{}: {err}", out.display());
                std::process::exit(1);
            }
        }
    }
    if let Err(err) = std::fs::write(&out, bytes) {
        eprintln!("{}: {err}", out.display());
        std::process::exit(1);
    }
    println!("wrote {}", out.display());
    return Ok(());
}
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --bin rust-edit bas2prg -- --test-threads=8`

Expected: PASS, including the existing version and `--` tests.

- [ ] **Step 5: Commit**

```bash
git add src/main.rs
git commit -m "$(cat <<'EOF'
feat(basic): compile a .bas file from the command line

EOF
)"
```

---

### Task 4: Dialog and Tools menu

**Files:**
- Create: `src/ui/popups/basic_tool.rs`
- Modify: `src/ui/popups/mod.rs`
- Modify: `src/ui/header.rs`
- Modify: `src/app.rs`
- Modify: `src/main.rs`
- Test: `src/ui/header.rs`, `src/app.rs`, `src/ui/popups/basic_tool.rs`

**Interfaces:**
- Consumes: `basic::renumber`, `basic::compile`, `basic::prg_path`, `Buffer::replace_document`
- Produces:
  - `pub enum BasicToolKind { Renumber, Compile }`
  - `pub enum BasicToolFocus { File, Step, Strip, Primary, Cancel }`
  - `pub struct BasicToolState { pub kind: BasicToolKind, pub file: String, pub file_caret: usize, pub step: String, pub step_caret: usize, pub strip_rem: bool, pub focus: BasicToolFocus, pub notice: String }`
  - `pub fn basic_tool_rect(area: Rect, idun: bool) -> Rect`
  - `pub fn basic_tool_button_ranges(width: u16) -> [(usize, usize); 2]` (primary, then Cancel, columns inside the popup)
  - `App::open_basic_tool(&mut self, kind: BasicToolKind)`
  - `App::basic_tool_submit(&mut self)`
  - `App::close_basic_tool(&mut self)`

- [ ] **Step 1: Write the failing tests**

In `src/ui/header.rs`, change the Tools length assertion from 12 to 14 only when `basic` is true, and add:

```rust
#[test]
fn tools_menu_appends_basic_items_for_a_bas_file() {
    let plain = tools_menu_items(false, false);
    let basic = tools_menu_items(false, true);
    assert_eq!(plain.len(), 12);
    assert_eq!(basic.len(), plain.len() + 2);
    assert_eq!(basic[basic.len() - 2], "Renumber Lines...");
    assert_eq!(basic[basic.len() - 1], "Compile to PRG...");
    assert!(!plain.iter().any(|item| item.starts_with("Renumber")));
}
```

In `src/app.rs`:

```rust
#[test]
fn renumber_dialog_rewrites_the_bas_buffer_as_one_undo() {
    let mut app = App::new(&[], false);
    app.buffers[0].rope = ropey::Rope::from_str("10 PRINT\n20 GOTO 10\n");
    app.buffers[0].language = crate::buffer::Language::Basic;
    app.open_basic_tool(crate::ui::popups::basic_tool::BasicToolKind::Renumber);
    app.basic_tool.as_mut().unwrap().step = "5".into();
    app.basic_tool_submit();
    assert!(app.basic_tool.is_none());
    assert_eq!(app.active_buffer().text(), "5 PRINT\n10 GOTO 5\n");
    assert!(app.active_buffer().is_modified);
    app.undo();
    assert_eq!(app.active_buffer().text(), "10 PRINT\n20 GOTO 10\n");
}

#[test]
fn renumber_keeps_the_dialog_when_the_step_is_empty() {
    let mut app = App::new(&[], false);
    app.buffers[0].language = crate::buffer::Language::Basic;
    app.open_basic_tool(crate::ui::popups::basic_tool::BasicToolKind::Renumber);
    app.basic_tool.as_mut().unwrap().step.clear();
    app.basic_tool_submit();
    let notice = app.basic_tool.as_ref().unwrap().notice.clone();
    assert!(notice.contains("Step must be 1 to 63999"), "{notice}");
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib tools_menu_appends_basic_items_for_a_bas_file -- --test-threads=8`

Expected: FAIL. `tools_menu_items` does not take `basic`.

- [ ] **Step 3: Wire the menu and the dialog**

Add `basic: bool` as the last argument of `tools_menu_items`, `menu_items`, `menu_len`, `dropdown_rect`, and `render_dropdown`. File, Edit, and Settings ignore it. Tools appends the two labels when it is true. Update every call in `src/ui/header.rs` and `src/main.rs` to pass `app.active_buffer().language == Language::Basic` from `main.rs`, and `false` from header tests that are not the new one. The Tools dropdown height test that expects 14 stays on `basic == false`. Add a case with `basic == true` on an 80×24 rect whose height is 16.

`PopupFocus::BasicTool` is checked in `popup_focus` after `WordCount`. `open_basic_tool` returns immediately when `popup_is_open` is true, closes the menu, and stores:

- Renumber: `step` is `"10"`, `step_caret` is 2, focus is `Step`. `strip_rem` is false.
- Compile: `file` is `prg_path` of the buffer path, or `untitled.prg` when the path is `None`, caret at the end of `file`. `step` is `"10"`. `strip_rem` is false. Focus is `File`.

`basic_tool_submit` on Cancel's focus is `close_basic_tool`. Parse `step` as a `u32` in 1..=63999 for either kind. Failure sets `notice` to `Step must be 1 to 63999`. On Renumber, success calls `basic::renumber`. `Err` sets `notice` to the error display. `Ok` calls `replace_document`, sets `format_status` to `Some("Renumbered".into())`, and closes. On Compile, `basic::compile` of `active_buffer().text()` takes that step and `strip_rem`, with a disk `read_to_string` callback. `Err` sets `notice`. `Ok` creates the parent directory, writes the bytes, sets `format_status` to `Wrote {file_name}`, and closes. A write error sets `notice` to the io error and leaves the dialog up. The buffer text is not changed.

Paint from `ui()` in `src/main.rs` when `popup_focus` is `BasicTool`, using the current theme. The renumber rect is 62 by 9. The compile rect is 62 by 11. Both are centered and clamped to the terminal. Idun rect is the terminal, with `idun::ASCII_BORDER` and `>` on the focused button via `idun_button_line`. When focus is `Strip`, `>` marks the selected word. The fields use `text_field::field_spans`. The step field is 5 columns. The path field uses `text_field::field_scroll` so the caret stays inside the brackets. Compile paints `Strip REM  [ Yes ] [ No ]` with the selected word in the accent. A notice wider than the inner width drops characters from the left until it fits and is then prefixed with `…`.

Keys, while this popup is focused and no menu is open: the field edits described in the spec. Tab and Shift+Tab cycle File, Step, Strip, Compile, and Cancel on a compile dialog, and Step, Renumber, and Cancel on a renumber dialog. On Strip, Left, Right, and Space switch `strip_rem`. Enter submits from a text field, from Strip, or from the primary button, and cancels from Cancel. Esc closes. On Idun, Left, Right, Up, and Down cycle focus once a button is focused. Digits and Backspace reach the focused text field while a menu is also open, matching the other text fields. A paste follows the spec.

Mouse: left down uses `basic_tool_button_ranges` and a field hit from the same module. A click outside calls `close_basic_tool`. Button hover uses the shared button hover path the confirm dialog uses.

Dispatch in the menu arm matches `Renumber Lines` and `Compile to PRG` and calls `open_basic_tool`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --lib tools_menu_appends_basic_items -- --test-threads=8 && cargo test --lib renumber_dialog_rewrites_the_bas_buffer -- --test-threads=8 && cargo test --lib renumber_keeps_the_dialog_when_the_step_is_empty -- --test-threads=8`

Expected: PASS. Existing menu length tests still pass.

- [ ] **Step 5: Commit**

```bash
git add src/ui/popups/basic_tool.rs src/ui/popups/mod.rs src/ui/header.rs src/app.rs src/main.rs
git commit -m "$(cat <<'EOF'
feat(basic): renumber and compile from the Tools menu

EOF
)"
```

---

### Task 5: Help, README, and the todo line

**Files:**
- Modify: `src/ui/popups/help.rs`
- Modify: `src/main.rs` (`idun_ctrl`)
- Modify: `README.md`
- Modify: `AGENTS.md`
- Modify: `docs/Todo-List.md`
- Test: `src/ui/popups/help.rs`, `src/main.rs`

**Interfaces:**
- Consumes: `apply_help_scroll`, `PopupFocus::Help`, `idun::Chord::PageUp`, `idun::Chord::PageDown`
- Produces: no new public API

- [ ] **Step 1: Write the failing test**

Rename `idun_help_is_one_commodore_page` to `idun_help_scrolls_past_one_page`. Keep the ASCII and key-order checks, and extend the key list with `Renumber Lines`, `Compile to PRG`, and `--bas2prg` after `Save As, lists, spelling`. Drop the assertion that the bar is hidden. Then:

```rust
let popup = help_rect(Rect::new(0, 0, 80, 24), true);
assert!(help_overflow_bar(HelpTab::Shortcuts, popup, 0, true).overflowing());
assert_eq!(clamp_help_scroll(u16::MAX, HelpTab::Shortcuts, popup, true), 3);
for (key, desc) in idun_help_rows() {
    let pad = 28usize.saturating_sub(key.chars().count());
    let width = 2 + key.chars().count() + pad + 2 + desc.chars().count();
    assert!(width <= 77, "{key} / {desc} is {width} columns");
}
```

Add this test in `src/ui/popups/help.rs` next to the other shortcut tests. It uses the existing private `shortcuts_text()` helper:

```rust
#[test]
fn desktop_help_lists_the_basic_tools() {
    let text = shortcuts_text();
    assert!(text.contains("Renumber Lines"), "{text}");
    assert!(text.contains("Compile to PRG"), "{text}");
    assert!(text.contains("Step 10, asks about REM"), "{text}");
    assert!(text.contains("Compile a file and exit"), "{text}");
}
```

Add in `src/main.rs` tests:

```rust
#[test]
fn idun_ctrl_t_pages_help_and_leaves_the_caret() {
    let mut app = App::new(&[], true);
    app.buffers[0].rope = ropey::Rope::from_str(&"line\n".repeat(40));
    app.show_help = true;
    assert!(idun_ctrl(&mut app, KeyCode::Char('d')));
    assert_eq!(app.help_content_scroll.0, 3);
    assert_eq!(app.active_buffer().cursor, 0);
    app.show_help = false;
    app.help_content_scroll = (0, 0);
    assert!(idun_ctrl(&mut app, KeyCode::Char('d')));
    assert_eq!(app.help_content_scroll.0, 0);
    assert!(app.active_buffer().cursor > 0);
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib idun_help_scrolls_past_one_page -- --test-threads=8`

Expected: FAIL. The new keys are missing, and the bar is not overflowing.

- [ ] **Step 3: Document the tools and let Idun help scroll**

Insert the BASIC group from the spec into `shortcuts_rows` immediately after the Go to Line group.

Insert the three Idun rows from the spec after `Save As, lists, spelling`. Change the Idun footer in `render` to `Esc closes. Up/Down scroll.`

In `idun_ctrl`, handle page chords before the editor page:

```rust
Chord::PageUp | Chord::PageDown if app.popup_focus() == Some(PopupFocus::Help) => {
    let vis = popups::help::help_body_area(
        popups::help::help_rect(term_area(), true),
        true,
    )
    .height as i32;
    let delta = if ch == Chord::PageUp { -vis } else { vis };
    apply_help_scroll(app, delta);
}
```

Leave the existing `editor_page` arms for when help is not the focused popup.

README, under the Tools bullets in Menus: when the active file is `.bas`, Tools shows **Renumber Lines** and **Compile to PRG**. Renumber asks for a step, filled in as 10. Compile asks for a path, a step filled in as 10, and whether to strip `REM`. The source stays as it is. `rust-edit --bas2prg file.bas` compiles with step 10 and keeps comments. `--step` and `--strip-rem` change that. `-o` sets the output path.

README, Idun section: Help is Ctrl+G. Up and Down scroll it. Ctrl+T and Ctrl+D page it.

AGENTS.md, in the BASIC comment paragraph: Renumber Lines and Compile to PRG are on Tools for a `.bas` buffer. Compile asks for a step, default 10, and whether to strip `REM`. The library is `src/basic.rs`. `--bas2prg` compiles and exits before raw mode. `--step` and `--strip-rem` match the dialog. Tokens follow VS64 2.6.2 with crunch off. Output lines are numbered by the step. Idun help scrolls; Ctrl+T and Ctrl+D page it while that popup is focused.

`docs/Todo-List.md`: check the open BASIC-tools item.

- [ ] **Step 4: Run the tests and the full check**

Run: `cargo test --lib idun_help_scrolls_past_one_page -- --test-threads=8 && cargo test --bin rust-edit idun_ctrl_t_pages_help_and_leaves_the_caret -- --test-threads=8 && cargo fmt -- --check && cargo clippy --all-targets -- -D warnings && cargo test -- --test-threads=8`

Expected: PASS. Clippy reports no warnings.

- [ ] **Step 5: Commit**

```bash
git add src/ui/popups/help.rs src/main.rs README.md AGENTS.md docs/Todo-List.md
git commit -m "$(cat <<'EOF'
feat(help): let Idun help scroll and list the BASIC tools

EOF
)"
```

---

## Self-review

Spec coverage:

- Menu rows and the `basic` flag are Task 4.
- The shared dialog, undo, and status notices are Task 4.
- Compile bytes, labels, includes, and `prg_path` are Task 1.
- Renumber is Task 2.
- The command, exit codes, and `--version` / `--` interaction are Task 3.
- Desktop help, Idun rows, the footer, and Ctrl+T / Ctrl+D are Task 5.
- README, AGENTS.md, and the todo checkbox are Task 5.
- Crunch, TSB, abbreviations, and a renumber command are Global Constraints.

Placeholder scan: no TBD, no "handle edge cases", no "similar to Task N".

Type consistency: `compile`, `renumber`, `prg_path`, `BasicError`, `BasicToolKind`, `Startup::Bas2Prg`, and `Startup::Bas2PrgUsage` use the same names in every task.
