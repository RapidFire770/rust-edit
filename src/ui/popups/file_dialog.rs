// Open / Save As popup. Sprint 1+.
//
// The dialog is a typed-path field with three footer buttons:
//   index 0 — Save / Open   (primary action)
//   index 1 — Browse        (opens the file-system browser popup)
//   index 2 — Cancel
//
// Activating Browse (1) does NOT close this dialog — `App::close_file_dialog`
// instead opens the browser on top of it, and confirming in the browser
// populates `file_path_input` here.

use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::theme::Theme;
use crate::ui::button::{idun_button_line, ButtonRow};
use crate::ui::layout::{popup_lines, popup_text};

/// Footer button labels in display order. Used by both the renderer and the
/// mouse hit-test so they always agree.
pub fn button_labels(is_save: bool) -> [&'static str; 3] {
    let action = if is_save { "[ Save ]" } else { "[ Open ]" };
    [action, "[ Browse ]", "[ Cancel ]"]
}

/// Popup width scales with the terminal: wide enough to be useful, never
/// overflowing. Kept in one place so the render and the mouse handler agree.
pub fn file_dialog_rect(area: Rect, idun: bool) -> Rect {
    if idun {
        return area;
    }
    // Up to ~80% of width, clamped to a sane min/max.
    let w = (area.width * 4 / 5).clamp(50, 90);
    let h = 10u16;
    let x = (area.width.saturating_sub(w)) / 2;
    let y = (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w.min(area.width), h.min(area.height))
}

/// Returns the screen y-coordinate of the button row in the file dialog popup.
/// The paragraph has 8 lines (indices 0–7), button is at index 6.
/// The Block border adds +1 to the y offset.
pub fn file_dialog_button_row(popup: Rect) -> u16 {
    popup.y + 1 + 6
}

pub fn render(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    is_save: bool,
    path_input: &str,
    message: &str,
    app: &crate::App,
) {
    let title = if is_save { " Save As " } else { " Open File " };
    let popup = file_dialog_rect(area, app.idun);

    let mut block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .style(theme.editor_bg_style());
    if app.idun {
        block = block.border_set(crate::idun::ASCII_BORDER);
    }

    let text_style = Style::default().fg(Color::from(&theme.editor_fg));
    let caret_style = crate::ui::text_field::caret_cell_style(theme);
    let field_w = (popup_text(popup).width as usize).saturating_sub(2).max(1);
    let mut path_spans = vec![Span::styled("  > ", text_style)];
    path_spans.extend(crate::ui::text_field::field_spans(
        path_input,
        path_input.chars().count(),
        true,
        field_w,
        text_style,
        caret_style,
    ));

    let labels = button_labels(is_save);

    let mut btn_row = ButtonRow::new(&labels);

    // `file_dialog_selected` is 0..=2; map directly onto the row.
    btn_row.select(Some(app.file_dialog_selected.min(2)));
    if let Some(hover_idx) = app.file_dialog_button_hover {
        btn_row.set_hover(Some(hover_idx));
    }

    let btn_line = if app.idun {
        idun_button_line(&labels, Some(app.file_dialog_selected.min(2)), theme)
    } else {
        btn_row.render(theme, popup.width)
    };

    let lines = vec![
        Line::from(""),
        Line::from("  Path:"),
        Line::from(path_spans),
        Line::from(""),
        Line::from(format!("  {message}")),
        Line::from(""),
        btn_line,
        Line::from(""),
    ];

    let para = Paragraph::new(lines).style(Style::default().fg(Color::from(&theme.editor_fg)));

    f.render_widget(ratatui::widgets::Clear, popup);
    f.render_widget(block, popup);
    f.render_widget(para, popup_lines(popup));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idun_file_dialog_rect_is_the_whole_terminal() {
        let area = Rect::new(0, 0, 80, 24);
        assert_eq!(file_dialog_rect(area, true), area);
        assert_ne!(file_dialog_rect(area, false), area);
    }
}
