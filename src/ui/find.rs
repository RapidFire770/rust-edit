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

fn idun_match_label(count: usize) -> String {
    format!("| {count} matches ")
}

/// Columns for one Idun query or replace field.
///
/// The labels, both brackets, and the match count finish on the first row.
/// A longer value scrolls inside that width.
fn idun_field_cols(width: usize, label_len: usize) -> usize {
    let chrome = " Find:".len() + " [".len() + "] ".len() + "Rep:".len() + " [".len() + "] ".len();
    let room = width.saturating_sub(chrome + label_len);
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

fn idun_field_row(
    state: &FindState,
    theme: &crate::theme::Theme,
    width: usize,
) -> Vec<Span<'static>> {
    let (chrome, _label, accent) = idun_find_styles(theme);
    let caret_style = crate::ui::text_field::caret_cell_style(theme);
    let label = idun_match_label(state.matches.len());
    let field_budget = idun_field_cols(width, label.chars().count());
    let qstyle = if state.focus == FindFocus::Query {
        accent
    } else {
        chrome
    };
    let rstyle = if state.focus == FindFocus::Replace {
        accent
    } else {
        chrome
    };

    let mut spans: Vec<Span> = Vec::new();
    spans.push(Span::styled(" Find:", chrome));
    spans.push(Span::styled(" [", qstyle));
    spans.extend(find_field_spans(
        &state.query,
        state.focus == FindFocus::Query,
        field_budget,
        qstyle,
        caret_style,
    ));
    spans.push(Span::styled("] ", qstyle));
    spans.push(Span::styled("Rep:", chrome));
    spans.push(Span::styled(" [", rstyle));
    spans.extend(find_field_spans(
        &state.replace,
        state.focus == FindFocus::Replace,
        field_budget,
        rstyle,
        caret_style,
    ));
    spans.push(Span::styled("] ", rstyle));
    spans.push(Span::styled(label, chrome));
    spans
}

fn idun_option_row(
    state: &FindState,
    theme: &crate::theme::Theme,
    width: usize,
) -> Vec<Span<'static>> {
    let (chrome, _label, accent) = idun_find_styles(theme);
    let mut spans = vec![Span::styled("| ", chrome)];
    for (ch, on, label) in [
        ('c', state.case_sensitive, "case "),
        ('x', state.use_regex, "regex "),
        ('w', state.whole_word, "word "),
    ] {
        let ch = if on { ch.to_ascii_uppercase() } else { ch };
        let style = if on { accent } else { chrome };
        spans.push(Span::styled(format!("[{ch}]{label}"), style));
    }
    let used: usize = spans.iter().map(|span| span.content.chars().count()).sum();
    let hint = idun_find_hint();
    let hint_len = hint.chars().count();
    if width >= used + hint_len {
        let gap = width - used - hint_len;
        if gap > 0 {
            spans.push(Span::styled(" ".repeat(gap), chrome));
        }
        let hint_style = if state.focus == FindFocus::Command {
            accent
        } else {
            chrome
        };
        spans.push(Span::styled(hint, hint_style));
    }
    spans
}

fn idun_bar_lines(
    state: &FindState,
    theme: &crate::theme::Theme,
    width: usize,
) -> [Vec<Span<'static>>; 2] {
    [
        idun_field_row(state, theme, width),
        idun_option_row(state, theme, width),
    ]
}

