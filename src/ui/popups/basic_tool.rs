//! Renumber Lines and Compile to PRG. One dialog, two heights.
//!
//! Renumber is 62×9. Compile is 62×11. Idun uses the whole terminal.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::theme::Theme;
use crate::ui::button::{button_line, idun_button_line, ButtonRow};
use crate::ui::layout::{popup_lines, popup_text};
use crate::ui::text_field::{
    backspace_str, caret_cell_style, caret_in_field, contains_field, delete_str, field_spans,
    fitted_notice, insert_str, move_str, FieldBox,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BasicToolKind {
    Renumber,
    Compile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BasicToolFocus {
    File,
    Step,
    Strip,
    Primary,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasicToolState {
    pub kind: BasicToolKind,
    pub file: String,
    pub file_caret: usize,
    pub step: String,
    pub step_caret: usize,
    pub strip_rem: bool,
    pub focus: BasicToolFocus,
    pub notice: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldHit {
    File(usize),
    Step(usize),
    Yes,
    No,
}

const STEP_COLS: usize = 5;
const FILE_LABEL: &str = "File [";
const STEP_LABEL: &str = "Step [";

pub fn basic_tool_rect(area: Rect, kind: BasicToolKind, idun: bool) -> Rect {
    if idun {
        return area;
    }
    let height = match kind {
        BasicToolKind::Renumber => 9,
        BasicToolKind::Compile => 11,
    };
    let w = 62u16.min(area.width);
    let h = height.min(area.height);
    let x = area.width.saturating_sub(w) / 2;
    let y = area.height.saturating_sub(h) / 2;
    Rect::new(x, y, w, h)
}

pub fn button_labels(kind: BasicToolKind) -> [&'static str; 2] {
    let primary = match kind {
        BasicToolKind::Renumber => "[ Renumber ]",
        BasicToolKind::Compile => "[ Compile ]",
    };
    [primary, "[ Cancel ]"]
}

/// Footer button under the screen cell, if there is one.
pub fn button_at(popup: Rect, kind: BasicToolKind, x: u16, y: u16, idun: bool) -> Option<usize> {
    if y != button_row_y(popup, kind) {
        return None;
    }
    ButtonRow::button_x_ranges(popup, &button_labels(kind), idun)
        .iter()
        .position(|(start, end)| x >= *start && x < *end)
}

pub fn button_row_y(popup: Rect, kind: BasicToolKind) -> u16 {
    let row = match kind {
        BasicToolKind::Renumber => 5,
        BasicToolKind::Compile => 7,
    };
    popup.y.saturating_add(1).saturating_add(row)
}

pub fn step_field(popup: Rect, kind: BasicToolKind) -> FieldBox {
    let row = match kind {
        BasicToolKind::Renumber => 1,
        BasicToolKind::Compile => 2,
    };
    FieldBox {
        x: popup_text(popup)
            .x
            .saturating_add(STEP_LABEL.chars().count() as u16),
        y: popup.y.saturating_add(1).saturating_add(row),
        width: STEP_COLS,
    }
}

pub fn file_field(popup: Rect) -> FieldBox {
    let label = FILE_LABEL.chars().count();
    let text = popup_text(popup);
    FieldBox {
        x: text.x.saturating_add(label as u16),
        y: popup.y.saturating_add(2),
        width: (text.width as usize).saturating_sub(label + 1).max(1),
    }
}

pub fn strip_row_y(popup: Rect) -> u16 {
    popup.y.saturating_add(1).saturating_add(3)
}

/// Screen column of the Idun `>` in front of the selected Strip word.
pub fn strip_mark_x(popup: Rect, strip_rem: bool) -> u16 {
    let content = if strip_rem { 10 } else { 18 };
    popup_text(popup).x.saturating_add(content)
}

pub fn field_hit(popup: Rect, state: &BasicToolState, x: u16, y: u16) -> Option<FieldHit> {
    if state.kind == BasicToolKind::Compile {
        let file = file_field(popup);
        if contains_field(file, x, y) {
            let caret = caret_in_field(&state.file, state.file_caret, file, x);
            return Some(FieldHit::File(caret));
        }
        if y == strip_row_y(popup) {
            let (yes, no) = strip_word_ranges(popup);
            if x >= yes.0 && x < yes.1 {
                return Some(FieldHit::Yes);
            }
            if x >= no.0 && x < no.1 {
                return Some(FieldHit::No);
            }
        }
    }
    let step = step_field(popup, state.kind);
    if contains_field(step, x, y) {
        let caret = caret_in_field(&state.step, state.step_caret, step, x);
        return Some(FieldHit::Step(caret));
    }
    None
}

pub fn render(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    state: &BasicToolState,
    button_hover: Option<usize>,
    idun: bool,
) {
    let popup = basic_tool_rect(area, state.kind, idun);
    let title = match state.kind {
        BasicToolKind::Renumber => " Renumber ",
        BasicToolKind::Compile => " Compile to PRG ",
    };
    let mut block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .style(theme.editor_bg_style());
    if idun {
        block = block.border_set(crate::idun::ASCII_BORDER);
    }

    let text_style = Style::default().fg(Color::from(&theme.editor_fg));
    let caret = caret_cell_style(theme);
    let text_w = popup_text(popup).width as usize;
    let notice = Line::from(format!(
        "  {}",
        fitted_notice(&state.notice, text_w, if idun { '<' } else { '…' })
    ));
    let labels = button_labels(state.kind);
    let focused = match state.focus {
        BasicToolFocus::Primary => Some(0),
        BasicToolFocus::Cancel => Some(1),
        _ => None,
    };
    let buttons = if idun {
        idun_button_line(&labels, focused, theme)
    } else {
        button_line(&labels, button_hover.or(focused), popup.width, theme)
    };

    let lines = match state.kind {
        BasicToolKind::Renumber => vec![
            Line::from(""),
            step_line(state, text_style, caret),
            Line::from(""),
            notice,
            Line::from(""),
            buttons,
        ],
        BasicToolKind::Compile => vec![
            Line::from(""),
            file_line(popup, state, text_style, caret),
            step_line(state, text_style, caret),
            strip_line(state, idun, theme),
            Line::from(""),
            notice,
            Line::from(""),
            buttons,
        ],
    };

    f.render_widget(ratatui::widgets::Clear, popup);
    f.render_widget(block, popup);
    f.render_widget(Paragraph::new(lines).style(text_style), popup_lines(popup));
}

impl BasicToolState {
    pub fn cycle(&mut self, forward: bool) {
        let order: &[BasicToolFocus] = match self.kind {
            BasicToolKind::Renumber => &[
                BasicToolFocus::Step,
                BasicToolFocus::Primary,
                BasicToolFocus::Cancel,
            ],
            BasicToolKind::Compile => &[
                BasicToolFocus::File,
                BasicToolFocus::Step,
                BasicToolFocus::Strip,
                BasicToolFocus::Primary,
                BasicToolFocus::Cancel,
            ],
        };
        let idx = order
            .iter()
            .position(|item| *item == self.focus)
            .unwrap_or(0);
        let len = order.len();
        let next = if forward {
            (idx + 1) % len
        } else {
            (idx + len - 1) % len
        };
        self.focus = order[next];
    }

    pub fn nudge_button(&mut self, delta: i32) {
        let idx = match self.focus {
            BasicToolFocus::Primary => 0,
            BasicToolFocus::Cancel => 1,
            _ => return,
        };
        self.focus = if (idx + delta).rem_euclid(2) == 0 {
            BasicToolFocus::Primary
        } else {
            BasicToolFocus::Cancel
        };
    }

    pub fn toggle_strip(&mut self) {
        if self.focus == BasicToolFocus::Strip {
            self.strip_rem = !self.strip_rem;
        }
    }

    pub fn type_char(&mut self, ch: char) {
        let edited = match self.focus {
            BasicToolFocus::Step if ch.is_ascii_digit() => {
                insert_str(&mut self.step, &mut self.step_caret, &ch.to_string())
            }
            BasicToolFocus::File if !ch.is_control() => {
                insert_str(&mut self.file, &mut self.file_caret, &ch.to_string())
            }
            _ => false,
        };
        if edited {
            self.notice.clear();
        }
    }

    pub fn backspace(&mut self) {
        let edited = match self.focus {
            BasicToolFocus::Step => backspace_str(&mut self.step, &mut self.step_caret),
            BasicToolFocus::File => backspace_str(&mut self.file, &mut self.file_caret),
            _ => false,
        };
        if edited {
            self.notice.clear();
        }
    }

    pub fn delete_forward(&mut self) {
        let edited = match self.focus {
            BasicToolFocus::Step => delete_str(&mut self.step, self.step_caret),
            BasicToolFocus::File => delete_str(&mut self.file, self.file_caret),
            _ => false,
        };
        if edited {
            self.notice.clear();
        }
    }

    pub fn move_caret(&mut self, delta: i32) {
        match self.focus {
            BasicToolFocus::Step => move_str(&self.step, &mut self.step_caret, delta),
            BasicToolFocus::File => move_str(&self.file, &mut self.file_caret, delta),
            _ => {}
        }
    }

    pub fn caret_home(&mut self) {
        match self.focus {
            BasicToolFocus::Step => self.step_caret = 0,
            BasicToolFocus::File => self.file_caret = 0,
            _ => {}
        }
    }

    pub fn caret_end(&mut self) {
        match self.focus {
            BasicToolFocus::Step => self.step_caret = self.step.chars().count(),
            BasicToolFocus::File => self.file_caret = self.file.chars().count(),
            _ => {}
        }
    }

    pub fn paste(&mut self, text: &str) {
        let extra = match self.focus {
            BasicToolFocus::Step => text
                .chars()
                .filter(|ch| ch.is_ascii_digit())
                .collect::<String>(),
            BasicToolFocus::File => text
                .chars()
                .filter(|ch| !ch.is_control())
                .collect::<String>(),
            _ => return,
        };
        let edited = match self.focus {
            BasicToolFocus::Step => insert_str(&mut self.step, &mut self.step_caret, &extra),
            BasicToolFocus::File => insert_str(&mut self.file, &mut self.file_caret, &extra),
            _ => false,
        };
        if edited {
            self.notice.clear();
        }
    }
}

fn strip_word_ranges(popup: Rect) -> ((u16, u16), (u16, u16)) {
    let base = popup_text(popup).x;
    let yes = (base + 11, base + 18);
    let no = (base + 19, base + 25);
    (yes, no)
}

fn step_line(state: &BasicToolState, text_style: Style, caret: Style) -> Line<'static> {
    let mut spans = vec![Span::raw("  "), Span::styled(STEP_LABEL, text_style)];
    spans.extend(field_spans(
        &state.step,
        state.step_caret,
        state.focus == BasicToolFocus::Step,
        STEP_COLS,
        text_style,
        caret,
    ));
    spans.push(Span::styled("]", text_style));
    Line::from(spans)
}

fn file_line(
    popup: Rect,
    state: &BasicToolState,
    text_style: Style,
    caret: Style,
) -> Line<'static> {
    let field = file_field(popup);
    let mut spans = vec![Span::raw("  "), Span::styled(FILE_LABEL, text_style)];
    spans.extend(field_spans(
        &state.file,
        state.file_caret,
        state.focus == BasicToolFocus::File,
        field.width,
        text_style,
        caret,
    ));
    spans.push(Span::styled("]", text_style));
    Line::from(spans)
}

fn strip_line(state: &BasicToolState, idun: bool, theme: &Theme) -> Line<'static> {
    let dim = Style::default().fg(Color::from(&theme.editor_fg));
    let accent = if idun {
        Style::default().fg(Color::from(&theme.accent))
    } else {
        Style::default()
            .fg(Color::from(&theme.accent))
            .add_modifier(Modifier::BOLD)
    };
    let yes_style = if state.strip_rem { accent } else { dim };
    let no_style = if state.strip_rem { dim } else { accent };
    let focused = state.focus == BasicToolFocus::Strip;
    let mut spans = vec![Span::raw("  "), Span::styled("Strip REM", dim)];
    if idun && focused && state.strip_rem {
        spans.push(Span::raw(" "));
        spans.push(Span::styled(">", accent));
    } else {
        spans.push(Span::raw("  "));
    }
    spans.push(Span::styled("[ Yes ]", yes_style));
    if idun && focused && !state.strip_rem {
        spans.push(Span::styled(">", accent));
    } else {
        spans.push(Span::raw(" "));
    }
    spans.push(Span::styled("[ No ]", no_style));
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_rects_are_centered_and_idun_is_the_terminal() {
        let area = Rect::new(0, 0, 100, 40);
        let renumber = basic_tool_rect(area, BasicToolKind::Renumber, false);
        assert_eq!((renumber.width, renumber.height), (62, 9));
        assert_eq!(renumber.x, 19);
        assert_eq!(renumber.y, 15);
        let compile = basic_tool_rect(area, BasicToolKind::Compile, false);
        assert_eq!((compile.width, compile.height), (62, 11));
        assert_eq!(compile.x, 19);
        assert_eq!(compile.y, 14);

        let idun = Rect::new(0, 0, 80, 24);
        assert_eq!(basic_tool_rect(idun, BasicToolKind::Renumber, true), idun);
        assert_eq!(basic_tool_rect(idun, BasicToolKind::Compile, true), idun);
    }

    #[test]
    fn button_at_finds_both_buttons_and_nothing_between_them() {
        for kind in [BasicToolKind::Renumber, BasicToolKind::Compile] {
            let popup = basic_tool_rect(Rect::new(0, 0, 80, 24), kind, false);
            let y = button_row_y(popup, kind);
            let ranges = ButtonRow::button_x_ranges(popup, &button_labels(kind), false);
            assert_eq!(button_at(popup, kind, ranges[0].0, y, false), Some(0));
            assert_eq!(button_at(popup, kind, ranges[0].1, y, false), None);
            assert_eq!(button_at(popup, kind, ranges[1].1 - 1, y, false), Some(1));
            assert_eq!(button_at(popup, kind, ranges[1].0, y - 1, false), None);
        }
    }

    #[test]
    fn notice_keeps_the_right_end_and_adds_an_ellipsis() {
        assert_eq!(fitted_notice("abcdef", 6, '…'), "abcdef");
        assert_eq!(fitted_notice("abcdef", 4, '…'), "…def");
        assert_eq!(fitted_notice("", 4, '…'), "");
    }
}
