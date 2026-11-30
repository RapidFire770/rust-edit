// Find / Replace bar or popup logic.
// Presentation + small state helpers.

#![allow(dead_code)]

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

/// Which element of the Find/Replace bar currently has focus.
///
/// The three-state model lets the user type any character (including `n`/`N`)
/// into the Query/Replace boxes, then Tab into `Command` mode to drive the
/// navigation/replace keys. While the bar is open the editor stays blocked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FindFocus {
    /// Typing characters edits the query string.
    #[default]
    Query,
    /// Typing characters edits the replace string.
    Replace,
    /// No input box focused; n/N/r/Enter/c/x/w drive nav & replace & options.
    Command,
}

impl FindFocus {
    /// Tab cycles Query → Replace → Command → Query.
    pub fn next(self) -> Self {
        match self {
            FindFocus::Query => FindFocus::Replace,
            FindFocus::Replace => FindFocus::Command,
            FindFocus::Command => FindFocus::Query,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FindState {
    pub query: String,
    pub replace: String,
    pub case_sensitive: bool,
    pub use_regex: bool,
    pub whole_word: bool,
    pub matches: Vec<std::ops::Range<usize>>, // actual matched byte ranges (for correct length with regex etc)
    pub current_match: usize,
    /// Which element of the bar has focus (3-state model).
    pub focus: FindFocus,
}

impl FindState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_active(&self) -> bool {
        !self.query.is_empty()
    }

    /// True when keystrokes should edit a text field rather than navigate.
    pub fn editing_text(&self) -> bool {
        matches!(self.focus, FindFocus::Query | FindFocus::Replace)
    }
}

pub(crate) fn find_field_spans(
    text: &str,
    focused: bool,
    width: usize,
    text_style: Style,
    caret_style: Style,
) -> Vec<Span<'static>> {
    crate::ui::text_field::field_spans(
        text,
        text.chars().count(),
        focused,
        width,
        text_style,
        caret_style,
    )
}

pub fn idun_find_hint() -> &'static str {
    "Tab: field  n/N: move  r: replace  Esc: close"
}

/// Columns for one Idun query or replace field.
///
/// The labels, both brackets, and the full hint have to finish by column 80
/// when the terminal is 80 wide. A longer value scrolls inside that width.
fn idun_field_cols(width: usize) -> usize {
    let chrome = " Find:".len() + " [".len() + "] ".len() + "Rep:".len() + " [".len() + "] ".len();
    let room = width.saturating_sub(chrome + idun_find_hint().chars().count());
    (room / 2).max(1)
}

fn idun_find_styles(theme: &crate::theme::Theme) -> (Style, Style, Style) {
    let chrome = Style::default().fg(Color::from(&theme.editor_fg));
    let focus = Style::default().fg(Color::from(&theme.accent));
    (chrome, chrome, focus)
}

fn find_chrome(theme: &crate::theme::Theme, idun: bool) -> Style {
    if idun {
        Style::default().fg(Color::from(&theme.editor_fg))
    } else {
        Style::default().bg(Color::Rgb(50, 50, 70)).fg(Color::White)
    }
}

fn bar_spans(
    state: &FindState,
    theme: &crate::theme::Theme,
    idun: bool,
    width: usize,
) -> Vec<Span<'static>> {
    let (bg, dim, accent) = if idun {
        idun_find_styles(theme)
    } else {
        (
            Style::default().bg(Color::Rgb(50, 50, 70)).fg(Color::White),
            Style::default()
                .bg(Color::Rgb(50, 50, 70))
                .fg(Color::Rgb(160, 160, 180)),
            Style::default()
                .bg(Color::Rgb(50, 50, 70))
                .fg(Color::Rgb(255, 180, 80))
                .add_modifier(Modifier::BOLD),
        )
    };
    let caret_style = crate::ui::text_field::caret_cell_style(theme);

    // Budget the query/replace fields to a fraction of the bar width so a long
    // query never pushes the toggles and hints off-screen (the bar scales with
    // the window size). Reserve columns for the fixed scaffolding.
    // Idun drops the match count and the c/x/w toggles so the hint finishes
    // inside 80 columns, and each field keeps a fixed width so typing scrolls.
    let w = width;
    let field_budget = if idun {
        idun_field_cols(w)
    } else {
        (w.saturating_sub(46) / 3).max(6)
    };

    let qstyle = if state.focus == FindFocus::Query {
        accent
    } else {
        bg
    };
    let rstyle = if state.focus == FindFocus::Replace {
        accent
    } else {
        bg
    };

    let mut spans: Vec<Span> = Vec::new();
    spans.push(Span::styled(" Find:", dim));
    spans.push(Span::styled(" [", qstyle));
    spans.extend(find_field_spans(
        &state.query,
        state.focus == FindFocus::Query,
        field_budget,
        qstyle,
        caret_style,
    ));
    spans.push(Span::styled("] ", qstyle));

    spans.push(Span::styled("Rep:", dim));
    spans.push(Span::styled(" [", rstyle));
    spans.extend(find_field_spans(
        &state.replace,
        state.focus == FindFocus::Replace,
        field_budget,
        rstyle,
        caret_style,
    ));
    spans.push(Span::styled("] ", rstyle));

    // Right-side focus/hint depends on mode. In Command mode the nav keys are live.
    // Idun uses one ASCII hint and leaves out the match count and toggles.
    // The « hints stay for a normal terminal.
    if idun {
        spans.push(Span::styled(idun_find_hint(), dim));
    } else {
        spans.push(Span::styled(
            format!("| {} matches ", state.matches.len()),
            bg,
        ));

        // Render each toggle on its own so an active one stands out (accent) while
        // inactive ones stay dim — makes the c/x/w options easier to discover.
        spans.push(Span::styled("| ", dim));
        for (ch, on, label) in [
            ('c', state.case_sensitive, "case "),
            ('x', state.use_regex, "regex "),
            ('w', state.whole_word, "word "),
        ] {
            let ch = if on { ch.to_ascii_uppercase() } else { ch };
            let style = if on { accent } else { dim };
            spans.push(Span::styled(format!("[{ch}]{label}"), style));
        }

        match state.focus {
            FindFocus::Query => {
                spans.push(Span::styled("« typing query — Tab=next  Esc=close ", dim))
            }
            FindFocus::Replace => {
                spans.push(Span::styled("« typing replace — Tab=cmd  Esc=close ", dim))
            }
            FindFocus::Command => spans.push(Span::styled(
                "« Cmd: n/N=nav  r/Enter=rep  Ctrl+A=all  c/x/w=opts  Tab=query  Esc ",
                accent,
            )),
        }
    }

    spans
}

