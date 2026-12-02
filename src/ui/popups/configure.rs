// "Configure" popup — editable non-theme settings (tab size, word wrap, line
// numbers, mouse input). Live-applied + persisted on every change.
//
// Layout follows the confirm-popup convention: state lives on `App`, this
// module only renders, and a public `configure_rect` helper is reused by the
// mouse handler so hit-testing agrees with the drawn geometry (AGENTS §6).

#![allow(dead_code)]

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::theme::Theme;
use crate::ui::button::idun_button_line;
use crate::App;

/// Number of editable rows. Kept in sync with the match arms in
/// `App::configure_adjust` and the render loop below.
pub const ROW_COUNT: usize = 6;

// Row indices — single source of truth so App + render + mouse agree.
pub const ROW_TAB_SIZE: usize = 0;
pub const ROW_WORD_WRAP: usize = 1;
pub const ROW_LINE_NUMBERS: usize = 2;
pub const ROW_AUTO_RELOAD: usize = 3;
pub const ROW_SPELLCHECK: usize = 4;
pub const ROW_SYNTAX: usize = 5;

/// Inner content height of the popup (title + blank + 6 rows + blank + footer).
pub const POPUP_W: u16 = 46;
pub const POPUP_H: u16 = 12;

// Row content geometry, shared by the render loop and the mouse hit-test so
// they cannot drift apart. Each row is: prefix + padded label + value.
const PREFIX_LEN: u16 = 2; // "> " (active) / "  " (inactive)
const LABEL_LEN: u16 = 19; // fixed padded label width ("Syntax highlighting")
                           // The tab-size value is "< N >" (N is 1..=8, always one digit). Offsets from
                           // the value's start column.
const TAB_DEC_OFFSET: u16 = 0; // "<"
const TAB_INC_OFFSET: u16 = 4; // ">"

/// Centered popup rect. Exposed for the mouse handler.
pub fn configure_rect(area: Rect, idun: bool) -> Rect {
    if idun {
        return area;
    }
    let x = (area.width.saturating_sub(POPUP_W)) / 2;
    let y = (area.height.saturating_sub(POPUP_H)) / 2;
    Rect::new(x, y, POPUP_W.min(area.width), POPUP_H.min(area.height))
}

/// Footer button labels (used by both render and the mouse hit-test).
pub fn footer_labels() -> [&'static str; 2] {
    ["[ Enter=Toggle ]", "[ Esc=Close ]"]
}

/// Screen y of the footer button row, given the popup rect.
pub fn footer_row_y(popup: Rect) -> u16 {
    // border + "Settings" + blank + 6 rows + blank. Footer is the next row.
    popup.y + 10
}

/// Inner-row y positions (absolute screen coords) for each editable row, so the
/// mouse handler can hit-test without re-deriving the layout.
pub fn row_ys(popup: Rect) -> [u16; ROW_COUNT] {
    let start = popup.y + 1 + 1 + 1;
    [start, start + 1, start + 2, start + 3, start + 4, start + 5]
}

/// Screen x of the tab-size row's "<" (decrease) and ">" (increase) arrows.
/// Returns `(decrease_x, increase_x)`.
pub fn tab_size_arrow_xs(popup: Rect) -> (u16, u16) {
    let inner_x = popup.x + 1; // 1-cell border
    let value_x = inner_x + PREFIX_LEN + LABEL_LEN;
    (value_x + TAB_DEC_OFFSET, value_x + TAB_INC_OFFSET)
}

pub fn render(f: &mut Frame, area: Rect, theme: &Theme, app: &App) {
    let popup = configure_rect(area, app.idun);
    let mut block = Block::default()
        .title("Configure")
        .borders(Borders::ALL)
        .style(theme.editor_bg_style());
    if app.idun {
        block = block.border_set(crate::idun::ASCII_BORDER);
    }

    let accent = if app.idun {
        Style::default().fg(Color::from(&theme.accent))
    } else {
        Style::default()
            .fg(Color::from(&theme.accent))
            .add_modifier(Modifier::BOLD)
    };
    let dim = Style::default().fg(Color::from(&theme.editor_fg));
    let dim_italic = Style::default()
        .fg(Color::from(&theme.editor_fg))
        .add_modifier(Modifier::DIM);

    // Build the four rows. Each row: label (left), value (right). The selected
    // or hovered row is rendered with the accent style; the value cell is what
    // the mouse click handler targets for toggles/steppers.
    let cfg = &app.config;
    let rows: [(String, String); ROW_COUNT] = [
        ("Tab size".to_string(), format!("< {} >", cfg.tab_size)),
        (
            "Word wrap".to_string(),
            if cfg.word_wrap { "[x]" } else { "[ ]" }.to_string(),
        ),
        (
            "Line numbers".to_string(),
            if cfg.show_line_numbers { "[x]" } else { "[ ]" }.to_string(),
        ),
        (
            "Auto-reload all".to_string(),
            if cfg.auto_reload_all { "[x]" } else { "[ ]" }.to_string(),
        ),
        (
            "Spellcheck".to_string(),
            if cfg.spellcheck { "[x]" } else { "[ ]" }.to_string(),
        ),
        (
            "Syntax highlighting".to_string(),
            if cfg.syntax_highlighting {
                "[x]"
            } else {
                "[ ]"
            }
            .to_string(),
        ),
    ];

    let mut lines: Vec<Line> = Vec::with_capacity(8);
    lines.push(Line::from(Span::styled("Settings (live)", dim_italic)));
    lines.push(Line::from(""));

    for (i, (label, value)) in rows.iter().enumerate() {
        let active = i == app.configure_selected || app.configure_row_hover == Some(i);
        let label_style = if active { accent } else { dim };
        let value_style = if active { accent } else { dim };
        // Pad label to align the value column at a fixed x.
        let label_padded = format!("{:width$}", label, width = LABEL_LEN as usize);
        lines.push(Line::from(vec![
            Span::styled(if active { "> " } else { "  " }, label_style),
            Span::styled(label_padded, label_style),
            Span::styled(value.clone(), value_style),
        ]));
    }

    lines.push(Line::from(""));

    // Footer button row.
    let labels = footer_labels();
    let footer = if app.idun {
        idun_button_line(&labels, None, theme)
    } else {
        let mut spans: Vec<Span> = Vec::new();
        spans.push(Span::raw("  "));
        for (i, l) in labels.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw("   "));
            }
            let hovered = app.configure_button_hover == Some(i);
            let style = if hovered { accent } else { dim };
            spans.push(Span::styled(*l, style));
        }
        Line::from(spans)
    };
    lines.push(footer);

    let para = Paragraph::new(lines).block(block).style(dim);

    f.render_widget(ratatui::widgets::Clear, popup);
    f.render_widget(para, popup);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syntax_row_is_last_and_the_popup_is_one_row_taller() {
        assert_eq!(ROW_COUNT, 6);
        assert_eq!(ROW_SYNTAX, 5);
        assert_eq!(LABEL_LEN, 19);
        assert_eq!(POPUP_H, 12);
        assert!("Syntax highlighting".chars().count() <= LABEL_LEN as usize);
        let popup = Rect::new(10, 2, POPUP_W, POPUP_H);
        let ys = row_ys(popup);
        assert_eq!(ys[ROW_SYNTAX], ys[ROW_SPELLCHECK] + 1);
        assert_eq!(footer_row_y(popup), popup.y + 10);
    }

    #[test]
    fn idun_configure_rect_is_the_whole_terminal() {
        let area = Rect::new(0, 0, 80, 24);
        assert_eq!(configure_rect(area, true), area);
        assert_ne!(configure_rect(area, false), area);
    }
}
