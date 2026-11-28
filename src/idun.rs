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
