#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Auto,
    On,
    Off,
}

impl Setting {
    pub fn parse(s: &str) -> Self {
        match s {
            "on" => Self::On,
            "off" => Self::Off,
            _ => Self::Auto,
        }
    }
}

/// `force_off` wins over `force_on`. Both flags together leave the mode off.
pub fn active(setting: Setting, term: Option<&str>, force_on: bool, force_off: bool) -> bool {
    if force_off {
        return false;
    }
    if force_on {
        return true;
    }
    match setting {
        Setting::On => true,
        Setting::Off => false,
        Setting::Auto => term == Some("vt100"),
    }
}

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chord {
    Menu,
    Help,
    Comment,
    LatchSelect,
    Dedent,
    LineStart,
    LineEnd,
    PageUp,
    PageDown,
    Redraw,
    NextTab,
}

/// Box drawing for Idun: `+` corners, `-` horizontal, `|` vertical.
pub const ASCII_BORDER: ratatui::symbols::border::Set = ratatui::symbols::border::Set {
    top_left: "+",
    top_right: "+",
    bottom_left: "+",
    bottom_right: "+",
    vertical_left: "|",
    vertical_right: "|",
    horizontal_top: "-",
    horizontal_bottom: "-",
};

pub fn chord(code: KeyCode, modifiers: KeyModifiers) -> Option<Chord> {
    let ctrl = modifiers == KeyModifiers::CONTROL;
    match (code, ctrl) {
        (KeyCode::Char('p'), true) => Some(Chord::Menu),
        (KeyCode::Char('g'), true) => Some(Chord::Help),
        (KeyCode::Char('k'), true) => Some(Chord::Comment),
        (KeyCode::Char('b'), true) => Some(Chord::LatchSelect),
        (KeyCode::Char('j'), true) => Some(Chord::Dedent),
        (KeyCode::Char('u'), true) => Some(Chord::LineStart),
        (KeyCode::Char('e'), true) => Some(Chord::LineEnd),
        (KeyCode::Char('t'), true) => Some(Chord::PageUp),
        (KeyCode::Char('d'), true) => Some(Chord::PageDown),
        (KeyCode::Char('l'), true) => Some(Chord::Redraw),
        (KeyCode::Char('r'), true) => Some(Chord::NextTab),
        _ => None,
    }
}

pub struct Input {
    pub held: Vec<u8>,
}

impl Input {
    pub fn new() -> Self {
        Self { held: Vec::new() }
    }

