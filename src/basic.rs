//! C64 BASIC compiler.
//!
//! Tokens follow the V2 table. Lines are numbered by the step. The binary
//! does not call this yet; renumber, the command line, and the dialog do.

#![allow(dead_code)] // wired up by the renumber, CLI, and dialog tasks

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

pub struct BasicError {
    pub file: String,
    pub line: Option<usize>,
    pub message: String,
}

impl std::fmt::Display for BasicError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.file.is_empty(), self.line) {
            (false, Some(line)) => write!(f, "{}:{line}: {}", self.file, self.message),
            (false, None) => write!(f, "{}: {}", self.file, self.message),
            (true, Some(line)) => write!(f, "Line {line}: {}", self.message),
            (true, None) => write!(f, "{}", self.message),
        }
    }
}

impl std::fmt::Debug for BasicError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BasicError({self})")
    }
}

pub fn prg_path(source: &Path) -> PathBuf {
    if source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("bas"))
    {
        source.with_extension("prg")
    } else {
        let mut name = source.as_os_str().to_owned();
        name.push(".prg");
        PathBuf::from(name)
    }
}

pub fn compile(
    source: &str,
    name: &str,
    read: &dyn Fn(&Path) -> Result<String, String>,
    step: u32,
    strip_rem: bool,
) -> Result<Vec<u8>, BasicError> {
    if step == 0 || step > 63999 {
        return Err(BasicError {
            file: String::new(),
            line: None,
            message: "step must be 1 to 63999".into(),
        });
    }
    let mut compiler = Compiler {
        step,
        strip_rem,
        read,
        lowercase: false,
        stack: Vec::new(),
        lines: Vec::new(),
        pending_labels: Vec::new(),
        pending_olds: Vec::new(),
        pending_at: None,
        olds: HashMap::new(),
        labels: HashMap::new(),
        emitted: 0,
    };
    let root = PathBuf::from(name);
    compiler.stack.push(root.clone());
    compiler.ingest(source, &root, name)?;
    compiler.finish_pending()?;
    compiler.link()
}

/// Appendix A, in table order. Search uses longest-first, then this order.
const TOKENS: &[(&str, u8)] = &[
    ("END", 0x80),
    ("FOR", 0x81),
    ("NEXT", 0x82),
    ("DATA", 0x83),
    ("INPUT#", 0x84),
    ("INPUT", 0x85),
    ("DIM", 0x86),
    ("READ", 0x87),
    ("LET", 0x88),
    ("GOTO", 0x89),
    ("RUN", 0x8A),
    ("IF", 0x8B),
    ("RESTORE", 0x8C),
    ("GOSUB", 0x8D),
    ("RETURN", 0x8E),
    ("REM", 0x8F),
    ("STOP", 0x90),
    ("ON", 0x91),
    ("WAIT", 0x92),
    ("LOAD", 0x93),
    ("SAVE", 0x94),
    ("VERIFY", 0x95),
    ("DEF", 0x96),
    ("POKE", 0x97),
    ("PRINT#", 0x98),
    ("PRINT", 0x99),
    ("CONT", 0x9A),
    ("LIST", 0x9B),
    ("CLR", 0x9C),
    ("CMD", 0x9D),
    ("SYS", 0x9E),
    ("OPEN", 0x9F),
    ("CLOSE", 0xA0),
    ("GET", 0xA1),
    ("NEW", 0xA2),
    ("TAB(", 0xA3),
    ("TO", 0xA4),
    ("FN", 0xA5),
    ("SPC(", 0xA6),
    ("THEN", 0xA7),
    ("NOT", 0xA8),
    ("STEP", 0xA9),
    ("+", 0xAA),
    ("-", 0xAB),
    ("*", 0xAC),
    ("/", 0xAD),
    ("^", 0xAE),
    ("AND", 0xAF),
    ("OR", 0xB0),
    (">", 0xB1),
    ("=", 0xB2),
    ("<", 0xB3),
    ("SGN", 0xB4),
    ("INT", 0xB5),
    ("ABS", 0xB6),
    ("USR", 0xB7),
    ("FRE", 0xB8),
    ("POS", 0xB9),
    ("SQR", 0xBA),
    ("RND", 0xBB),
    ("LOG", 0xBC),
    ("EXP", 0xBD),
    ("COS", 0xBE),
    ("SIN", 0xBF),
    ("TAN", 0xC0),
    ("ATN", 0xC1),
    ("PEEK", 0xC2),
    ("LEN", 0xC3),
    ("STR$", 0xC4),
    ("VAL", 0xC5),
    ("ASC", 0xC6),
    ("CHR$", 0xC7),
    ("LEFT$", 0xC8),
    ("RIGHT$", 0xC9),
    ("MID$", 0xCA),
    ("GO", 0xCB),
    ("PI", 0xFF),
];