fn bar_spans(state: &FindState, theme: &crate::theme::Theme, width: usize) -> Vec<Span<'static>> {
    let bg = Style::default().bg(Color::Rgb(50, 50, 70)).fg(Color::White);
    let dim = Style::default()
        .bg(Color::Rgb(50, 50, 70))
        .fg(Color::Rgb(160, 160, 180));
    let accent = Style::default()
        .bg(Color::Rgb(50, 50, 70))
        .fg(Color::Rgb(255, 180, 80))
        .add_modifier(Modifier::BOLD);
    let caret_style = crate::ui::text_field::caret_cell_style(theme);

    // Budget the query/replace fields to a fraction of the bar width so a long
    // query never pushes the toggles and hints off-screen (the bar scales with
    // the window size). Reserve columns for the fixed scaffolding.
    let field_budget = (width.saturating_sub(46) / 3).max(6);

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
        FindFocus::Query => spans.push(Span::styled("« typing query — Tab=next  Esc=close ", dim)),
        FindFocus::Replace => {
            spans.push(Span::styled("« typing replace — Tab=cmd  Esc=close ", dim))
        }
        FindFocus::Command => spans.push(Span::styled(
            "« Cmd: n/N=nav  r/Enter=rep  Ctrl+A=all  c/x/w=opts  Tab=query  Esc ",
            accent,
        )),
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
    let lines = if idun {
        idun_bar_lines(state, theme, area.width as usize)
            .into_iter()
            .map(Line::from)
            .collect::<Vec<_>>()
    } else {
        vec![Line::from(bar_spans(state, theme, area.width as usize))]
    };
    let bar = Paragraph::new(lines).style(find_chrome(theme, idun));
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
    fn idun_find_bar_fits_toggles_and_the_match_count_on_80() {
        let theme = crate::theme::Theme::idun();
        let empty = idun_bar_lines(&FindState::new(), &theme, 80);
        let row1 = shown(&empty[0]);
        let row2 = shown(&empty[1]);
        assert!(row1.ends_with("| 0 matches "), "{row1}");
        assert!(row1.chars().count() <= 80, "{row1}");
        assert_eq!(
            row2,
            format!(
                "| [c]case [x]regex [w]word {}{}",
                " ".repeat(8),
                idun_find_hint()
            )
        );
        assert!(!row1.contains('«') && !row2.contains('«'), "{row1} {row2}");

        let mut full = FindState::new();
        full.query = "q".repeat(80);
        full.replace = "r".repeat(80);
        full.matches = vec![0..1; 1000];
        let wide = idun_bar_lines(&full, &theme, 80);
        let wide1 = shown(&wide[0]);
        assert!(wide1.ends_with("| 1000 matches "), "{wide1}");
        assert!(wide1.chars().count() <= 80, "{wide1}");
        // Budget is 23 columns, and the caret cell takes the last one.
        assert_eq!(wide1.chars().filter(|ch| *ch == 'q').count(), 22, "{wide1}");
        assert_eq!(wide1.chars().filter(|ch| *ch == 'r').count(), 22, "{wide1}");
        assert!(shown(&wide[1]).ends_with(idun_find_hint()));
        assert!(shown(&wide[1]).chars().count() <= 80);

        let mut on = FindState::new();
        on.case_sensitive = true;
        on.use_regex = true;
        on.whole_word = true;
        let flags = shown(&idun_bar_lines(&on, &theme, 80)[1]);
        assert!(flags.contains("[C]case [X]regex [W]word"), "{flags}");
        assert!(flags.chars().count() <= 80, "{flags}");

        let narrow = shown(&idun_bar_lines(&FindState::new(), &theme, 71)[1]);
        assert!(narrow.contains("[c]case [x]regex [w]word"), "{narrow}");
        assert!(!narrow.contains("Tab:"), "{narrow}");
        assert!(narrow.chars().count() <= 71, "{narrow}");
    }

    #[test]
    fn idun_active_toggles_use_selection_and_the_command_hint_does_too() {
        use crate::theme::ColorDef;
        let mut theme = crate::theme::Theme::idun();
        theme.editor_fg = ColorDef::Named("cyan".to_string());
        theme.accent = ColorDef::Named("lightred".to_string());

        let mut on = FindState::new();
        on.case_sensitive = true;
        on.whole_word = true;
        on.focus = FindFocus::Command;
        let command = idun_bar_lines(&on, &theme, 80);
        let case = command[1]
            .iter()
            .find(|span| span.content.contains("[C]case"))
            .unwrap();
        let regex = command[1]
            .iter()
            .find(|span| span.content.contains("[x]regex"))
            .unwrap();
        let word = command[1]
            .iter()
            .find(|span| span.content.contains("[W]word"))
            .unwrap();
        let hint = command[1]
            .iter()
            .find(|span| span.content.as_ref() == idun_find_hint())
            .unwrap();
        assert_eq!(case.style.fg, Some(Color::LightRed));
        assert_eq!(word.style.fg, Some(Color::LightRed));
        assert_eq!(regex.style.fg, Some(Color::Cyan));
        assert_eq!(hint.style.fg, Some(Color::LightRed));

        let count = command[0]
            .iter()
            .find(|span| span.content.contains("matches"))
            .unwrap();
        assert_eq!(count.style.fg, Some(Color::Cyan));

        let mut typing = FindState::new();
        typing.focus = FindFocus::Replace;
        let idle = idun_bar_lines(&typing, &theme, 80);
        let hint = idle[1]
            .iter()
            .find(|span| span.content.as_ref() == idun_find_hint())
            .unwrap();
        assert_eq!(hint.style.fg, Some(Color::Cyan));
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
        for line in idun_bar_lines(&FindState::new(), &theme, 80) {
            for span in line {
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
}
