// Unsaved changes, etc. Sprint 1+.

use ratatui::layout::Rect;
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::theme::Theme;
use crate::ui::button::{idun_button_line, ButtonGroup};
use crate::ui::layout::popup_lines;

pub const BUTTON_LABELS: [&str; 2] = ["[ Y ] Confirm", "[ N ] Cancel"];

/// Compute the centered popup rect for the given message, mirroring `render_confirm`.
/// Exposed so the mouse handler can hit-test the buttons against the same geometry.
pub fn confirm_rect(area: Rect, message: &str, idun: bool) -> Rect {
    if idun {
        return area;
    }
    let w = (message.chars().count() as u16 + 10).max(44);
    let h = 7u16;
    let x = (area.width.saturating_sub(w)) / 2;
    let y = (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w.min(area.width), h.min(area.height))
}

/// Returns the screen y-coordinate of the button row in the confirm popup.
/// The paragraph has 5 lines (indices 0–4), button is at index 3.
/// The Block border adds +1 to the y offset.
pub fn confirm_button_row(popup: Rect) -> u16 {
    popup.y + 1 + 3
}

pub fn render_confirm(f: &mut Frame, area: Rect, theme: &Theme, message: &str, app: &crate::App) {
    let popup = confirm_rect(area, message, app.idun);
    let mut block = Block::default()
        .title(" Confirm ")
        .borders(Borders::ALL)
        .style(theme.editor_bg_style());
    if app.idun {
        block = block.border_set(crate::idun::ASCII_BORDER);
    }

    let mut btn_group = ButtonGroup::new(BUTTON_LABELS);

    if app.confirm_selected == 0 {
        btn_group.left();
    } else {
        btn_group.right();
    }

    if let Some(hover_idx) = app.confirm_button_hover {
        btn_group.set_hover(Some(hover_idx));
    }

    let btn_line = if app.idun {
        idun_button_line(&BUTTON_LABELS, Some(app.confirm_selected), theme)
    } else {
        btn_group.render(theme, popup.width)
    };

    let lines = vec![
        ratatui::text::Line::from(""),
        ratatui::text::Line::from(format!("  {message}")),
        ratatui::text::Line::from(""),
        btn_line,
        ratatui::text::Line::from(""),
    ];

    let para = Paragraph::new(lines)
        .style(ratatui::style::Style::default().fg(ratatui::style::Color::from(&theme.editor_fg)));

    f.render_widget(ratatui::widgets::Clear, popup);
    f.render_widget(block, popup);
    f.render_widget(para, popup_lines(popup));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idun_confirm_rect_is_the_whole_terminal() {
        let area = Rect::new(0, 0, 80, 24);
        assert_eq!(confirm_rect(area, "Quit?", true), area);
        assert_ne!(confirm_rect(area, "Quit?", false), area);
    }
}
