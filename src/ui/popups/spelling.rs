// Spelling suggestion popup. State lives on `App`; this module paints and
// exposes the geometry the mouse handler hit-tests.

use std::ops::Range;

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;

use crate::theme::Theme;
use crate::ui::button::{button_line, footer_popup_width, idun_button_line, ButtonRow};
use crate::ui::layout::popup_lines;
use crate::App;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellingFocus {
    List,
    Buttons,
}

#[derive(Debug, Clone)]
pub struct SpellingState {
    pub word: String,
    pub range: Range<usize>,
    pub suggestions: Vec<String>,
    pub selected: usize,
    pub button: usize,
    pub focus: SpellingFocus,
    pub row_hover: Option<usize>,
    pub button_hover: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellingHit {
    Suggestion(usize),
    Button(usize),
    Inside,
    Outside,
}

pub fn footer_labels() -> [&'static str; 3] {
    ["[ Add word ]", "[ Ignore ]", "[ Cancel ]"]
}

fn content_rows(count: usize) -> u16 {
    count.max(1) as u16
}

pub fn spelling_rect(area: Rect, suggestions: &[String], idun: bool) -> Rect {
    if idun {
        return area;
    }
    let rows = content_rows(suggestions.len());
    let height = rows.saturating_add(6).min(area.height);
    let longest = suggestions
        .iter()
        .map(|word| word.chars().count())
        .max()
        .unwrap_or(0)
        .max("No suggestions".chars().count());
    let width = (longest as u16 + 6)
        .max(footer_popup_width(&footer_labels()))
        .min(72)
        .min(area.width.max(1));
    let x = area.width.saturating_sub(width) / 2;
    let y = area.height.saturating_sub(height) / 2;
    Rect::new(x, y, width, height)
}

pub fn suggestion_ys(popup: Rect, count: usize) -> Vec<u16> {
    (0..count).map(|index| popup.y + 2 + index as u16).collect()
}

pub fn footer_y(popup: Rect, count: usize) -> u16 {
    popup.y + content_rows(count) + 3
}

pub fn hit_test(area: Rect, suggestions: &[String], x: u16, y: u16, idun: bool) -> SpellingHit {
    let popup = spelling_rect(area, suggestions, idun);
    let inside = x >= popup.x
        && x < popup.x.saturating_add(popup.width)
        && y >= popup.y
        && y < popup.y.saturating_add(popup.height);
    if !inside {
        return SpellingHit::Outside;
    }
    if y == footer_y(popup, suggestions.len()) {
        let labels = footer_labels();
        let ranges = ButtonRow::button_x_ranges(popup, &labels, idun);
        if let Some(index) = ranges
            .iter()
            .position(|(start, end)| x >= *start && x < *end)
        {
            return SpellingHit::Button(index);
        }
        return SpellingHit::Inside;
    }
    for (index, row_y) in suggestion_ys(popup, suggestions.len())
        .into_iter()
        .enumerate()
    {
        if y == row_y {
            return SpellingHit::Suggestion(index);
        }
    }
    SpellingHit::Inside
}

fn title_for(word: &str, idun: bool) -> String {
    let full = format!(" Spelling: {word} ");
    if full.chars().count() <= 32 {
        full
    } else {
        let clip = if idun { '>' } else { '…' };
        let mut short: String = full.chars().take(31).collect();
        short.push(clip);
        short.push(' ');
        short
    }
}

pub fn render(f: &mut Frame, area: Rect, theme: &Theme, app: &App) {
    let Some(state) = &app.spelling else {
        return;
    };
    let popup = spelling_rect(area, &state.suggestions, app.idun);
    let accent = Style::default()
        .fg(Color::from(&theme.accent))
        .add_modifier(Modifier::BOLD);
    let dim = Style::default().fg(Color::from(&theme.editor_fg));
    let mut lines = vec![Line::from("")];
    if state.suggestions.is_empty() {
        lines.push(Line::from(Span::styled("  No suggestions", dim)));
    } else {
        for (index, word) in state.suggestions.iter().enumerate() {
            let hovered = state.row_hover == Some(index);
            let chosen = state.focus == SpellingFocus::List
                && state.row_hover.is_none()
                && state.selected == index;
            let active = hovered || chosen;
            let style = if active { accent } else { dim };
            let prefix = if active { "> " } else { "  " };
            lines.push(Line::from(vec![
                Span::styled(prefix, style),
                Span::styled(word.clone(), style),
            ]));
        }
    }
    lines.push(Line::from(""));
    let labels = footer_labels();
    let footer = if app.idun {
        let sel = (state.focus == SpellingFocus::Buttons).then_some(state.button);
        idun_button_line(&labels, sel, theme)
    } else {
        let active = state
            .button_hover
            .or((state.focus == SpellingFocus::Buttons).then_some(state.button));
        button_line(&labels, active, popup.width, theme)
    };
    lines.push(footer);

    let mut block = Block::default()
        .title(title_for(&state.word, app.idun))
        .borders(Borders::ALL)
        .style(theme.editor_bg_style());
    if app.idun {
        block = block.border_set(crate::idun::ASCII_BORDER);
    }
    f.render_widget(Clear, popup);
    f.render_widget(block, popup);
    f.render_widget(Paragraph::new(lines).style(dim), popup_lines(popup));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idun_spelling_rect_is_the_whole_terminal() {
        let area = Rect::new(0, 0, 80, 24);
        let suggestions = vec!["the".to_string()];
        assert_eq!(spelling_rect(area, &suggestions, true), area);
        assert_ne!(spelling_rect(area, &suggestions, false), area);
    }

    #[test]
    fn hit_test_finds_a_suggestion_and_each_button() {
        let area = Rect::new(0, 0, 80, 24);
        let suggestions = vec!["the".to_string(), "teh".to_string()];
        let popup = spelling_rect(area, &suggestions, false);
        let rows = suggestion_ys(popup, suggestions.len());
        assert_eq!(
            hit_test(area, &suggestions, popup.x + 4, rows[0], false),
            SpellingHit::Suggestion(0)
        );
        assert_eq!(
            hit_test(area, &suggestions, popup.x + 4, rows[1], false),
            SpellingHit::Suggestion(1)
        );
        let footer = footer_y(popup, suggestions.len());
        // Painted labels start after the border and the two leading spaces.
        let mut painted = popup.x + 3;
        for (index, label) in footer_labels().iter().enumerate() {
            let len = label.chars().count() as u16;
            assert_eq!(
                hit_test(area, &suggestions, painted, footer, false),
                SpellingHit::Button(index)
            );
            assert_eq!(
                hit_test(area, &suggestions, painted + len - 1, footer, false),
                SpellingHit::Button(index)
            );
            painted = painted + len + 3;
        }
        assert_eq!(
            hit_test(area, &suggestions, 0, 0, false),
            SpellingHit::Outside
        );
    }
}
