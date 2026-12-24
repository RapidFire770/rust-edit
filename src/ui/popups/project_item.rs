// Project browser actions. A right click opens the list of actions, and New
// folder, Copy, and Move ask for a path. Delete uses the confirm popup.
// The disk work is in `project_files.rs`.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;

use crate::project_tree::FlatRow;
use crate::theme::Theme;
use crate::ui::button::{button_line, idun_button_line, ButtonRow};
use crate::ui::layout::{popup_lines, popup_text};
use crate::ui::text_field::{
    backspace_str, caret_cell_style, delete_str, field_spans, fitted_notice, insert_str, move_str,
    FieldBox,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectOp {
    NewFolder,
    Copy,
    Move,
    Delete,
}

impl ProjectOp {
    /// Menu text, with the key that does the same in the project browser.
    fn menu_label(self) -> &'static str {
        match self {
            ProjectOp::NewFolder => "New folder (n)",
            ProjectOp::Copy => "Copy (c)",
            ProjectOp::Move => "Move or rename (m)",
            ProjectOp::Delete => "Delete (d)",
        }
    }
}

/// `None` is the project folder itself, which can only get a new folder.
pub fn ops_for(item: Option<&FlatRow>) -> &'static [ProjectOp] {
    use ProjectOp::*;
    match item {
        None => &[NewFolder],
        Some(row) if row.is_dir => &[NewFolder, Move, Delete],
        Some(_) => &[NewFolder, Copy, Move, Delete],
    }
}

/// Form focus. The buttons follow the text field.
pub const FOCUS_FIELD: usize = 0;
const FORM_STOPS: usize = 3;

#[derive(Debug, Clone)]
pub struct ProjectItemState {
    pub item: Option<FlatRow>,
    /// `None` while the list of actions is showing.
    pub op: Option<ProjectOp>,
    /// Row in the list of actions, or the focused part of the form.
    pub selected: usize,
    pub button_hover: Option<usize>,
    pub text: String,
    pub caret: usize,
    pub notice: String,
}

impl ProjectItemState {
    pub fn menu(item: Option<FlatRow>) -> Self {
        Self {
            item,
            op: None,
            selected: 0,
            button_hover: None,
            text: String::new(),
            caret: 0,
            notice: String::new(),
        }
    }

    pub fn form(item: Option<FlatRow>, op: ProjectOp, text: String) -> Self {
        Self {
            op: Some(op),
            caret: text.chars().count(),
            text,
            ..Self::menu(item)
        }
    }

    pub fn step(&mut self, delta: isize) {
        let count = match self.op {
            None => ops_for(self.item.as_ref()).len(),
            Some(_) => FORM_STOPS,
        };
        self.selected = (self.selected as isize + delta).rem_euclid(count as isize) as usize;
    }

    pub fn insert(&mut self, text: &str) {
        let text: String = text.chars().filter(|ch| !ch.is_control()).collect();
        if insert_str(&mut self.text, &mut self.caret, &text) {
            self.notice.clear();
        }
    }

    pub fn backspace(&mut self) {
        if backspace_str(&mut self.text, &mut self.caret) {
            self.notice.clear();
        }
    }

    pub fn delete_forward(&mut self) {
        if delete_str(&mut self.text, self.caret) {
            self.notice.clear();
        }
    }

    pub fn move_caret(&mut self, delta: i32) {
        move_str(&self.text, &mut self.caret, delta);
    }
}

pub fn popup_rect(area: Rect, state: &ProjectItemState, idun: bool) -> Rect {
    if idun {
        return area;
    }
    let (w, h) = match state.op {
        None => (34, ops_for(state.item.as_ref()).len() as u16 + 4),
        Some(_) => (62, 9),
    };
    let (w, h) = (w.min(area.width), h.min(area.height));
    Rect::new((area.width - w) / 2, (area.height - h) / 2, w, h)
}

