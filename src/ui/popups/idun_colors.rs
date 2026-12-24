use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::idun::{IdunRole, ASCII_BORDER};
use crate::ui::button::idun_button_line;
use crate::App;

pub const ROLE_ROWS: usize = IdunRole::ALL.len();

pub fn colors_rect(area: Rect) -> Rect {
    area
}

pub fn visible_roles(area: Rect) -> usize {
    let inner = area.height.saturating_sub(2) as usize;
    inner.saturating_sub(5).max(1)
}

pub fn role_scroll(selected: usize, visible: usize) -> usize {
    selected.saturating_sub(visible.saturating_sub(1))
}

pub fn role_y(popup: Rect, selected: usize, scroll: usize) -> u16 {
    popup.y + 1 + (selected - scroll) as u16
}

pub fn footer_y(popup: Rect) -> u16 {
    let shown = visible_roles(popup).min(ROLE_ROWS);
    popup.y + 1 + shown as u16 + 4
}

pub fn footer_labels() -> [&'static str; 3] {
    ["[ Save ]", "[ Reset ]", "[ Cancel ]"]
}

fn sample_syntax<'a>(app: &'a App) -> Line<'a> {
    let p = &app.idun_palette;
    let gap = || Span::raw("  ");
    Line::from(vec![
        gap(),
        Span::styled("text", p.style(IdunRole::Text)),
        gap(),
        Span::styled("// comment", p.style(IdunRole::Comment)),
        gap(),
        Span::styled("var", p.style(IdunRole::Variable)),
        gap(),
        Span::styled("fn()", p.style(IdunRole::Function)),
        gap(),
        Span::styled("key", p.style(IdunRole::Keyword)),
        gap(),
        Span::styled("Type", p.style(IdunRole::Type)),
        gap(),
        Span::styled("\"s\"", p.style(IdunRole::String)),
        gap(),
        Span::styled("42", p.style(IdunRole::Number)),
    ])
}

fn sample_ui<'a>(app: &'a App) -> Line<'a> {
    let p = &app.idun_palette;
    let gap = || Span::raw("  ");
    Line::from(vec![
        gap(),
        Span::styled("menu", p.style(IdunRole::Menu)),
        gap(),
        Span::styled("status", p.style(IdunRole::Status)),
        gap(),
        Span::styled("1234", p.style(IdunRole::LineNumber)),
        gap(),
        Span::styled("spell", p.style(IdunRole::Spelling)),
        gap(),
        Span::styled("select", p.style(IdunRole::Selection)),
        gap(),
        Span::styled("chrome", p.style(IdunRole::Chrome)),
    ])
}

pub fn render(f: &mut Frame, area: Rect, app: &App) {
    let popup = colors_rect(area);
    let palette = app.idun_palette;
    let chrome = palette.style(IdunRole::Chrome);
    let selection = palette.style(IdunRole::Selection);

    let block = Block::default()
        .title(" Colors ")
        .borders(Borders::ALL)
        .border_set(ASCII_BORDER)
        .style(app.theme.editor_bg_style());

    let visible = visible_roles(popup).min(ROLE_ROWS);
    let scroll = role_scroll(app.idun_color_row, visible);
    let list_focused = app.idun_color_footer.is_none();

    let mut lines: Vec<Line> = Vec::new();
    for row in scroll..scroll + visible {
        let role = IdunRole::ALL[row];
        let active = list_focused && row == app.idun_color_row;
        let row_style = if active { selection } else { chrome };
        let label = format!("{:14}", role.label());
        let color_label = palette.get(role).label;
        lines.push(Line::from(vec![
            Span::styled(if active { "> " } else { "  " }, row_style),
            Span::styled(label, row_style),
            Span::raw(" "),
            Span::styled(color_label, palette.style(role)),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(sample_syntax(app));
    lines.push(sample_ui(app));
    lines.push(Line::from(""));
    lines.push(idun_button_line(
        &footer_labels(),
        app.idun_color_footer,
        &app.theme,
    ));

    let para = Paragraph::new(lines).block(block).style(chrome);
    f.render_widget(ratatui::widgets::Clear, popup);
    f.render_widget(para, popup);
}