    pub fn flush(&mut self) -> Option<KeyEvent> {
        if self.held == [0x1b] {
            self.held.clear();
            Some(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        } else {
            None
        }
    }

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    fn map_byte(byte: u8) -> Option<KeyEvent> {
        match byte {
            0x08 => Some(Self::key(KeyCode::Backspace, KeyModifiers::NONE)),
            0x7f => Some(Self::key(KeyCode::Delete, KeyModifiers::NONE)),
            0x09 => Some(Self::key(KeyCode::Tab, KeyModifiers::NONE)),
            0x0d => Some(Self::key(KeyCode::Enter, KeyModifiers::NONE)),
            0x01..=0x1a => {
                let ch = (byte - 1 + b'a') as char;
                Some(Self::key(KeyCode::Char(ch), KeyModifiers::CONTROL))
            }
            0x20..=0x7e => Some(Self::key(KeyCode::Char(byte as char), KeyModifiers::NONE)),
            _ => None,
        }
    }

    fn arrow_code(prefix: u8, third: u8) -> Option<KeyCode> {
        match (prefix, third.to_ascii_lowercase()) {
            (b'[', b'a') | (b'O', b'a') => Some(KeyCode::Up),
            (b'[', b'b') | (b'O', b'b') => Some(KeyCode::Down),
            (b'[', b'c') | (b'O', b'c') => Some(KeyCode::Right),
            (b'[', b'd') | (b'O', b'd') => Some(KeyCode::Left),
            _ => None,
        }
    }

    pub fn push(&mut self, byte: u8) -> Vec<KeyEvent> {
        let mut out = Vec::new();

        if self.held.len() == 2 {
            let prefix = self.held[1];
            self.held.clear();
            if let Some(code) = Self::arrow_code(prefix, byte) {
                out.push(Self::key(code, KeyModifiers::NONE));
            }
            return out;
        }

        if self.held == [0x1b] {
            if byte == b'[' || byte == b'O' {
                self.held.push(byte);
                return out;
            }
            out.push(Self::key(KeyCode::Esc, KeyModifiers::NONE));
            self.held.clear();
            if byte == 0x1b {
                self.held.push(0x1b);
                return out;
            }
            if let Some(ev) = Self::map_byte(byte) {
                out.push(ev);
            }
            return out;
        }

        if byte == 0x1b {
            self.held.push(0x1b);
            return out;
        }

        if let Some(ev) = Self::map_byte(byte) {
            out.push(ev);
        }
        out
    }
}

use std::io::{self, Write};

use crossterm::cursor::MoveTo;
use crossterm::style::Print;
use crossterm::terminal::{self, Clear};
use crossterm::{execute, queue};
use ratatui::backend::{Backend, ClearType, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};
use ratatui::style::{Color, Style};

pub fn classic_fg(color: Color) -> &'static str {
    match color {
        Color::Reset => "39",
        Color::Black => "30",
        Color::Red => "31",
        Color::Green => "32",
        Color::Yellow => "33",
        Color::Blue => "34",
        Color::Magenta => "35",
        Color::Cyan => "36",
        Color::Gray => "37",
        Color::DarkGray => "90",
        Color::LightRed => "91",
        Color::LightGreen => "92",
        Color::LightYellow => "93",
        Color::LightBlue => "94",
        Color::LightMagenta => "95",
        Color::LightCyan => "96",
        Color::White => "97",
        Color::Rgb(_, _, _) | Color::Indexed(_) => "32",
    }
}

// Colors-screen wiring uses these in a follow-up task; unit tests cover them today.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdunColor {
    pub label: &'static str,
    pub color: Color,
    pub index: u8,
}

#[allow(dead_code)]
const fn idun_color(index: u8, label: &'static str, color: Color) -> IdunColor {
    IdunColor {
        label,
        color,
        index,
    }
}

#[allow(dead_code)]
pub const IDUN_COLORS: [IdunColor; 15] = [
    idun_color(0, "white", Color::White),
    idun_color(1, "light grey", Color::Gray),
    idun_color(2, "grey", Color::Cyan),
    idun_color(3, "dark grey", Color::DarkGray),
    idun_color(4, "light green", Color::LightGreen),
    idun_color(5, "green", Color::Green),
    idun_color(6, "light blue", Color::LightBlue),
    idun_color(7, "blue", Color::Blue),
    idun_color(8, "cyan", Color::LightCyan),
    idun_color(9, "yellow", Color::LightYellow),
    idun_color(10, "brown", Color::Yellow),
    idun_color(11, "orange", Color::Magenta),
    idun_color(12, "light red", Color::LightRed),
    idun_color(13, "red", Color::Red),
    idun_color(14, "purple", Color::LightMagenta),
];