/// Appendix B. `run/stop` and `ctrl-/` keep the slash in the name.
const BRACES: &[(&str, u8)] = &[
    ("null", 0),
    ("nul", 0),
    ("space", 32),
    ("spaces", 32),
    ("return", 13),
    ("shift-return", 141),
    ("shift return", 141),
    ("clr", 147),
    ("clear", 147),
    ("home", 19),
    ("del", 20),
    ("inst", 148),
    ("stop", 3),
    ("run/stop", 3),
    ("esc", 27),
    ("shift space", 160),
    ("shift-space", 160),
    ("upper", 142),
    ("uppercase", 142),
    ("cset0", 142),
    ("swuc", 142),
    ("ctrl-/", 142),
    ("lower", 14),
    ("lowercase", 14),
    ("swlc", 14),
    ("cset1", 14),
    ("dish", 8),
    ("ensh", 9),
    ("cursor right", 29),
    ("crsr right", 29),
    ("right", 29),
    ("cursor left", 157),
    ("crsr left", 157),
    ("left", 157),
    ("cursor down", 17),
    ("crsr down", 17),
    ("down", 17),
    ("cursor up", 145),
    ("crsr up", 145),
    ("up", 145),
    ("black", 144),
    ("blk", 144),
    ("white", 5),
    ("wht", 5),
    ("red", 28),
    ("cyan", 159),
    ("cyn", 159),
    ("purple", 156),
    ("pur", 156),
    ("green", 30),
    ("grn", 30),
    ("blue", 31),
    ("blu", 31),
    ("yellow", 158),
    ("yel", 158),
    ("orange", 129),
    ("orng", 129),
    ("brown", 149),
    ("brn", 149),
    ("pink", 150),
    ("light-red", 150),
    ("lred", 150),
    ("gray1", 151),
    ("darkgrey", 151),
    ("gry1", 151),
    ("grey", 152),
    ("gry2", 152),
    ("lightgreen", 153),
    ("lgrn", 153),
    ("lightblue", 154),
    ("lblu", 154),
    ("grey3", 155),
    ("lightgrey", 155),
    ("gry3", 155),
    ("rvs on", 18),
    ("rvon", 18),
    ("rvs", 18),
    ("rvs off", 146),
    ("rvof", 146),
    ("off", 146),
    ("f1", 133),
    ("f3", 134),
    ("f5", 135),
    ("f7", 136),
    ("f2", 137),
    ("f4", 138),
    ("f6", 139),
    ("f8", 140),
    ("ctrl-c", 3),
    ("ctrl-e", 5),
    ("ctrl-h", 8),
    ("ctrl-i", 9),
    ("ctrl-m", 13),
    ("ctrl-n", 14),
    ("ctrl-r", 18),
    ("ctrl-s", 19),
    ("ctrl-t", 20),
    ("ctrl-q", 17),
    ("ctrl-1", 144),
    ("ctrl-2", 5),
    ("ctrl-3", 28),
    ("ctrl-4", 159),
    ("ctrl-5", 156),
    ("ctrl-6", 30),
    ("ctrl-7", 31),
    ("ctrl-8", 158),
    ("ctrl-9", 18),
    ("ctrl-0", 146),
    ("c=1", 129),
    ("c=2", 149),
    ("c=3", 150),
    ("c=4", 151),
    ("c=5", 152),
    ("c=6", 153),
    ("c=7", 154),
    ("c=8", 155),
];

fn keywords() -> &'static [(&'static str, u8)] {
    use std::sync::OnceLock;
    static SORTED: OnceLock<Vec<(&'static str, u8)>> = OnceLock::new();
    SORTED.get_or_init(|| {
        let mut rows: Vec<(usize, &'static str, u8)> = TOKENS
            .iter()
            .enumerate()
            .map(|(i, (name, byte))| (i, *name, *byte))
            .collect();
        rows.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
        rows.into_iter()
            .map(|(_, name, byte)| (name, byte))
            .collect()
    })
}

fn keyword_at(src: &str) -> Option<(&'static str, u8)> {
    keywords().iter().copied().find(|(name, _)| {
        src.len() >= name.len()
            && src.is_char_boundary(name.len())
            && src[..name.len()].eq_ignore_ascii_case(name)
    })
}

/// Jump targets keep a whole name (`GOTO PRINT1`). A keyword still wins when
/// it is not the start of a longer identifier (`THEN PRINT`, `GO TO`).
fn jump_keyword_at(src: &str) -> Option<(&'static str, u8)> {
    let (name, byte) = keyword_at(src)?;
    if name.chars().all(is_ident_cont) && ident_continues(src, name.len()) {
        return None;
    }
    Some((name, byte))
}

struct Stmt {
    file: String,
    src_line: usize,
    number: u32,
    text: String,
    lowercase: bool,
}

struct Compiler<'a> {
    step: u32,
    strip_rem: bool,
    read: &'a dyn Fn(&Path) -> Result<String, String>,
    lowercase: bool,
    stack: Vec<PathBuf>,
    lines: Vec<Stmt>,
    pending_labels: Vec<String>,
    pending_olds: Vec<u64>,
    pending_at: Option<(String, usize)>,
    olds: HashMap<u64, u32>,
    labels: HashMap<String, u32>,
    emitted: u64,
}

impl<'a> Compiler<'a> {
    fn ingest(&mut self, source: &str, current: &Path, file: &str) -> Result<(), BasicError> {
        for (idx, raw) in source_lines(source).into_iter().enumerate() {
            let src_line = idx + 1;
            self.check_chars(raw, file, src_line)?;
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('#') || trimmed.starts_with(';') {
                self.directive(trimmed, current, file, src_line)?;
                continue;
            }
            self.statement(trimmed, file, src_line)?;
        }
        Ok(())
    }

    fn statement(&mut self, line: &str, file: &str, src_line: usize) -> Result<(), BasicError> {
        let (old, after_num) = split_number(line)
            .map_err(|_| self.error(file, Some(src_line), "line number too big"))?;
        let (label, stmt_src) = split_label(after_num.trim());
        let stripped = if self.strip_rem {
            strip_rems(stmt_src)
        } else {
            stmt_src.to_string()
        };
        let text = stripped.trim().to_string();
        if let Some(label) = label {
            if text.is_empty() {
                if let Some(old) = old {
                    self.pending_olds.push(old);
                }
                self.pending_labels.push(label.to_string());
                self.pending_at = Some((file.to_string(), src_line));
                return Ok(());
            }
        }
        let kept_rem = self.strip_rem && text.is_empty() && !stmt_src.trim().is_empty();
        if text.is_empty() && old.is_none() && !kept_rem {
            return Ok(());
        }
        self.emit(file, src_line, old, label.map(str::to_string), text)
    }

    fn directive(
        &mut self,
        line: &str,
        current: &Path,
        file: &str,
        src_line: usize,
    ) -> Result<(), BasicError> {
        if line.starts_with(';') {
            return Ok(());
        }
        let body = line[1..].trim_start();
        if starts_word(body, "include") {
            let spec = include_spec(&body["include".len()..]);
            return self.load_include(&spec, current, file, src_line);
        }
        match body
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "lowercase" | "lower" | "cset1" => self.lowercase = true,
            "uppercase" | "upper" | "cset0" => self.lowercase = false,
            _ => {}
        }
        Ok(())
    }

    fn load_include(
        &mut self,
        spec: &str,
        current: &Path,
        file: &str,
        src_line: usize,
    ) -> Result<(), BasicError> {
        for cand in include_candidates(spec, current) {
            if self.on_stack(&cand) {
                return Err(self.error(file, Some(src_line), "include cycle"));
            }
            self.stack.push(cand.clone());
            match (self.read)(&cand) {
                Ok(text) => {
                    let name = cand.to_string_lossy().into_owned();
                    let result = self.ingest(&text, &cand, &name);
                    self.stack.pop();
                    return result;
                }
                Err(_) => {
                    self.stack.pop();
                }
            }
        }
        Err(self.error(
            file,
            Some(src_line),
            format!("include file not found '{spec}'"),
        ))
    }

    fn on_stack(&self, path: &Path) -> bool {
        let key = path_key(path);
        self.stack.iter().any(|got| path_key(got) == key)
    }

    fn emit(
        &mut self,
        file: &str,
        src_line: usize,
        old: Option<u64>,
        label: Option<String>,
        text: String,
    ) -> Result<(), BasicError> {
        if let Some(label) = label {
            self.pending_labels.push(label);
        }
        if let Some(old) = old {
            self.pending_olds.push(old);
        }
        let number = self.alloc(file, src_line)?;
        for label in self.pending_labels.drain(..) {
            self.labels
                .entry(label.to_ascii_uppercase())
                .or_insert(number);
        }
        for old in self.pending_olds.drain(..) {
            self.olds.entry(old).or_insert(number);
        }
        self.lines.push(Stmt {
            file: file.to_string(),
            src_line,
            number,
            text,
            lowercase: self.lowercase,
        });
        Ok(())
    }

    fn alloc(&mut self, file: &str, src_line: usize) -> Result<u32, BasicError> {
        self.emitted += 1;
        let number = (self.step as u64)
            .checked_mul(self.emitted)
            .filter(|n| *n <= 63999)
            .ok_or_else(|| self.error(file, Some(src_line), "line number too big"))?;
        Ok(number as u32)
    }

    fn finish_pending(&mut self) -> Result<(), BasicError> {
        if self.pending_labels.is_empty() {
            return Ok(());
        }
        let (file, src_line) = self
            .pending_at
            .clone()
            .unwrap_or_else(|| (String::new(), 1));
        let text = if self.strip_rem {
            String::new()
        } else {
            "REM".to_string()
        };
        self.emit(&file, src_line, None, None, text)
    }

    fn link(&self) -> Result<Vec<u8>, BasicError> {
        let mut file = vec![0x01, 0x08];
        let mut addr: u32 = 0x0801;
        for stmt in &self.lines {
            let tokens = tokenize(
                &stmt.text,
                stmt.lowercase,
                &self.olds,
                &self.labels,
                &stmt.file,
                stmt.src_line,
            )?;
            let len = 4u32
                .checked_add(tokens.len() as u32)
                .and_then(|n| n.checked_add(1))
                .ok_or_else(|| self.error(&stmt.file, Some(stmt.src_line), "program too big"))?;
            let next = addr
                .checked_add(len)
                .filter(|n| *n <= 0xFFFF)
                .ok_or_else(|| self.error(&stmt.file, Some(stmt.src_line), "program too big"))?;
            file.extend_from_slice(&(next as u16).to_le_bytes());
            file.extend_from_slice(&(stmt.number as u16).to_le_bytes());
            file.extend_from_slice(&tokens);
            file.push(0);
            addr = next;
        }
        file.extend_from_slice(&[0, 0]);
        Ok(file)
    }

    fn check_chars(&self, line: &str, file: &str, src_line: usize) -> Result<(), BasicError> {
        if line
            .chars()
            .any(|ch| ch != '\u{2191}' && ch != '\u{00A3}' && !ch.is_ascii())
        {
            Err(self.error(file, Some(src_line), "bad character"))
        } else {
            Ok(())
        }
    }

    fn error(&self, file: &str, line: Option<usize>, message: impl Into<String>) -> BasicError {
        BasicError {
            file: file.to_string(),
            line,
            message: message.into(),
        }
    }
}