/// Action under the screen row `y`.
pub fn menu_row_at(popup: Rect, state: &ProjectItemState, y: u16) -> Option<usize> {
    let row = y.checked_sub(popup.y + 2)? as usize;
    (row < ops_for(state.item.as_ref()).len()).then_some(row)
}

pub fn button_labels(op: ProjectOp) -> [&'static str; 2] {
    let primary = match op {
        ProjectOp::NewFolder => "[ Create ]",
        ProjectOp::Copy => "[ Copy ]",
        _ => "[ Move ]",
    };
    [primary, "[ Cancel ]"]
}

pub fn button_row_y(popup: Rect) -> u16 {
    popup.y + 6
}

pub fn button_at(popup: Rect, op: ProjectOp, x: u16, y: u16, idun: bool) -> Option<usize> {
    if y != button_row_y(popup) {
        return None;
    }
    ButtonRow::button_x_ranges(popup, &button_labels(op), idun)
        .iter()
        .position(|(start, end)| (*start..*end).contains(&x))
}

fn field_label(op: ProjectOp) -> &'static str {
    match op {
        ProjectOp::NewFolder => "Folder [",
        _ => "To [",
    }
}

pub fn text_field(popup: Rect, op: ProjectOp) -> FieldBox {
    let label = field_label(op).len();
    let text = popup_text(popup);
    FieldBox {
        x: text.x + label as u16,
        y: popup.y + 2,
        width: (text.width as usize).saturating_sub(label + 1).max(1),
    }
}

pub fn render(f: &mut Frame, area: Rect, theme: &Theme, state: &ProjectItemState, idun: bool) {
    let popup = popup_rect(area, state, idun);
    let text_w = popup_text(popup).width as usize;
    let name = state.item.as_ref().map_or("Project", |row| &row.name);
    let title = match state.op {
        Some(ProjectOp::NewFolder) => "New folder".to_string(),
        Some(ProjectOp::Copy) => format!("Copy {name}"),
        Some(_) => format!("Move {name}"),
        None => name.to_string(),
    };
    let clip = if idun { '>' } else { '…' };
    let title = crate::ui::side_panel::clip_text(&title, text_w, clip);
    let mut block = Block::default()
        .title(format!(" {title} "))
        .borders(Borders::ALL)
        .style(theme.editor_bg_style());
    if idun {
        block = block.border_set(crate::idun::ASCII_BORDER);
    }

    let plain = Style::default().fg(Color::from(&theme.editor_fg));
    let mut lines = vec![Line::from("")];
    match state.op {
        None => {
            let accent = Style::default()
                .fg(Color::from(&theme.accent))
                .add_modifier(Modifier::BOLD);
            for (row, op) in ops_for(state.item.as_ref()).iter().enumerate() {
                let (mark, style) = if row == state.selected {
                    ("> ", accent)
                } else {
                    ("  ", plain)
                };
                lines.push(Line::styled(format!("{mark}{}", op.menu_label()), style));
            }
        }
        Some(op) => {
            let mut field = vec![Span::raw("  "), Span::raw(field_label(op))];
            field.extend(field_spans(
                &state.text,
                state.caret,
                state.selected == FOCUS_FIELD,
                text_field(popup, op).width,
                plain,
                caret_cell_style(theme),
            ));
            field.push(Span::raw("]"));
            let labels = button_labels(op);
            let focused = state.selected.checked_sub(FOCUS_FIELD + 1);
            lines.extend([
                Line::from(field),
                Line::from(""),
                Line::from(format!(
                    "  {}",
                    fitted_notice(&state.notice, text_w, if idun { '<' } else { '…' })
                )),
                Line::from(""),
                if idun {
                    idun_button_line(&labels, focused, theme)
                } else {
                    let active = state.button_hover.or(focused);
                    button_line(&labels, active, popup.width, theme)
                },
            ]);
        }
    }

    f.render_widget(Clear, popup);
    f.render_widget(block, popup);
    f.render_widget(Paragraph::new(lines).style(plain), popup_lines(popup));
}