pub fn render_bar(
    f: &mut Frame,
    area: Rect,
    state: &FindState,
    theme: &crate::theme::Theme,
    idun: bool,
) {
    let bar = Paragraph::new(Line::from(bar_spans(
        state,
        theme,
        idun,
        area.width as usize,
    )))
    .style(find_chrome(theme, idun));
    f.render_widget(bar, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Color;

    fn plain() -> Style {
        Style::default()
    }

    fn block() -> Style {
        Style::default().bg(Color::Red)
    }

    fn shown(spans: &[Span]) -> String {
        spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn idun_find_label_is_chrome_and_the_focused_field_is_selection() {
        use crate::theme::ColorDef;
        let mut theme = crate::theme::Theme::idun();
        theme.editor_fg = ColorDef::Named("cyan".to_string());
        theme.accent = ColorDef::Named("lightred".to_string());
        theme.status_fg = ColorDef::Named("white".to_string());
        let (bar, label, focused) = idun_find_styles(&theme);
        assert_eq!(bar.fg, Some(Color::Cyan));
        assert_eq!(label.fg, Some(Color::Cyan));
        assert_eq!(focused.fg, Some(Color::LightRed));

        let chrome = find_chrome(&theme, true);
        assert_eq!(chrome.fg, Some(Color::Cyan));
        assert_ne!(chrome.fg, Some(Color::White));
    }

    #[test]
    fn idun_find_hint_finishes_by_column_80() {
        let theme = crate::theme::Theme::default();
        let empty = shown(&bar_spans(&FindState::new(), &theme, true, 80));
        assert!(empty.ends_with(idun_find_hint()), "{empty}");
        assert!(empty.chars().count() <= 80, "{}", empty.chars().count());
        assert!(!empty.contains("matches"), "{empty}");
        assert!(!empty.contains('«'), "{empty}");

        let mut full = FindState::new();
        full.query = "q".repeat(80);
        full.replace = "r".repeat(80);
        let text = shown(&bar_spans(&full, &theme, true, 80));
        assert!(text.ends_with(idun_find_hint()), "{text}");
        assert!(
            text.chars().count() <= 80,
            "{text} {}",
            text.chars().count()
        );
        assert!(text.chars().filter(|ch| *ch == 'q').count() < 80);
    }

    #[test]
    fn idun_find_hint_is_one_line() {
        let hint = idun_find_hint();
        assert_eq!(hint, "Tab: field  n/N: move  r: replace  Esc: close");
        assert!(hint.chars().count() <= 80);
        assert!(!hint.contains('«'));
    }

    #[test]
    fn focused_query_ends_with_the_caret_cell() {
        let spans = find_field_spans("fn", true, 8, plain(), block());
        assert_eq!(shown(&spans), "fn ");
        assert_eq!(spans.last().unwrap().style.bg, Some(Color::Red));
    }

    #[test]
    fn unfocused_replace_keeps_the_cell_plain() {
        let spans = find_field_spans("fn", false, 8, plain(), block());
        assert_eq!(shown(&spans), "fn ");
        assert!(spans.iter().all(|s| s.style.bg.is_none()));
    }

    #[test]
    fn idun_find_bar_has_no_rgb() {
        let theme = crate::theme::Theme::idun();
        let chrome = find_chrome(&theme, true);
        assert!(chrome.bg.is_none());
        assert!(!matches!(chrome.fg, Some(Color::Rgb(_, _, _))));
        for span in bar_spans(&FindState::new(), &theme, true, 80) {
            assert!(span.style.bg.is_none(), "{span:?}");
            assert!(
                !matches!(span.style.fg, Some(Color::Rgb(_, _, _))),
                "{span:?}"
            );
            assert!(!span.style.add_modifier.contains(Modifier::BOLD));
            assert!(!span.style.add_modifier.contains(Modifier::ITALIC));
            assert!(!span.style.add_modifier.contains(Modifier::UNDERLINED));
            assert!(!span.style.add_modifier.contains(Modifier::REVERSED));
        }
    }
}
