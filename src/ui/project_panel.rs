// Project-tree rows. Geometry and hit-testing stay in `side_panel`.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::project_tree::FlatRow;
use crate::theme::Theme;
use crate::ui::side_panel::{self, header_label, panel_geom, PanelNav, Side};

pub fn project_row_text(row: &FlatRow, width: usize) -> String {
    project_row_text_clip(row, width, '…')
}

fn project_row_text_clip(row: &FlatRow, width: usize, clip: char) -> String {
    if width == 0 {
        return String::new();
    }
    let indent = "  ".repeat(row.depth);
    let marker = if row.is_dir {
        if row.expanded {
            "- "
        } else {
            "+ "
        }
    } else {
        "  "
    };
    let prefix = format!("{indent}{marker}");
    let prefix_cols = prefix.chars().count();
    if prefix_cols >= width {
        return side_panel::clip_text(&prefix, width, clip);
    }
    let mut name = row.name.clone();
    if row.is_dir {
        name.push('/');
    }
    let room = width - prefix_cols;
    format!("{prefix}{}", side_panel::clip_text(&name, room, clip))
}

pub struct ProjectView<'a> {
    pub side: Side,
    pub title: &'a str,
    pub rows: &'a [FlatRow],
    pub nav: PanelNav,
    pub message: &'a str,
    pub focused: bool,
}

pub fn render_project(f: &mut Frame, area: Rect, view: ProjectView<'_>, theme: &Theme) {
    let ProjectView {
        side,
        title,
        rows,
        nav,
        message,
        focused,
    } = view;
    if area.width == 0 || area.height == 0 {
        return;
    }
    let geom = panel_geom(area, side);
    let body = theme.editor_bg_style();
    f.render_widget(Paragraph::new("").style(body), area);

    if geom.header.width > 0 && geom.header.height > 0 {
        let label = header_label(title, side, geom.header.width as usize);
        f.render_widget(
            Paragraph::new(label).style(side_panel::panel_header_style(theme, focused)),
            geom.header,
        );
    }

    let width = geom.list.width as usize;
    let viewport = geom.list.height as usize;
    let idun = theme.name == "idun";
    let clip = if idun { '>' } else { '…' };
    let selected_style = if idun {
        Style::default().fg(Color::White)
    } else {
        Style::default()
            .fg(Color::from(&theme.editor_fg))
            .bg(Color::from(&theme.selection_bg))
    };
    let file_style = Style::default()
        .fg(Color::from(&theme.editor_fg))
        .bg(Color::from(&theme.editor_bg));
    let dir_style = Style::default()
        .fg(Color::from(&theme.accent))
        .bg(Color::from(&theme.editor_bg))
        .add_modifier(Modifier::BOLD);
    let dim = Style::default()
        .fg(Color::from(&theme.line_number_fg))
        .bg(Color::from(&theme.editor_bg));

    let mut lines: Vec<Line> = Vec::new();
    if rows.is_empty() {
        if viewport > 0 {
            lines.push(Line::from(Span::styled(
                side_panel::clip_text(message, width, clip),
                dim,
            )));
        }
    } else {
        let start = side_panel::clamp_scroll(nav.scroll, rows.len(), viewport.max(1));
        for (offset, row) in rows.iter().skip(start).take(viewport).enumerate() {
            let row_selected = start + offset == nav.selected;
            let style = if row_selected {
                selected_style
            } else if row.is_dir {
                dir_style
            } else {
                file_style
            };
            let text = if idun {
                let prefix = if row_selected { "> " } else { "  " };
                let body_w = width.saturating_sub(2);
                format!("{prefix}{}", project_row_text_clip(row, body_w, '>'))
            } else {
                project_row_text(row, width)
            };
            lines.push(Line::from(Span::styled(text, style)));
        }
    }
    if geom.list.width > 0 && geom.list.height > 0 {
        f.render_widget(Paragraph::new(lines).style(body), geom.list);
    }

    if !rows.is_empty() {
        let bar = crate::ui::scrollbar::OverflowBar {
            total: rows.len(),
            position: nav.scroll,
            viewport: viewport.max(1),
        };
        crate::ui::scrollbar::render(f, geom.scrollbar, bar, theme);
    }

    let sep = if idun { "|" } else { "│" };
    let sep_lines: Vec<Line> = (0..area.height).map(|_| Line::from(sep)).collect();
    let sep_style = Style::default()
        .fg(Color::from(&theme.line_number_fg))
        .bg(Color::from(&theme.editor_bg));
    f.render_widget(
        Paragraph::new(sep_lines).style(sep_style),
        Rect::new(geom.separator_x, area.y, 1, area.height),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn row(is_dir: bool, expanded: bool, depth: usize, name: &str) -> FlatRow {
        FlatRow {
            name: name.to_string(),
            path: PathBuf::from(name),
            is_dir,
            depth,
            expanded,
        }
    }

    #[test]
    fn project_row_text_indents_and_marks_directories() {
        let dir = row(true, true, 1, "src");
        assert_eq!(project_row_text(&dir, 20), "  - src/");
        let collapsed = row(true, false, 0, "src");
        assert_eq!(project_row_text(&collapsed, 20), "+ src/");
        let file = row(false, false, 1, "main.rs");
        assert_eq!(project_row_text(&file, 20), "    main.rs");
    }

    #[test]
    fn project_row_text_ellipsizes_inside_the_width() {
        let file = row(false, false, 2, "very_long_module_name.rs");
        let text = project_row_text(&file, 16);
        assert_eq!(text.chars().count(), 16);
        assert!(text.ends_with('…'));
        assert!(text.starts_with("      "));
    }
}
