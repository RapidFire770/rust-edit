// Titled info popup (Word Count, format errors, …).

use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::Frame;

use crate::theme::Theme;
use crate::ui::layout::popup_text;

fn info_popup_rect(area: Rect, text: &str, idun: bool) -> Rect {
    if idun {
        return area;
    }
    let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
    let w = (longest.saturating_add(6).clamp(40, 72) as u16).min(area.width);
    let inner_w = (popup_text(Rect::new(0, 0, w, 3)).width as usize).max(1);
    let visual_rows: usize = text
        .lines()
        .map(|line| {
            let n = line.chars().count();
            if n == 0 {
                1
            } else {
                n.div_ceil(inner_w)
            }
        })
        .sum();
    let h = (visual_rows as u16 + 4).min(20);
    let x = (area.width.saturating_sub(w)) / 2;
    let y = (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w.min(area.width), h.min(area.height))
}

pub fn render(f: &mut Frame, area: Rect, theme: &Theme, title: &str, text: &str, idun: bool) {
    let mut block = Block::default()
        .title(format!(" {title} "))
        .borders(Borders::ALL)
        .style(theme.editor_bg_style());
    if idun {
        block = block.border_set(crate::idun::ASCII_BORDER);
    }

    let lines: Vec<Line> = text.lines().map(|l| Line::from(l.to_string())).collect();

    let para = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .style(Style::default().fg(Color::from(&theme.editor_fg)));

    let popup = info_popup_rect(area, text, idun);

    f.render_widget(ratatui::widgets::Clear, popup);
    f.render_widget(block, popup);
    let mut text_area = popup_text(popup);
    text_area.y += 1;
    text_area.height = text_area.height.saturating_sub(1);
    f.render_widget(para, text_area);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idun_info_popup_rect_is_the_whole_terminal() {
        let area = Rect::new(0, 0, 80, 24);
        assert_eq!(info_popup_rect(area, "rustfmt failed", true), area);
        assert_ne!(info_popup_rect(area, "rustfmt failed", false), area);
    }
}
