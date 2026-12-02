//! Go to Line bar. One row, one number, sharing the find bar's slot.

#![allow(dead_code)]

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::theme::Theme;

const FIELD_COLS: usize = 8;
const LABEL: &str = " Go to line: ";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GotoState {
    pub input: String,
    pub rejected: bool,
}

/// 1-based line, or `None` for empty, non-digits, `0`, or a value past `usize`.
pub fn parse_line(input: &str) -> Option<usize> {
    if input.is_empty() || !input.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: usize = input.parse().ok()?;
    (n > 0).then_some(n)
}

/// Columns of `[ Go ]`. Half-open, clamped to `width`.
pub fn go_button_range(width: usize) -> std::ops::Range<usize> {
    let start = LABEL.chars().count() + 1 + FIELD_COLS + 1 + 1;
    let end = start + "[ Go ]".chars().count();
    start.min(width)..end.min(width)
}

fn field_cells(input: &str, field_style: Style, caret_style: Style) -> Vec<Span<'static>> {
    let mut spans = crate::ui::text_field::field_spans(
        input,
        input.chars().count(),
        true,
        FIELD_COLS,
        field_style,
        caret_style,
    );
    let used: usize = spans.iter().map(|span| span.content.chars().count()).sum();
    if used < FIELD_COLS {
        spans.push(Span::styled(" ".repeat(FIELD_COLS - used), field_style));
    }
    spans
}

pub fn bar_line(
    state: &GotoState,
    theme: &Theme,
    idun: bool,
    go_hover: bool,
) -> Vec<Span<'static>> {
    let (label_style, field_style, button_style, notice_style) = if idun {
        let chrome = Style::default().fg(Color::from(&theme.editor_fg));
        let accent = Style::default().fg(Color::from(&theme.accent));
        let button = if go_hover { accent } else { chrome };
        (chrome, accent, button, chrome)
    } else {
        let dim = Style::default()
            .bg(Color::Rgb(50, 50, 70))
            .fg(Color::Rgb(160, 160, 180));
        let accent = Style::default()
            .bg(Color::Rgb(50, 50, 70))
            .fg(Color::Rgb(255, 180, 80))
            .add_modifier(Modifier::BOLD);
        let plain = Style::default().bg(Color::Rgb(50, 50, 70)).fg(Color::White);
        let button = if go_hover { accent } else { plain };
        (dim, accent, button, dim)
    };
    let caret = crate::ui::text_field::caret_cell_style(theme);
    let mut spans = vec![
        Span::styled(LABEL, label_style),
        Span::styled("[", field_style),
    ];
    spans.extend(field_cells(&state.input, field_style, caret));
    spans.push(Span::styled("]", field_style));
    spans.push(Span::styled(" ", label_style));
    spans.push(Span::styled("[ Go ]", button_style));
    if state.rejected {
        spans.push(Span::styled(" No such line", notice_style));
    }
    spans
}

pub fn render_bar(
    f: &mut Frame,
    area: Rect,
    state: &GotoState,
    theme: &Theme,
    idun: bool,
    go_hover: bool,
) {
    let chrome = if idun {
        Style::default().fg(Color::from(&theme.editor_fg))
    } else {
        Style::default().bg(Color::Rgb(50, 50, 70)).fg(Color::White)
    };
    let line = Line::from(bar_line(state, theme, idun, go_hover));
    f.render_widget(Paragraph::new(line).style(chrome), area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Color;

    fn shown(spans: &[ratatui::text::Span]) -> String {
        spans.iter().map(|span| span.content.as_ref()).collect()
    }

    #[test]
    fn parse_line_accepts_a_one_based_number() {
        assert_eq!(parse_line("1"), Some(1));
        assert_eq!(parse_line("007"), Some(7));
        assert_eq!(parse_line(""), None);
        assert_eq!(parse_line("0"), None);
        assert_eq!(parse_line("12a"), None);
        assert_eq!(parse_line(&"9".repeat(40)), None);
    }

    #[test]
    fn go_button_is_columns_24_through_29() {
        assert_eq!(" Go to line: ".chars().count(), 13);
        assert_eq!("[ Go ]".chars().count(), 6);
        assert_eq!(go_button_range(80), 24..30);
        assert_eq!(go_button_range(26), 24..26);
        assert_eq!(go_button_range(20), 20..20);
    }

    #[test]
    fn row_pads_the_field_and_hides_the_notice_until_rejected() {
        let theme = crate::theme::Theme::default();
        let idle = GotoState {
            input: "120".into(),
            rejected: false,
        };
        let text = shown(&bar_line(&idle, &theme, false, false));
        assert!(text.starts_with(" Go to line: [120"), "{text}");
        assert!(text.contains("] [ Go ]"), "{text}");
        assert!(!text.contains("No such line"), "{text}");
        let open = text.find('[').unwrap();
        let close = text.find(']').unwrap();
        assert_eq!(close - open - 1, 8, "{text}");

        let bad = GotoState {
            input: "6".into(),
            rejected: true,
        };
        let text = shown(&bar_line(&bad, &theme, false, false));
        assert!(text.contains("] [ Go ] No such line"), "{text}");
    }

    #[test]
    fn idun_row_has_no_rgb_and_hover_uses_the_accent() {
        let theme = crate::theme::Theme::idun();
        let state = GotoState {
            input: String::new(),
            rejected: false,
        };
        for span in bar_line(&state, &theme, true, false) {
            assert!(span.style.bg.is_none(), "{span:?}");
            assert!(
                !matches!(span.style.fg, Some(Color::Rgb(_, _, _))),
                "{span:?}"
            );
        }
        let hovered = bar_line(&state, &theme, false, true);
        let button = hovered
            .iter()
            .find(|span| span.content.as_ref() == "[ Go ]")
            .unwrap();
        assert_eq!(button.style.fg, Some(Color::Rgb(255, 180, 80)));
        let idle = bar_line(&state, &theme, false, false);
        let button = idle
            .iter()
            .find(|span| span.content.as_ref() == "[ Go ]")
            .unwrap();
        assert_eq!(button.style.fg, Some(Color::White));
    }
}