/// Commodore BASIC and VS64 sources end lines with CR. Unix sources use LF.
fn source_lines(source: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let bytes = source.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\n' || bytes[i] == b'\r' {
            lines.push(&source[start..i]);
            if bytes[i] == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
            } else {
                i += 1;
            }
            start = i;
        } else {
            i += 1;
        }
    }
    if start < bytes.len() || lines.is_empty() {
        lines.push(&source[start..]);
    }
    lines
}

fn include_candidates(spec: &str, current: &Path) -> Vec<PathBuf> {
    let wanted = Path::new(spec);
    if wanted.is_absolute() {
        return vec![wanted.to_path_buf()];
    }
    let mut out = Vec::new();
    let beside = match current.parent() {
        Some(parent) => parent.join(wanted),
        None => wanted.to_path_buf(),
    };
    out.push(beside);
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join(wanted));
    }
    out
}

fn path_key(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir) | Some(Component::Prefix(_)) => {}
                _ => out.push(".."),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn starts_word(body: &str, word: &str) -> bool {
    let Some(head) = body.get(..word.len()) else {
        return false;
    };
    if !head.eq_ignore_ascii_case(word) {
        return false;
    }
    !body[word.len()..].chars().next().is_some_and(is_ident_cont)
}

fn include_spec(after: &str) -> String {
    let after = after.trim_start();
    let Some(quote) = after.chars().next().filter(|ch| *ch == '"' || *ch == '\'') else {
        return after.trim().to_string();
    };
    let rest = &after[quote.len_utf8()..];
    match rest.find(quote) {
        Some(end) => rest[..end].to_string(),
        None => rest.to_string(),
    }
}

fn split_number(line: &str) -> Result<(Option<u64>, &str), ()> {
    if !line.starts_with(|ch: char| ch.is_ascii_digit()) {
        return Ok((None, line));
    }
    let end = line
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(line.len());
    let number = line[..end].parse::<u64>().map_err(|_| ())?;
    Ok((Some(number), &line[end..]))
}