#[allow(dead_code)]
pub fn parse_idun_color(name: &str) -> Option<IdunColor> {
    let key = name.trim().to_ascii_lowercase();
    IDUN_COLORS.iter().copied().find(|c| c.label == key)
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum IdunRole {
    Text = 0,
    Comment,
    Variable,
    Function,
    Keyword,
    Type,
    String,
    Number,
    Spelling,
    LineNumber,
    Status,
    Menu,
    Selection,
    Chrome,
}

#[allow(dead_code)]
impl IdunRole {
    pub const ALL: [IdunRole; 14] = [
        IdunRole::Text,
        IdunRole::Comment,
        IdunRole::Variable,
        IdunRole::Function,
        IdunRole::Keyword,
        IdunRole::Type,
        IdunRole::String,
        IdunRole::Number,
        IdunRole::Spelling,
        IdunRole::LineNumber,
        IdunRole::Status,
        IdunRole::Menu,
        IdunRole::Selection,
        IdunRole::Chrome,
    ];

    pub fn label(self) -> &'static str {
        match self {
            IdunRole::Text => "Text",
            IdunRole::Comment => "Comment",
            IdunRole::Variable => "Variable",
            IdunRole::Function => "Function",
            IdunRole::Keyword => "Keyword",
            IdunRole::Type => "Type",
            IdunRole::String => "String",
            IdunRole::Number => "Number",
            IdunRole::Spelling => "Spelling",
            IdunRole::LineNumber => "Line number",
            IdunRole::Status => "Status",
            IdunRole::Menu => "Menu",
            IdunRole::Selection => "Selection",
            IdunRole::Chrome => "Chrome",
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdunPalette {
    roles: [IdunColor; 14],
}

impl Default for IdunPalette {
    fn default() -> Self {
        Self::builtin()
    }
}

#[allow(dead_code)]
impl IdunPalette {
    pub fn builtin() -> Self {
        let pick = |label: &str| parse_idun_color(label).expect("builtin idun color");
        Self {
            roles: [
                pick("green"),
                pick("blue"),
                pick("yellow"),
                pick("light green"),
                pick("light green"),
                pick("light green"),
                pick("grey"),
                pick("grey"),
                pick("light red"),
                pick("green"),
                pick("white"),
                pick("white"),
                pick("white"),
                pick("green"),
            ],
        }
    }

    pub fn get(self, role: IdunRole) -> IdunColor {
        self.roles[role as usize]
    }

    pub fn set(&mut self, role: IdunRole, color: IdunColor) {
        self.roles[role as usize] = color;
    }

    pub fn style(self, role: IdunRole) -> Style {
        Style::default().fg(self.get(role).color)
    }

    pub fn cycle(&mut self, role: IdunRole, delta: i32) {
        let current = self.get(role).index as i32;
        let n = IDUN_COLORS.len() as i32;
        let next = (current + delta).rem_euclid(n) as usize;
        self.set(role, IDUN_COLORS[next]);
    }

    /// Eight syntax roles, 4 bits each. UI roles are paint-time and stay out.
    pub fn syntax_key(self) -> u64 {
        const SYNTAX: [IdunRole; 8] = [
            IdunRole::Text,
            IdunRole::Comment,
            IdunRole::Variable,
            IdunRole::Function,
            IdunRole::Keyword,
            IdunRole::Type,
            IdunRole::String,
            IdunRole::Number,
        ];
        let mut key = 0u64;
        for (i, role) in SYNTAX.iter().enumerate() {
            key |= u64::from(self.get(*role).index) << (i * 4);
        }
        key
    }
}

#[allow(dead_code)]
pub fn apply_idun_palette(theme: &mut crate::theme::Theme, palette: &IdunPalette) {
    let named = |role: IdunRole| color_def(palette.get(role).color);
    theme.editor_fg = named(IdunRole::Chrome);
    theme.header_fg = named(IdunRole::Menu);
    theme.status_fg = named(IdunRole::Status);
    theme.line_number_fg = named(IdunRole::LineNumber);
    let selection = named(IdunRole::Selection);
    theme.accent = selection.clone();
    theme.selection_bg = selection.clone();
    theme.cursor_fg = selection;
    theme.spell_error = named(IdunRole::Spelling);
    theme.keyword = named(IdunRole::Keyword);
    theme.type_name = named(IdunRole::Type);
    theme.string = named(IdunRole::String);
    theme.number = named(IdunRole::Number);
    theme.comment = named(IdunRole::Comment);
    theme.function = named(IdunRole::Function);
}

fn color_def(color: Color) -> crate::theme::ColorDef {
    let name = match color {
        Color::White => "white",
        Color::Gray => "gray",
        Color::Cyan => "cyan",
        Color::DarkGray => "darkgray",
        Color::LightGreen => "lightgreen",
        Color::Green => "green",
        Color::LightBlue => "lightblue",
        Color::Blue => "blue",
        Color::LightCyan => "lightcyan",
        Color::LightYellow => "lightyellow",
        Color::Yellow => "yellow",
        Color::Magenta => "magenta",
        Color::LightRed => "lightred",
        Color::Red => "red",
        Color::LightMagenta => "lightmagenta",
        _ => "green",
    };
    crate::theme::ColorDef::Named(name.to_string())
}

pub fn write_cells<'a, W, I>(writer: &mut W, cells: I) -> io::Result<()>
where
    W: Write,
    I: IntoIterator<Item = (u16, u16, &'a Cell)>,
{
    let mut fg = "";
    let mut bold = false;
    let mut last: Option<(u16, u16)> = None;
    for (x, y, cell) in cells {
        let continuous = matches!(last, Some((px, py)) if y == py && x == px + 1);
        if !continuous {
            write!(writer, "\u{1b}[{};{}H", y + 1, x + 1)?;
        }
        last = Some((x, y));
        let next_bold = cell.modifier.contains(ratatui::style::Modifier::BOLD);
        if next_bold != bold {
            writer.write_all(if next_bold { b"\x1b[1m" } else { b"\x1b[22m" })?;
            bold = next_bold;
        }
        let next_fg = classic_fg(cell.fg);
        if next_fg != fg {
            write!(writer, "\u{1b}[{next_fg}m")?;
            fg = next_fg;
        }
        writer.write_all(cell.symbol().as_bytes())?;
    }
    writer.write_all(b"\x1b[0m")?;
    Ok(())
}

/// Idun terminal backend: classic SGR foreground only, no 256/truecolor.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct AnsiBackend<W: Write> {
    writer: W,
    cursor: Position,
}

impl<W> AnsiBackend<W>
where
    W: Write,
{
    pub fn new(writer: W) -> Self {
        Self {
            writer,
            cursor: Position { x: 0, y: 0 },
        }
    }
}

impl<W> Write for AnsiBackend<W>
where
    W: Write,
{
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writer.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

impl<W> Backend for AnsiBackend<W>
where
    W: Write,
{
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        write_cells(&mut self.writer, content)
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        Ok(self.cursor)
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        let position = position.into();
        self.cursor = position;
        execute!(self.writer, MoveTo(position.x, position.y))
    }

    fn clear(&mut self) -> io::Result<()> {
        self.clear_region(ClearType::All)
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        execute!(
            self.writer,
            Clear(match clear_type {
                ClearType::All => terminal::ClearType::All,
                ClearType::AfterCursor => terminal::ClearType::FromCursorDown,
                ClearType::BeforeCursor => terminal::ClearType::FromCursorUp,
                ClearType::CurrentLine => terminal::ClearType::CurrentLine,
                ClearType::UntilNewLine => terminal::ClearType::UntilNewLine,
            })
        )
    }

    fn append_lines(&mut self, n: u16) -> io::Result<()> {
        for _ in 0..n {
            queue!(self.writer, Print("\n"))?;
        }
        self.writer.flush()
    }

    fn size(&self) -> io::Result<Size> {
        let (width, height) = terminal::size()?;
        Ok(Size { width, height })
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        let terminal::WindowSize {
            columns,
            rows,
            width,
            height,
        } = terminal::window_size()?;
        Ok(WindowSize {
            columns_rows: Size {
                width: columns,
                height: rows,
            },
            pixels: Size { width, height },
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::{active, chord, Input, Setting, ASCII_BORDER};
    use crossterm::event::{KeyCode, KeyModifiers};

    fn codes(bytes: &[u8]) -> Vec<(KeyCode, KeyModifiers)> {
        let mut input = Input::new();
        let mut out = Vec::new();
        for byte in bytes {
            out.extend(input.push(*byte));
        }
        out.into_iter()
            .map(|key| (key.code, key.modifiers))
            .collect()
    }

    #[test]
    fn ascii_border_uses_plus_dash_and_pipe() {
        let border = ASCII_BORDER;
        assert_eq!(border.top_left, "+");
        assert_eq!(border.top_right, "+");
        assert_eq!(border.bottom_left, "+");
        assert_eq!(border.bottom_right, "+");
        assert_eq!(border.vertical_left, "|");
        assert_eq!(border.vertical_right, "|");
        assert_eq!(border.horizontal_top, "-");
        assert_eq!(border.horizontal_bottom, "-");
    }

    #[test]
    fn auto_follows_term_vt100_only() {
        assert!(active(Setting::Auto, Some("vt100"), false, false));
        assert!(!active(Setting::Auto, Some("vt100-am"), false, false));
        assert!(!active(Setting::Auto, Some("xterm-256color"), false, false));
        assert!(!active(Setting::Auto, None, false, false));
    }

    #[test]
    fn config_and_flags_override_term() {
        assert!(active(Setting::On, Some("xterm-256color"), false, false));
        assert!(!active(Setting::Off, Some("vt100"), false, false));
        assert!(active(Setting::Off, Some("xterm-256color"), true, false));
        assert!(!active(Setting::On, Some("vt100"), false, true));
        assert!(!active(Setting::Auto, Some("vt100"), true, true));
    }

    #[test]
    fn parse_accepts_on_off_and_treats_the_rest_as_auto() {
        assert_eq!(Setting::parse("on"), Setting::On);
        assert_eq!(Setting::parse("off"), Setting::Off);
        assert_eq!(Setting::parse("auto"), Setting::Auto);
        assert_eq!(Setting::parse("yes"), Setting::Auto);
    }

    #[test]
    fn lowercase_and_uppercase_arrows() {
        assert_eq!(
            codes(b"\x1b[a\x1b[b\x1b[c\x1b[d\x1b[A\x1bOA"),
            vec![
                (KeyCode::Up, KeyModifiers::NONE),
                (KeyCode::Down, KeyModifiers::NONE),
                (KeyCode::Right, KeyModifiers::NONE),
                (KeyCode::Left, KeyModifiers::NONE),
                (KeyCode::Up, KeyModifiers::NONE),
                (KeyCode::Up, KeyModifiers::NONE),
            ]
        );
    }

    #[test]
    fn del_home_tab_and_ctrl_letters() {
        assert_eq!(
            codes(&[0x08, 0x7f, 0x09, 0x11, 0x13, 0x03]),
            vec![
                (KeyCode::Backspace, KeyModifiers::NONE),
                (KeyCode::Delete, KeyModifiers::NONE),
                (KeyCode::Tab, KeyModifiers::NONE),
                (KeyCode::Char('q'), KeyModifiers::CONTROL),
                (KeyCode::Char('s'), KeyModifiers::CONTROL),
                (KeyCode::Char('c'), KeyModifiers::CONTROL),
            ]
        );
    }

    #[test]
    fn lone_escape_flushes_and_a_following_letter_is_kept() {
        let mut input = Input::new();
        assert!(input.push(0x1b).is_empty());
        let esc = input.flush().expect("lone esc");
        assert_eq!(esc.code, KeyCode::Esc);
        assert_eq!(
            codes(b"\x1bz"),
            vec![
                (KeyCode::Esc, KeyModifiers::NONE),
                (KeyCode::Char('z'), KeyModifiers::NONE),
            ]
        );
    }

    #[test]
    fn a_broken_csi_is_dropped() {
        assert!(codes(b"\x1b[x").is_empty());
    }

    #[test]
    fn ansi_backend_tracks_set_cursor_position() {
        use ratatui::backend::Backend;
        use ratatui::layout::Position;
        let mut buf = Vec::new();
        let mut backend = super::AnsiBackend::new(&mut buf);
        assert_eq!(
            backend.get_cursor_position().unwrap(),
            Position { x: 0, y: 0 }
        );
        backend
            .set_cursor_position(Position { x: 5, y: 3 })
            .unwrap();
        assert_eq!(
            backend.get_cursor_position().unwrap(),
            Position { x: 5, y: 3 }
        );
    }

    #[test]
    fn ansi_backend_cursor_show_and_hide_write_nothing() {
        use ratatui::backend::Backend;
        let mut buf = Vec::new();
        let mut backend = super::AnsiBackend::new(&mut buf);
        backend.hide_cursor().unwrap();
        backend.show_cursor().unwrap();
        assert!(buf.is_empty());
    }

    #[test]
    fn classic_fg_is_the_spec_indexes() {
        use ratatui::style::Color;
        assert_eq!(super::classic_fg(Color::Green), "32");
        assert_eq!(super::classic_fg(Color::LightGreen), "92");
        assert_eq!(super::classic_fg(Color::Cyan), "36");
        assert_eq!(super::classic_fg(Color::Blue), "34");
        assert_eq!(super::classic_fg(Color::White), "97");
        assert_eq!(super::classic_fg(Color::LightRed), "91");
        assert_eq!(super::classic_fg(Color::Black), "30");
        assert_eq!(super::classic_fg(Color::Rgb(1, 2, 3)), "32");
        assert_eq!(super::classic_fg(Color::Indexed(15)), "32");
    }

    #[test]
    fn write_cells_emits_classic_sgr_only() {
        use ratatui::buffer::Cell;
        use ratatui::style::Color;
        let mut cell = Cell::default();
        cell.set_symbol("A");
        cell.fg = Color::White;
        cell.bg = Color::Black;
        let mut out = Vec::new();
        super::write_cells(&mut out, [(0, 0, &cell)]).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("\u{1b}[97m"), "{text}");
        assert!(text.contains('A'), "{text}");
        assert!(!text.contains("38;5"), "{text}");
        assert!(!text.contains("38;2"), "{text}");
        assert!(!text.contains("48;"), "{text}");
    }

    #[test]
    fn ctrl_r_is_next_tab() {
        use super::Chord;
        assert_eq!(
            chord(KeyCode::Char('r'), KeyModifiers::CONTROL),
            Some(Chord::NextTab)
        );
    }

    #[test]
    fn idun_colors_match_classic_fg_and_skip_black() {
        use super::{classic_fg, parse_idun_color, IDUN_COLORS};
        use ratatui::style::Color;
        assert_eq!(IDUN_COLORS.len(), 15);
        assert!(IDUN_COLORS.iter().all(|c| c.color != Color::Black));
        let expected = [
            ("white", "97", Color::White),
            ("light grey", "37", Color::Gray),
            ("grey", "36", Color::Cyan),
            ("dark grey", "90", Color::DarkGray),
            ("light green", "92", Color::LightGreen),
            ("green", "32", Color::Green),
            ("light blue", "94", Color::LightBlue),
            ("blue", "34", Color::Blue),
            ("cyan", "96", Color::LightCyan),
            ("yellow", "93", Color::LightYellow),
            ("brown", "33", Color::Yellow),
            ("orange", "35", Color::Magenta),
            ("light red", "91", Color::LightRed),
            ("red", "31", Color::Red),
            ("purple", "95", Color::LightMagenta),
        ];
        for (i, (label, sgr, color)) in expected.iter().enumerate() {
            assert_eq!(IDUN_COLORS[i].label, *label);
            assert_eq!(IDUN_COLORS[i].color, *color);
            assert_eq!(classic_fg(IDUN_COLORS[i].color), *sgr);
            assert_eq!(parse_idun_color(label), Some(IDUN_COLORS[i]));
        }
        assert_eq!(parse_idun_color("  Light Grey "), Some(IDUN_COLORS[1]));
        assert_eq!(parse_idun_color("light_grey"), None);
        assert_eq!(parse_idun_color("black"), None);
    }

    #[test]
    fn palette_defaults_cycle_and_do_not_use_bold() {
        use super::{parse_idun_color, IdunPalette, IdunRole};
        use ratatui::style::{Color, Modifier};
        let palette = IdunPalette::builtin();
        assert_eq!(palette.get(IdunRole::Text).label, "green");
        assert_eq!(palette.get(IdunRole::Comment).label, "blue");
        assert_eq!(palette.get(IdunRole::Variable).label, "yellow");
        assert_eq!(palette.get(IdunRole::Function).label, "light green");
        assert_eq!(palette.get(IdunRole::String).label, "grey");
        assert_eq!(palette.get(IdunRole::Spelling).label, "light red");
        assert_eq!(palette.get(IdunRole::Menu).label, "white");
        assert_eq!(palette.get(IdunRole::Chrome).label, "green");
        let style = palette.style(IdunRole::Keyword);
        assert_eq!(style.fg, Some(Color::LightGreen));
        assert!(style.bg.is_none());
        assert!(style.add_modifier.is_empty());
        assert!(!style.add_modifier.contains(Modifier::BOLD));
        let mut stepped = palette;
        stepped.set(IdunRole::Text, parse_idun_color("white").unwrap());
        stepped.cycle(IdunRole::Text, -1);
        assert_eq!(stepped.get(IdunRole::Text).label, "purple");
        stepped.cycle(IdunRole::Text, 1);
        assert_eq!(stepped.get(IdunRole::Text).label, "white");
        let before = stepped.syntax_key();
        stepped.set(IdunRole::Text, parse_idun_color("yellow").unwrap());
        assert_ne!(before, stepped.syntax_key());
    }

    #[test]
    fn apply_idun_palette_maps_roles_onto_theme_fields() {
        use super::{apply_idun_palette, parse_idun_color, IdunPalette, IdunRole};
        use crate::theme::Theme;
        use ratatui::style::Color;
        let mut theme = Theme::idun();
        let mut palette = IdunPalette::builtin();
        palette.set(IdunRole::Chrome, parse_idun_color("cyan").unwrap());
        palette.set(IdunRole::Menu, parse_idun_color("yellow").unwrap());
        palette.set(IdunRole::Text, parse_idun_color("red").unwrap());
        palette.set(IdunRole::Selection, parse_idun_color("light red").unwrap());
        apply_idun_palette(&mut theme, &palette);
        assert_eq!(Color::from(&theme.editor_fg), Color::LightCyan);
        assert_eq!(Color::from(&theme.header_fg), Color::LightYellow);
        assert_eq!(Color::from(&theme.accent), Color::LightRed);
        assert_eq!(Color::from(&theme.keyword), Color::LightGreen);
    }

    #[test]
    fn idun_chords_leave_the_existing_ctrl_keys_alone() {
        use super::Chord;
        assert_eq!(
            chord(KeyCode::Char('p'), KeyModifiers::CONTROL),
            Some(Chord::Menu)
        );
        assert_eq!(
            chord(KeyCode::Char('k'), KeyModifiers::CONTROL),
            Some(Chord::Comment)
        );
        assert_eq!(
            chord(KeyCode::Char('l'), KeyModifiers::CONTROL),
            Some(Chord::Redraw)
        );
        assert_eq!(chord(KeyCode::Char('q'), KeyModifiers::CONTROL), None);
        assert_eq!(chord(KeyCode::Char('s'), KeyModifiers::CONTROL), None);
        assert_eq!(chord(KeyCode::Char('p'), KeyModifiers::NONE), None);
        assert_eq!(
            chord(
                KeyCode::Char('p'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            ),
            None
        );
    }
}