/// A label is at least two characters and is not exactly a V2 keyword.
fn split_label(line: &str) -> (Option<&str>, &str) {
    let Some(first) = line.chars().next() else {
        return (None, line);
    };
    if !is_ident_start(first) {
        return (None, line);
    }
    let mut end = first.len_utf8();
    for ch in line[end..].chars() {
        if !is_ident_cont(ch) {
            break;
        }
        end += ch.len_utf8();
    }
    if end < 2 || !line[end..].starts_with(':') {
        return (None, line);
    }
    let name = &line[..end];
    if is_exact_keyword(name) {
        return (None, line);
    }
    (Some(name), line[end + 1..].trim_start())
}

fn is_exact_keyword(name: &str) -> bool {
    TOKENS.iter().any(|(kw, _)| kw.eq_ignore_ascii_case(name))
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

fn is_ident_cont(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// Drop REM comments outside quotes and DATA. `REMEMBER` is left for the tokenizer.
fn strip_rems(input: &str) -> String {
    let mut out = String::new();
    let mut rest = input;
    let mut in_string: Option<char> = None;
    let mut in_data = false;
    while let Some(ch) = rest.chars().next() {
        if let Some(quote) = in_string {
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
            if ch == quote {
                in_string = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_string = Some(ch);
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
            continue;
        }
        if let Some((name, byte)) = keyword_at(rest) {
            let continues = ident_continues(rest, name.len());
            if byte == 0x8F && !in_data && !continues {
                while out.ends_with(' ') || out.ends_with('\t') {
                    out.pop();
                }
                if out.ends_with(':') {
                    out.pop();
                }
                while out.ends_with(' ') || out.ends_with('\t') {
                    out.pop();
                }
                return out;
            }
            if byte == 0x8F && continues {
                out.push(ch);
                rest = &rest[ch.len_utf8()..];
                continue;
            }
            if byte == 0x83 {
                in_data = true;
            }
            out.push_str(&rest[..name.len()]);
            rest = &rest[name.len()..];
            continue;
        }
        if ch == ':' {
            in_data = false;
        }
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

fn ident_continues(src: &str, at: usize) -> bool {
    src.is_char_boundary(at) && src[at..].chars().next().is_some_and(is_ident_cont)
}

fn encode_petscii(ch: char, case_flip: bool, lowercase: bool) -> Result<u8, ()> {
    if ch == '\u{2191}' {
        return Ok(0x1E);
    }
    if ch == '\u{00A3}' {
        return Ok(0x5C);
    }
    if !ch.is_ascii() {
        return Err(());
    }
    let mut byte = ch as u8;
    if case_flip {
        if lowercase {
            if byte.is_ascii_uppercase() {
                byte += 32;
            } else if byte.is_ascii_lowercase() {
                byte -= 32;
            }
        } else if byte.is_ascii_lowercase() {
            byte -= 32;
        }
    }
    Ok(byte)
}

fn brace_bytes(body: &str) -> Vec<u8> {
    let body = body.trim();
    if let Some(byte) = parse_byte_literal(body) {
        return vec![byte];
    }
    let mut parts = body.split_whitespace();
    if let Some(first) = parts.next() {
        if parts.next().is_some() {
            if let Ok(count) = first.parse::<usize>() {
                let name = body[first.len()..].trim();
                let byte = parse_byte_literal(name)
                    .or_else(|| brace_code(name))
                    .unwrap_or(0x3F);
                let count = count.min(65535);
                return vec![byte; count];
            }
        }
    }
    vec![brace_code(body).unwrap_or(0x3F)]
}

fn brace_code(name: &str) -> Option<u8> {
    BRACES
        .iter()
        .find(|(alias, _)| alias.eq_ignore_ascii_case(name.trim()))
        .map(|(_, byte)| *byte)
}

fn parse_byte_literal(text: &str) -> Option<u8> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(hex) = text
        .strip_prefix('$')
        .or_else(|| text.strip_prefix("0x"))
        .or_else(|| text.strip_prefix("0X"))
    {
        if hex.is_empty() || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
            return None;
        }
        return u32::from_str_radix(hex, 16).ok().map(|n| n as u8);
    }
    if let Some(bin) = text
        .strip_prefix("0b")
        .or_else(|| text.strip_prefix("0B"))
        .or_else(|| text.strip_prefix('%'))
    {
        if bin.is_empty() || !bin.chars().all(|ch| ch == '0' || ch == '1') {
            return None;
        }
        return u32::from_str_radix(bin, 2).ok().map(|n| n as u8);
    }
    if text.chars().all(|ch| ch.is_ascii_digit()) {
        return text.parse::<u32>().ok().map(|n| n as u8);
    }
    None
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Code,
    Jump,
    JumpList,
    Rem,
}

struct Lexer<'a> {
    src: &'a str,
    i: usize,
    out: Vec<u8>,
    lowercase: bool,
    in_data: bool,
    sep_colons: usize,
    mode: Mode,
    allow_assign: bool,
    after_go: bool,
    want_number: bool,
    olds: &'a HashMap<u64, u32>,
    labels: &'a HashMap<String, u32>,
    file: &'a str,
    src_line: usize,
}

fn tokenize(
    src: &str,
    lowercase: bool,
    olds: &HashMap<u64, u32>,
    labels: &HashMap<String, u32>,
    file: &str,
    src_line: usize,
) -> Result<Vec<u8>, BasicError> {
    let mut lexer = Lexer {
        src,
        i: 0,
        out: Vec::new(),
        lowercase,
        in_data: false,
        sep_colons: 0,
        mode: Mode::Code,
        allow_assign: false,
        after_go: false,
        want_number: false,
        olds,
        labels,
        file,
        src_line,
    };
    lexer.run()?;
    Ok(lexer.out)
}

impl<'a> Lexer<'a> {
    fn run(&mut self) -> Result<(), BasicError> {
        while self.peek().is_some() {
            match self.mode {
                Mode::Rem => self.rem_one()?,
                Mode::JumpList => self.jump_list_one()?,
                Mode::Jump => self.jump_one()?,
                Mode::Code => self.code_one()?,
            }
        }
        let keep = self.out.len().saturating_sub(self.sep_colons);
        self.out.truncate(keep);
        Ok(())
    }

    fn peek(&self) -> Option<char> {
        self.src[self.i..].chars().next()
    }

    fn bump(&mut self) {
        if let Some(ch) = self.peek() {
            self.i += ch.len_utf8();
        }
    }

    fn rest(&self) -> &str {
        &self.src[self.i..]
    }

    fn push(&mut self, byte: u8) {
        self.sep_colons = 0;
        self.out.push(byte);
    }

    fn push_colon(&mut self) {
        self.out.push(0x3A);
        self.sep_colons += 1;
    }

    fn push_space(&mut self) {
        if !self.out.is_empty() && self.out.last() != Some(&0x20) {
            self.push(0x20);
        }
    }

    fn push_petscii(&mut self, ch: char, case_flip: bool) -> Result<(), BasicError> {
        let byte = encode_petscii(ch, case_flip, self.lowercase)
            .map_err(|_| self.error("bad character"))?;
        self.push(byte);
        Ok(())
    }

    fn push_digits(&mut self, number: u32) {
        for byte in number.to_string().into_bytes() {
            self.push(byte);
        }
    }

    fn error(&self, message: impl Into<String>) -> BasicError {
        BasicError {
            file: self.file.to_string(),
            line: Some(self.src_line),
            message: message.into(),
        }
    }

    fn rem_one(&mut self) -> Result<(), BasicError> {
        let Some(ch) = self.peek() else {
            return Ok(());
        };
        self.bump();
        if ch == '\t' {
            return Ok(());
        }
        if ch == ' ' {
            self.push_space();
            return Ok(());
        }
        self.push_petscii(ch, true)
    }

    fn jump_list_one(&mut self) -> Result<(), BasicError> {
        let Some(ch) = self.peek() else {
            return Ok(());
        };
        if ch == ' ' {
            self.push_space();
            self.bump();
            return Ok(());
        }
        if ch == '\t' {
            self.bump();
            return Ok(());
        }
        if ch == ',' {
            self.push(0x2C);
            self.bump();
            self.mode = Mode::Jump;
            self.allow_assign = false;
            self.after_go = false;
            return Ok(());
        }
        self.mode = Mode::Code;
        Ok(())
    }

    fn jump_one(&mut self) -> Result<(), BasicError> {
        let Some(ch) = self.peek() else {
            return Ok(());
        };
        if ch == ' ' {
            self.push_space();
            self.bump();
            return Ok(());
        }
        if ch == '\t' {
            self.bump();
            return Ok(());
        }
        if self.after_go {
            if let Some((name, byte)) = jump_keyword_at(self.rest()) {
                if name.eq_ignore_ascii_case("TO") {
                    self.push(byte);
                    self.i += name.len();
                    self.after_go = false;
                    return Ok(());
                }
            }
            if word_at(self.rest(), "SUB") {
                self.push(0x8D);
                self.i += 3;
                self.after_go = false;
                return Ok(());
            }
            self.after_go = false;
        }
        if let Some((name, byte)) = jump_keyword_at(self.rest()) {
            self.store_keyword(name, byte);
            return Ok(());
        }
        if ch.is_ascii_digit() {
            let old = self.read_number()?;
            let new = self.lookup_line(old)?;
            self.push_digits(new);
            self.mode = Mode::JumpList;
            return Ok(());
        }
        if is_ident_start(ch) {
            let name = ident_at(self.rest()).to_string();
            let assign = self.allow_assign && assignment_after(&self.rest()[name.len()..]);
            if assign {
                for ch in name.chars() {
                    self.push_petscii(ch, true)?;
                }
                self.i += name.len();
                self.mode = Mode::Code;
                return Ok(());
            }
            let new = self.lookup_label(&name)?;
            self.push_digits(new);
            self.i += name.len();
            self.mode = Mode::JumpList;
            return Ok(());
        }
        self.mode = Mode::Code;
        Ok(())
    }

    fn code_one(&mut self) -> Result<(), BasicError> {
        if self.want_number {
            let Some(ch) = self.peek() else {
                return Ok(());
            };
            if ch == ' ' {
                self.push_space();
                self.bump();
                return Ok(());
            }
            if ch == '\t' {
                self.bump();
                return Ok(());
            }
            if ch.is_ascii_digit() {
                let old = self.read_number()?;
                let new = self.lookup_line(old)?;
                self.push_digits(new);
                self.want_number = false;
                return Ok(());
            }
            self.want_number = false;
        }
        let Some(ch) = self.peek() else {
            return Ok(());
        };
        if ch == '"' || ch == '\'' {
            return self.string(ch);
        }
        if ch == ' ' {
            self.push_space();
            self.bump();
            return Ok(());
        }
        if ch == '\t' {
            self.bump();
            return Ok(());
        }
        if ch == ':' {
            self.push_colon();
            self.in_data = false;
            self.bump();
            return Ok(());
        }
        if self.in_data && (ch == '+' || ch == '-') {
            self.push(ch as u8);
            self.bump();
            return Ok(());
        }
        if let Some((name, byte)) = keyword_at(self.rest()) {
            self.store_keyword(name, byte);
            return Ok(());
        }
        if ch == '?' {
            self.store_keyword("?", 0x99);
            return Ok(());
        }
        if word_at(self.rest(), "ELSE") {
            let word: String = self.rest().chars().take(4).collect();
            for ch in word.chars() {
                self.push_petscii(ch, true)?;
            }
            self.i += 4;
            self.want_number = true;
            return Ok(());
        }
        self.push_petscii(ch, true)?;
        self.bump();
        Ok(())
    }

    fn store_keyword(&mut self, name: &str, byte: u8) {
        self.push(byte);
        self.i += name.len();
        if byte == 0x83 {
            self.in_data = true;
        }
        if byte == 0x8A {
            self.want_number = true;
        }
        if matches!(byte, 0x89 | 0x8D | 0xCB | 0xA7) {
            self.mode = Mode::Jump;
            self.allow_assign = byte == 0xA7;
            self.after_go = byte == 0xCB;
            return;
        }
        if byte == 0x8F && !self.in_data {
            self.mode = Mode::Rem;
            return;
        }
        // A keyword that does not open a jump ends one (`THEN PRINT`).
        self.mode = Mode::Code;
    }

    fn string(&mut self, quote: char) -> Result<(), BasicError> {
        let raw = quote == '\'';
        self.push(0x22);
        self.bump();
        while let Some(ch) = self.peek() {
            if ch == quote {
                self.push(0x22);
                self.bump();
                return Ok(());
            }
            if ch == '{' {
                self.brace(quote)?;
                continue;
            }
            self.push_petscii(ch, !raw)?;
            self.bump();
        }
        Ok(())
    }

    fn brace(&mut self, quote: char) -> Result<(), BasicError> {
        self.bump();
        let start = self.i;
        while let Some(ch) = self.peek() {
            if ch == '}' || ch == quote {
                break;
            }
            if ch != '\u{2191}' && ch != '\u{00A3}' && !ch.is_ascii() {
                return Err(self.error("bad character"));
            }
            self.bump();
        }
        let body = &self.src[start..self.i];
        if self.peek() == Some('}') {
            self.bump();
        }
        for byte in brace_bytes(body) {
            self.push(byte);
        }
        Ok(())
    }

    fn read_number(&mut self) -> Result<u64, BasicError> {
        let rest = self.rest();
        let end = rest
            .find(|ch: char| !ch.is_ascii_digit())
            .unwrap_or(rest.len());
        let number = rest[..end]
            .parse::<u64>()
            .map_err(|_| self.error("line number too big"))?;
        self.i += end;
        Ok(number)
    }

    fn lookup_line(&self, old: u64) -> Result<u32, BasicError> {
        self.olds
            .get(&old)
            .copied()
            .ok_or_else(|| self.error(format!("no line {old}")))
    }

    fn lookup_label(&self, name: &str) -> Result<u32, BasicError> {
        self.labels
            .get(&name.to_ascii_uppercase())
            .copied()
            .ok_or_else(|| self.error(format!("undefined label '{name}'")))
    }
}

fn word_at(src: &str, word: &str) -> bool {
    if src.len() < word.len() || !src.is_char_boundary(word.len()) {
        return false;
    }
    if !src[..word.len()].eq_ignore_ascii_case(word) {
        return false;
    }
    !ident_continues(src, word.len())
}

fn ident_at(src: &str) -> &str {
    let mut end = 0;
    for (i, ch) in src.char_indices() {
        let ok = if i == 0 {
            is_ident_start(ch)
        } else {
            is_ident_cont(ch)
        };
        if !ok {
            break;
        }
        end = i + ch.len_utf8();
    }
    &src[..end]
}

fn assignment_after(rest: &str) -> bool {
    let rest = rest.trim_start_matches([' ', '\t']);
    matches!(rest.chars().next(), Some('=' | '$' | '%' | '(' | '[' | '{'))
}

fn basic_error(line: Option<usize>, message: impl Into<String>) -> BasicError {
    BasicError {
        file: String::new(),
        line,
        message: message.into(),
    }
}

#[derive(Clone, Copy)]
enum LineHead {
    Directive,
    Plain,
    Number { start: usize, end: usize, old: u32 },
}

/// A numbered line starts with a decimal integer after whitespace.
/// `#` and `;` lines are directives. A value past 63999 is too big.
fn line_head(line: &str) -> Result<LineHead, BasicError> {
    let Some(start) = line.find(|ch: char| !ch.is_whitespace()) else {
        return Ok(LineHead::Plain);
    };
    let rest = &line[start..];
    if rest.starts_with('#') || rest.starts_with(';') {
        return Ok(LineHead::Directive);
    }
    if !rest.starts_with(|ch: char| ch.is_ascii_digit()) {
        return Ok(LineHead::Plain);
    }
    let end_rel = rest
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(rest.len());
    let old = rest[..end_rel]
        .parse::<u32>()
        .ok()
        .filter(|n| *n <= 63999)
        .ok_or_else(|| basic_error(None, "line number too big"))?;
    Ok(LineHead::Number {
        start,
        end: start + end_rel,
        old,
    })
}

pub fn renumber(source: &str, step: u32) -> Result<String, BasicError> {
    if step == 0 || step > 63999 {
        return Err(basic_error(None, "step must be 1 to 63999"));
    }
    let keep_nl = source.ends_with('\n') || source.ends_with('\r');
    let lines = source_lines(source);

    let mut heads = Vec::with_capacity(lines.len());
    let mut map: HashMap<u32, u32> = HashMap::new();
    let mut count = 0u64;
    for line in &lines {
        match line_head(line)? {
            LineHead::Number { start, end, old } => {
                if map.contains_key(&old) {
                    return Err(basic_error(None, format!("duplicate line {old}")));
                }
                count += 1;
                let new = (step as u64)
                    .checked_mul(count)
                    .filter(|n| *n <= 63999)
                    .ok_or_else(|| basic_error(None, "line number too big"))?;
                map.insert(old, new as u32);
                heads.push(LineHead::Number { start, end, old });
            }
            other => heads.push(other),
        }
    }
    if map.is_empty() {
        return Err(basic_error(None, "no line numbers"));
    }

    let mut out_lines = Vec::with_capacity(lines.len());
    for (idx, line) in lines.iter().enumerate() {
        let src_line = idx + 1;
        let rewritten = match heads[idx] {
            LineHead::Directive => line.to_string(),
            LineHead::Plain => rewrite_jumps(line, src_line, &map)?,
            LineHead::Number { start, end, old } => {
                let mut text = String::new();
                text.push_str(&line[..start]);
                text.push_str(&map[&old].to_string());
                text.push_str(&rewrite_jumps(&line[end..], src_line, &map)?);
                text
            }
        };
        out_lines.push(rewritten);
    }
    let mut out = out_lines.join("\n");
    if keep_nl {
        out.push('\n');
    }
    Ok(out)
}

fn rewrite_jumps(
    src: &str,
    src_line: usize,
    map: &HashMap<u32, u32>,
) -> Result<String, BasicError> {
    let mut scan = RenumScan {
        src,
        i: 0,
        out: String::with_capacity(src.len()),
        map,
        src_line,
        in_data: false,
        want_number: false,
        after_go: false,
        allow_assign: false,
        mode: Mode::Code,
    };
    scan.run()?;
    Ok(scan.out)
}

struct RenumScan<'a> {
    src: &'a str,
    i: usize,
    out: String,
    map: &'a HashMap<u32, u32>,
    src_line: usize,
    in_data: bool,
    want_number: bool,
    after_go: bool,
    allow_assign: bool,
    mode: Mode,
}

impl<'a> RenumScan<'a> {
    fn run(&mut self) -> Result<(), BasicError> {
        while self.i < self.src.len() {
            match self.mode {
                Mode::Rem => {
                    self.out.push_str(&self.src[self.i..]);
                    break;
                }
                Mode::JumpList => self.jump_list(),
                Mode::Jump => self.jump()?,
                Mode::Code => self.code()?,
            }
        }
        Ok(())
    }

    fn peek(&self) -> Option<char> {
        self.src[self.i..].chars().next()
    }

    fn rest(&self) -> &str {
        &self.src[self.i..]
    }

    fn copy_src(&mut self, len: usize) {
        let end = self.i + len;
        self.out.push_str(&self.src[self.i..end]);
        self.i = end;
    }

    fn take_space(&mut self) -> bool {
        match self.peek() {
            Some(ch @ (' ' | '\t')) => {
                self.out.push(ch);
                self.i += ch.len_utf8();
                true
            }
            _ => false,
        }
    }

    /// Copy a quote through its closer. An unclosed quote runs to the end of the line.
    fn take_string(&mut self, quote: char) {
        let Some(ch) = self.peek() else {
            return;
        };
        self.out.push(ch);
        self.i += ch.len_utf8();
        while let Some(ch) = self.peek() {
            self.out.push(ch);
            self.i += ch.len_utf8();
            if ch == quote {
                break;
            }
        }
    }

    fn take_operand(&mut self) -> Result<(), BasicError> {
        let rest = self.rest();
        let end = rest
            .find(|ch: char| !ch.is_ascii_digit())
            .unwrap_or(rest.len());
        let old = rest[..end]
            .parse::<u64>()
            .map_err(|_| basic_error(None, "line number too big"))?;
        let new = u32::try_from(old)
            .ok()
            .filter(|n| *n <= 63999)
            .and_then(|key| self.map.get(&key).copied())
            .ok_or_else(|| basic_error(Some(self.src_line), format!("no line {old}")))?;
        self.out.push_str(&new.to_string());
        self.i += end;
        Ok(())
    }

    fn note_keyword(&mut self, byte: u8) {
        if byte == 0x83 {
            self.in_data = true;
        }
        if byte == 0x8A {
            self.want_number = true;
        }
        if matches!(byte, 0x89 | 0x8D | 0xCB | 0xA7) {
            self.mode = Mode::Jump;
            self.allow_assign = byte == 0xA7;
            self.after_go = byte == 0xCB;
            return;
        }
        if byte == 0x8F && !self.in_data {
            self.mode = Mode::Rem;
            return;
        }
        self.mode = Mode::Code;
    }

    fn code(&mut self) -> Result<(), BasicError> {
        if self.want_number {
            if self.take_space() {
                return Ok(());
            }
            if self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                self.take_operand()?;
                self.want_number = false;
                return Ok(());
            }
            self.want_number = false;
        }
        let Some(ch) = self.peek() else {
            return Ok(());
        };
        if ch == '"' || ch == '\'' {
            self.take_string(ch);
            return Ok(());
        }
        if self.take_space() {
            return Ok(());
        }
        if ch == ':' {
            self.out.push(':');
            self.i += 1;
            self.in_data = false;
            return Ok(());
        }
        if let Some((name, byte)) = keyword_at(self.rest()) {
            let len = name.len();
            self.copy_src(len);
            self.note_keyword(byte);
            return Ok(());
        }
        if word_at(self.rest(), "ELSE") {
            self.copy_src(4);
            self.want_number = true;
            return Ok(());
        }
        self.out.push(ch);
        self.i += ch.len_utf8();
        Ok(())
    }

    fn jump(&mut self) -> Result<(), BasicError> {
        if self.take_space() {
            return Ok(());
        }
        if self.after_go {
            if let Some((name, _)) = jump_keyword_at(self.rest()) {
                if name.eq_ignore_ascii_case("TO") {
                    let len = name.len();
                    self.copy_src(len);
                    self.after_go = false;
                    return Ok(());
                }
            }
            if word_at(self.rest(), "SUB") {
                self.copy_src(3);
                self.after_go = false;
                return Ok(());
            }
            self.after_go = false;
        }
        if let Some((name, byte)) = jump_keyword_at(self.rest()) {
            let len = name.len();
            self.copy_src(len);
            self.note_keyword(byte);
            return Ok(());
        }
        if self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            self.take_operand()?;
            self.mode = Mode::JumpList;
            return Ok(());
        }
        if self.peek().is_some_and(is_ident_start) {
            let len = ident_at(self.rest()).len();
            let assign = self.allow_assign && assignment_after(&self.rest()[len..]);
            self.copy_src(len);
            self.mode = if assign { Mode::Code } else { Mode::JumpList };
            return Ok(());
        }
        self.mode = Mode::Code;
        Ok(())
    }

    fn jump_list(&mut self) {
        let Some(ch) = self.peek() else {
            return;
        };
        if matches!(ch, ' ' | '\t' | ',') {
            self.out.push(ch);
            self.i += ch.len_utf8();
            if ch == ',' {
                self.mode = Mode::Jump;
                self.after_go = false;
                self.allow_assign = false;
            }
            return;
        }
        self.mode = Mode::Code;
    }
}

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
            (
                "10 PRINT \"{2 right}X\"\n",
                "01080d080a009920221d1d5822000000",
            ),
            ("10 PRINT \"{nope}\"\n", "01080b080a009920223f22000000"),
            ("10 print \"Ab\"\n", "01080c080a00992022414222000000"),
            (
                "#lowercase\n10 print \"Ab\"\n",
                "01080c080a00992022614222000000",
            ),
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
            (
                "10 GOTO 20\n20 END\n",
                "01080a080a0089203230001008140080000000",
            ),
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
            (
                "10 RUN 20\n20 END\n",
                "01080a080a008a203230001008140080000000",
            ),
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
        assert!(
            err.to_string().contains("undefined label 'missing'"),
            "{err}"
        );
        let err = compile(
            "A:\nPRINT \"Z\"\nGOTO A\n",
            "t.bas",
            &|_| Err("no".into()),
            10,
            false,
        )
        .unwrap_err();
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
        assert_eq!(
            hex("10 PRINT \"HI\": REM note\n"),
            "01080c080a00992022484922000000"
        );
        assert_eq!(hex("10 REM note\n"), "010806080a00000000");
        assert_eq!(hex("10 rem note\n"), "010806080a00000000");
        assert_eq!(
            hex("10 PRINT \"REM\"\n"),
            "01080d080a0099202252454d22000000"
        );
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
        let bytes = compile(
            "#include \"inc.bas\"\nPRINT \"OUT\"\n",
            "main.bas",
            &read,
            10,
            false,
        )
        .unwrap();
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

        let depth = std::cell::Cell::new(0u32);
        let parent = |path: &Path| -> Result<String, String> {
            let n = depth.get();
            depth.set(n + 1);
            if n > 4 {
                return Err("still recursing".into());
            }
            if path.ends_with("util.bas") {
                Ok("#include \"../main.bas\"\n".into())
            } else {
                Ok("#include \"lib/util.bas\"\n".into())
            }
        };
        let err = compile(
            "#include \"lib/util.bas\"\n",
            "main.bas",
            &parent,
            10,
            false,
        )
        .unwrap_err();
        assert!(err.to_string().contains("include cycle"), "{err}");
    }

    #[test]
    fn cr_only_source_is_separate_lines() {
        let read = |_: &Path| Err("no".into());
        let bytes = compile("10 PRINT \"HI\"\r20 END\r", "t.bas", &read, 10, false).unwrap();
        let got: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(got, "01080c080a00992022484922001208140080000000");
        assert_eq!(
            renumber("10 PRINT\r20 GOTO 10\r", 5).unwrap(),
            "5 PRINT\n10 GOTO 5\n"
        );
    }

    #[test]
    fn prg_path_swaps_a_bas_extension() {
        assert_eq!(
            prg_path(Path::new("src/main.bas")),
            PathBuf::from("src/main.prg")
        );
        assert_eq!(prg_path(Path::new("MAIN.BAS")), PathBuf::from("MAIN.prg"));
        assert_eq!(
            prg_path(Path::new("untitled")),
            PathBuf::from("untitled.prg")
        );
        assert_eq!(
            prg_path(Path::new("foo.bas.bak")),
            PathBuf::from("foo.bas.bak.prg")
        );
    }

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

    #[test]
    fn renumber_follows_quotes_data_and_spacing() {
        let cases = [
            ("  10 PRINT\n", 20, "  20 PRINT\n"),
            ("20 GOTO 010\n10 END\n", 5, "5 GOTO 10\n10 END\n"),
            (
                "10 ON A GOTO 20,30\n20 END\n30 END\n",
                5,
                "5 ON A GOTO 10,15\n10 END\n15 END\n",
            ),
            (
                "10 ON A GOTO 20, 30\n20 END\n30 END\n",
                5,
                "5 ON A GOTO 10, 15\n10 END\n15 END\n",
            ),
            ("10 GO TO 20\n20 END\n", 5, "5 GO TO 10\n10 END\n"),
            ("10 GO SUB 20\n20 END\n", 5, "5 GO SUB 10\n10 END\n"),
            ("10 goto 20\n20 end\n", 5, "5 goto 10\n10 end\n"),
            ("10 IF A THEN B=1\n", 20, "20 IF A THEN B=1\n"),
            ("10 PRINT 'GOTO 99'\n", 20, "20 PRINT 'GOTO 99'\n"),
            ("10 PRINT \"GOTO 99\n", 20, "20 PRINT \"GOTO 99\n"),
            ("10 PRINT:REM GOTO 99\n", 20, "20 PRINT:REM GOTO 99\n"),
            ("10 END\n# GOTO 99\n", 10, "10 END\n# GOTO 99\n"),
            ("10 END\n; GOTO 99\n", 10, "10 END\n; GOTO 99\n"),
            ("10 END\nMENU: GOTO MENU\n", 20, "20 END\nMENU: GOTO MENU\n"),
            (
                "10 DATA 10:GOTO 20\n20 END\n",
                5,
                "5 DATA 10:GOTO 10\n10 END\n",
            ),
            ("10 DATA GOTO 20\n20 END\n", 5, "5 DATA GOTO 10\n10 END\n"),
            (
                "10 DATA REM:GOTO 20\n20 END\n",
                5,
                "5 DATA REM:GOTO 10\n10 END\n",
            ),
            ("10 DATA 1,-2\n", 20, "20 DATA 1,-2\n"),
            ("10 GOTO 20\r\n20 END\r\n", 5, "5 GOTO 10\n10 END\n"),
            ("10 END", 20, "20 END"),
            ("10\n\n20 GOTO 10\n", 5, "5\n\n10 GOTO 5\n"),
        ];
        for (src, step, expect) in cases {
            assert_eq!(renumber(src, step).unwrap(), expect, "{src}");
        }
        assert_eq!(
            renumber("10 GOTO 99\n", 10).unwrap_err().to_string(),
            "Line 1: no line 99"
        );
        assert_eq!(
            renumber("10 END\n20 GOTO 99\n", 10)
                .unwrap_err()
                .to_string(),
            "Line 2: no line 99"
        );
        assert_eq!(
            renumber("MENU:\nPRINT \"A\"\n", 10)
                .unwrap_err()
                .to_string(),
            "no line numbers"
        );
        assert_eq!(
            renumber("10 PRINT\n10 END\n", 10).unwrap_err().to_string(),
            "duplicate line 10"
        );
        assert_eq!(
            renumber("010 PRINT\n10 END\n", 10).unwrap_err().to_string(),
            "duplicate line 10"
        );
        assert_eq!(
            renumber("10 END\n", 0).unwrap_err().to_string(),
            "step must be 1 to 63999"
        );
        assert_eq!(
            renumber("64000 END\n", 10).unwrap_err().to_string(),
            "line number too big"
        );
        assert_eq!(
            renumber("10 END\n20 END\n", 40000).unwrap_err().to_string(),
            "line number too big"
        );
        assert_eq!(renumber("10 END\n", 63999).unwrap(), "63999 END\n");
    }
}
