// Help / keybindings popup. Tabbed: Shortcuts, Languages, About.
// Pure presentation; tab state lives on App.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;

use crate::theme::Theme;
use crate::ui::scrollbar::{self, OverflowBar};

/// Which help tab is shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HelpTab {
    #[default]
    Shortcuts,
    Languages,
    About,
}

impl HelpTab {
    pub fn next(self) -> Self {
        match self {
            HelpTab::Shortcuts => HelpTab::Languages,
            HelpTab::Languages => HelpTab::About,
            HelpTab::About => HelpTab::Shortcuts,
        }
    }
}

/// A row of the shortcuts table: (key, description).
type Row<'a> = (&'a str, &'a str);

fn shortcuts_rows() -> Vec<(&'static str, Vec<Row<'static>>)> {
    // (category, rows)
    vec![
        (
            "File",
            vec![
                ("Ctrl+N", "New tab"),
                ("Ctrl+O", "Open file"),
                ("Open Project Folder", "Pick a folder; recents are kept"),
                ("Project Browser", "Show or hide that folder's tree"),
                ("Ctrl+S", "Save"),
                ("Ctrl+Alt+S", "Save As"),
                ("Read-only", "Save warns when you cannot write the file"),
                ("Ctrl+W", "Close tab"),
                ("Ctrl+Q", "Quit"),
                (
                    "Disk change",
                    "Prompt to reload a file edited outside the editor",
                ),
                (
                    "[ Always ]",
                    "Reload this file silently for the rest of the session",
                ),
                ("[ Browse ]", "Open the file browser from Open/Save As"),
                (
                    "[ Use folder ]",
                    "Save As browse: save into the current folder using Name",
                ),
                ("Name:", "Save As browse: type the new filename here"),
                ("↑/↓ Enter", "Browse: navigate / enter dir, or pick a file"),
                ("Backspace/←/h", "Directory browse: go up one directory"),
                ("Ctrl+H", "Hidden files: browse or project"),
                (
                    "Tab",
                    "Browse: cycle focus (Save As: list → Name → buttons)",
                ),
                (
                    "[x] / Del / Backspace",
                    "Recent files: remove the highlighted path",
                ),
                ("[ Clear ]", "Recent files: empty the whole list"),
            ],
        ),
        (
            "Edit",
            vec![
                ("Enter", "Newline + smart indent"),
                ("Tab", "Insert tab-size spaces, or indent a selection"),
                ("Shift+Tab", "Dedent line / selection"),
                ("Ctrl+/", "Toggle comment"),
                ("Backspace / Delete", "Delete char"),
                ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
                ("Ctrl+X / Ctrl+C / Ctrl+V", "Cut / copy / paste"),
                ("Ctrl+A", "Select all"),
                ("Esc", "Clear selection"),
            ],
        ),
        (
            "Find & Replace",
            vec![
                ("Ctrl+F", "Open Find/Replace bar"),
                ("Tab", "Cycle focus: query -> replace -> commands"),
                (
                    "c / x / w",
                    "Toggle case / regex / whole-word (in command mode)",
                ),
                ("n / N", "Next / previous match (in command mode)"),
                ("r / Enter", "Replace current match"),
                ("Ctrl+A", "Replace all (while Find is open)"),
                ("Esc", "Close bar"),
            ],
        ),
        (
            "Go to Line",
            vec![
                ("Ctrl+G", "Open the bar. Tools does too"),
                ("Enter / [ Go ]", "Jump. A missing line stays"),
                ("Esc", "Close the bar"),
            ],
        ),
        (
            "BASIC",
            vec![
                ("Renumber Lines", "Tools, on a .bas file"),
                ("", "Step starts at 10"),
                ("Compile to PRG", "Tools, on a .bas file"),
                ("", "Step 10, asks about REM"),
                ("--bas2prg", "Compile a file and exit"),
            ],
        ),
        (
            "Navigation",
            vec![
                ("Arrows / Home / End", "Move cursor"),
                ("Shift+Arrows / Home / End", "Extend selection"),
                ("Shift+PgUp / PgDn", "Extend selection by a page"),
                ("PgUp / PgDn", "Page up / down"),
                ("Alt+H / Alt+L", "Scroll view left / right"),
                ("Alt+F / E / T / S", "Open File / Edit / Tools / Settings"),
                ("j / k, Up / Down", "Move selection in an open menu"),
                (
                    "Left / Right / Tab",
                    "Switch File / Edit / Tools / Settings",
                ),
                ("Enter / Esc", "Run the menu item / close the menu"),
                ("Alt+1..9", "Switch to tab N"),
                ("[<] / [>]", "Scroll overflow file tabs"),
            ],
        ),
        (
            "View & Tools",
            vec![
                ("F1", "Toggle this help"),
                ("1 / 2 / 3", "Help tab: Shortcuts / Languages / About"),
                ("Alt+W", "Word count"),
                ("Alt+Z", "Toggle word wrap"),
                (
                    "Toggle Syntax Highlighting",
                    "Tools: plain text, no color parse",
                ),
                ("F7", "Spelling suggestions at the cursor"),
                ("Enter", "Spelling: replace with the selected word"),
                ("a / i", "Spelling: add the word / ignore until quit"),
                ("Dictionary", "List of your added words"),
                ("a / e", "Text box: add or edit"),
                ("Del / [x]", "Remove the selected word"),
                ("Format Document", "Reformat the open file"),
                ("", "Installed formatter, else cleanup"),
                ("Function List", "Function panel, prefers left"),
                ("", "Enter or a click jumps to a name"),
                ("Variables List", "Variable panel, prefers right"),
                ("", "Enter or a click jumps to a name"),
                ("Project Browser", "Folder tree starts at 36 columns"),
                ("", "Enter opens a file or a folder"),
                ("", "Replaces the left panel"),
                ("x / [x]", "Hide the tree; the folder stays"),
                ("r", "Reload the open folders"),
                ("Left / Right", "Move the focused list to that side"),
                ("x", "Close the focused list"),
                ("[ / ]", "Narrow or widen the focused panel"),
                ("Esc", "Leave the list open and return to the editor"),
                ("Alt+Left / Alt+Right", "Focus the open list on that side"),
            ],
        ),
        (
            "Configure & Themes",
            vec![
                ("Settings menu", "Configure... / Themes... / Help"),
                (
                    "Auto-reload all",
                    "Configure: reload every clean file without asking",
                ),
                ("Spellcheck", "Configure or Tools: underline misspellings"),
                (
                    "Syntax highlighting",
                    "Configure or Tools: color code, or plain text",
                ),
                (
                    "j / k, Up / Down",
                    "Move selection in Configure / Themes list",
                ),
                ("Enter", "Toggle or step up / Apply theme"),
                ("Left / Right", "Step tab size in Configure"),
                ("e / n / d", "List: edit / new / delete custom"),
                ("Tab", "Edit: Name → Roles → Palette → R/G/B → Hex"),
                (
                    "Arrows",
                    "Navigate focused widget (roles, swatches, sliders)",
                ),
                ("s / Enter", "Save (s ignored while typing name or hex)"),
                ("Esc", "Close list / cancel editor"),
            ],
        ),
        (
            "Mouse",
            vec![
                ("Click tab", "Switch buffer"),
                ("Middle-click tab", "Close tab"),
                ("Click menu / [+]", "Open menu / new tab"),
                ("[<] / [>] / wheel over tabs", "Scroll overflow file tabs"),
                ("Click + drag", "Place cursor / select text"),
                ("Scroll wheel", "Scroll vertically"),
                ("Shift+wheel", "Scroll horizontally"),
                ("Click / drag bars", "Vertical and horizontal bars"),
                ("Drag panel edge", "Resize that panel"),
                ("Click buttons", "Click any [ button ] in popups"),
                ("Click < / >", "Step tab size in Configure"),
                (
                    "Click swatch or RGB bar",
                    "Set the selected theme role color",
                ),
            ],
        ),
    ]
}

fn idun_help_rows() -> &'static [Row<'static>] {
    &[
        ("Arrows", "Move the caret"),
        ("Ctrl+B, then arrows", "Select text. Esc clears it"),
        ("Ctrl+A", "Select the whole file"),
        ("Ctrl+X / C / V", "Cut, copy, paste"),
        ("DEL / HOME", "Backspace / delete forward"),
        ("STOP", "Copy. The latch can stay on"),
        ("Left-arrow", "Esc"),
        ("Ctrl+I", "Tab. Inserts spaces in text"),
        ("Ctrl+R", "Next file tab, then wraps"),
        ("Ctrl+N / O / W", "New tab, open, close tab"),
        ("Ctrl+P", "File menu. Left/Right change menu"),
        ("Ctrl+G / Ctrl+L", "Help, redraw the screen"),
        ("Ctrl+Q / S / F", "Quit, save, find"),
        ("Ctrl+Z / Y", "Undo, redo"),
        ("Ctrl+U / E", "Start of line, end of line"),
        ("Ctrl+T / D", "Page up, page down"),
        ("Ctrl+J / Ctrl+K", "Dedent, toggle comment"),
        ("Buttons", "Left/Right/Tab, then Enter"),
        ("Save As, lists, spelling", "On the File or Tools menu"),
        ("Renumber Lines", "Tools on a .bas file. Step starts at 10"),
        ("Compile to PRG", "Tools on a .bas file. Step 10, asks REM"),
        ("--bas2prg", "Compile a .bas file, then exit"),
        ("Colors", "Settings. Recolor text and the UI"),
        ("F1-F8 and Alt", "Do not arrive"),
    ]
}

#[cfg(test)]
fn idun_help_text() -> String {
    idun_help_rows()
        .iter()
        .map(|(key, desc)| format!("{key} {desc}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Width of the extension column, so a long list wraps inside the narrowest
/// help body (58 columns: 2 indent, 17 for the name, 39 for the list).
const LANGUAGE_EXT_COLS: usize = 38;

/// One row per language from the detection tables, sorted by name. A list
/// longer than `LANGUAGE_EXT_COLS` continues on rows with an empty name.
fn languages_rows() -> Vec<(&'static str, String)> {
    use crate::buffer::{Language, EXTENSIONS, FILE_NAMES};
    let mut langs: Vec<Language> = Vec::new();
    for (_, lang) in EXTENSIONS.iter().chain(FILE_NAMES) {
        if !langs.contains(lang) {
            langs.push(*lang);
        }
    }
    let name = |lang: Language| match lang {
        Language::Bash => "Bash / Shell",
        Language::JavaProperties => "Java Properties",
        other => other.label(),
    };
    langs.sort_by_key(|lang| name(*lang).to_ascii_lowercase());
    let mut rows = Vec::new();
    for lang in langs {
        let items = EXTENSIONS
            .iter()
            .filter(|(_, l)| *l == lang)
            .map(|(ext, _)| format!(".{ext}"))
            .chain(
                FILE_NAMES
                    .iter()
                    .filter(|(_, l)| *l == lang)
                    .map(|(file, _)| file.to_string()),
            );
        let mut label = name(lang);
        let mut line = String::new();
        for item in items {
            if !line.is_empty() && line.len() + 2 + item.len() > LANGUAGE_EXT_COLS {
                rows.push((label, format!("{line},")));
                label = "";
                line.clear();
            }
            if !line.is_empty() {
                line.push_str(", ");
            }
            line.push_str(&item);
        }
        rows.push((label, line));
    }
    rows
}

/// Compute the centered popup rect for the help window, mirroring `render`.
/// Exposed so the mouse handler can hit-test against the same geometry.
pub fn help_rect(area: Rect, idun: bool) -> Rect {
    if idun {
        return area;
    }
    let w = (area.width * 9 / 10).clamp(60, 96);
    let h = (area.height * 9 / 10).min(34);
    let x = (area.width.saturating_sub(w)) / 2;
    let y = (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w.min(area.width), h.min(area.height))
}

/// Tab button hit-rects in popup-local coordinates (0 = left border).
/// Each entry: (label, tab, x_start, x_end). The tab strip sits at inner row y=1.
pub fn help_tab_rects() -> &'static [(&'static str, HelpTab, u16, u16)] {
    &[
        ("1 Shortcuts", HelpTab::Shortcuts, 1, 12),
        ("2 Languages", HelpTab::Languages, 15, 26),
        ("3 About", HelpTab::About, 29, 36),
    ]
}

/// Inner area inside the help border.
pub fn help_inner(popup: Rect) -> Rect {
    Rect::new(
        popup.x.saturating_add(1),
        popup.y.saturating_add(1),
        popup.width.saturating_sub(2),
        popup.height.saturating_sub(2),
    )
}

/// Scrollable body. The normal page skips the tab strip and the blank row
/// under it, and leaves the footer. Idun paints no tabs, so those two rows
/// belong to the key table and only the footer is reserved.
pub fn help_body_area(popup: Rect, idun: bool) -> Rect {
    let inner = help_inner(popup);
    if idun {
        let h = inner.height.saturating_sub(1);
        return Rect::new(inner.x, inner.y, inner.width, h);
    }
    let y = inner.y.saturating_add(2);
    let h = inner.height.saturating_sub(3);
    Rect::new(inner.x, y, inner.width, h)
}

/// Rightmost column of the help body (scrollbar track).
pub fn help_scrollbar_rect(popup: Rect, idun: bool) -> Rect {
    let body = help_body_area(popup, idun);
    Rect::new(
        body.x.saturating_add(body.width.saturating_sub(1)),
        body.y,
        if body.width == 0 { 0 } else { 1 },
        body.height,
    )
}

fn displayed_help_lines(tab: HelpTab, idun: bool) -> usize {
    if idun {
        idun_help_rows().len()
    } else {
        help_body_line_count(tab)
    }
}

pub fn help_overflow_bar(tab: HelpTab, popup: Rect, scroll_row: u16, idun: bool) -> OverflowBar {
    let body = help_body_area(popup, idun);
    OverflowBar {
        total: displayed_help_lines(tab, idun),
        position: scroll_row as usize,
        viewport: body.height as usize,
    }
}

pub fn help_body_line_count(tab: HelpTab) -> usize {
    help_body_lines(tab, &Theme::default()).len()
}

/// True when `(x, y)` is on the help body overflow track.
pub fn help_click_is_scrollbar(
    x: usize,
    y: usize,
    popup: Rect,
    tab: HelpTab,
    scroll_row: u16,
    idun: bool,
) -> bool {
    let bar = help_overflow_bar(tab, popup, scroll_row, idun);
    if !bar.overflowing() {
        return false;
    }
    let sb = help_scrollbar_rect(popup, idun);
    sb.width > 0
        && x >= sb.x as usize
        && x < (sb.x + sb.width) as usize
        && y >= sb.y as usize
        && y < (sb.y + sb.height) as usize
}

pub fn clamp_help_scroll(scroll: u16, tab: HelpTab, popup: Rect, idun: bool) -> u16 {
    let vis = help_body_area(popup, idun).height as usize;
    let total = displayed_help_lines(tab, idun);
    let max = total.saturating_sub(vis);
    (scroll as usize).min(max) as u16
}

fn help_body_lines(tab: HelpTab, theme: &Theme) -> Vec<Line<'static>> {
    let accent = Style::default()
        .fg(Color::from(&theme.accent))
        .add_modifier(Modifier::BOLD);
    let dim = Style::default().fg(Color::from(&theme.editor_fg));
    let key_style = Style::default()
        .fg(Color::from(&theme.string))
        .add_modifier(Modifier::BOLD);

    let mut lines: Vec<Line> = Vec::new();
    match tab {
        HelpTab::Shortcuts => {
            for (category, rows) in shortcuts_rows() {
                lines.push(Line::from(Span::styled(category, accent)));
                for (k, d) in rows {
                    let mut row = vec![Span::raw("  "), Span::styled(k, key_style)];
                    let pad = 28usize.saturating_sub(k.chars().count());
                    row.push(Span::raw(" ".repeat(pad + 2)));
                    row.push(Span::styled(d, dim));
                    lines.push(Line::from(row));
                }
                lines.push(Line::from(""));
            }
        }
        HelpTab::Languages => {
            lines.push(Line::from(Span::styled(
                "Syntax-highlighted languages:",
                accent,
            )));
            lines.push(Line::from(""));
            for (lang, ext) in languages_rows() {
                let mut row = vec![Span::raw("  "), Span::styled(lang, key_style)];
                let pad = 17usize.saturating_sub(lang.chars().count());
                row.push(Span::raw(" ".repeat(pad)));
                row.push(Span::styled(ext, dim));
                lines.push(Line::from(row));
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Unsupported extensions fall back to Plain Text.",
                dim,
            )));
        }
        HelpTab::About => {
            let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
            lines.push(Line::from(Span::styled("rust-edit", accent)));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(version, dim)));
            lines.push(Line::from(""));
            // Split so each line fits the narrowest help body (popup width 60 → inner 58).
            lines.push(Line::from(Span::styled(
                "A fast keyboard-and-mouse text and code editor",
                dim,
            )));
            lines.push(Line::from(Span::styled("for the Linux terminal.", dim)));
            lines.push(Line::from(""));
            lines.push(Line::from(
                "Tabs, syntax highlighting, themes, find and replace,",
            ));
            lines.push(Line::from("and full mouse support."));
            lines.push(Line::from(""));
            lines.push(Line::from("See README.md for more details."));
        }
    }
    lines
}

fn idun_help_lines(theme: &Theme) -> Vec<Line<'static>> {
    let dim = Style::default().fg(Color::from(&theme.editor_fg));
    let key_style = Style::default().fg(Color::from(&theme.string));
    idun_help_rows()
        .iter()
        .map(|(key, desc)| {
            let mut row = vec![Span::raw("  "), Span::styled(*key, key_style)];
            let pad = 28usize.saturating_sub(key.chars().count());
            row.push(Span::raw(" ".repeat(pad + 2)));
            row.push(Span::styled(*desc, dim));
            Line::from(row)
        })
        .collect()
}

pub fn render(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    tab: HelpTab,
    scroll: (u16, u16),
    idun: bool,
) {
    let popup = help_rect(area, idun);
    let inner = help_inner(popup);
    let body = help_body_area(popup, idun);
    let scroll_y = clamp_help_scroll(scroll.0, tab, popup, idun);
    let bar = help_overflow_bar(tab, popup, scroll_y, idun);

    let accent = Style::default()
        .fg(Color::from(&theme.accent))
        .add_modifier(Modifier::BOLD);
    let dim = Style::default().fg(Color::from(&theme.editor_fg));

    let title = if idun {
        " Help ".to_string()
    } else {
        format!(" Help — {:?} ", tab)
    };
    let mut block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .style(theme.editor_bg_style());
    if idun {
        block = block.border_set(crate::idun::ASCII_BORDER);
    }

    f.render_widget(Clear, popup);
    f.render_widget(block, popup);

    if !idun {
        let tabs = [
            ("1 Shortcuts", HelpTab::Shortcuts),
            ("2 Languages", HelpTab::Languages),
            ("3 About", HelpTab::About),
        ];
        let mut tab_spans: Vec<Span> = Vec::new();
        for (i, (label, t)) in tabs.iter().enumerate() {
            if i > 0 {
                tab_spans.push(Span::raw("   "));
            }
            let s = if *t == tab { accent } else { dim };
            tab_spans.push(Span::styled(*label, s));
        }
        let tab_area = Rect::new(inner.x, inner.y, inner.width, 1.min(inner.height));
        f.render_widget(Paragraph::new(Line::from(tab_spans)), tab_area);
    }

    let content_w = if bar.overflowing() {
        body.width.saturating_sub(1)
    } else {
        body.width
    };
    let content = Rect::new(body.x, body.y, content_w, body.height);
    if content.height > 0 && content.width > 0 {
        let lines = if idun {
            idun_help_lines(theme)
        } else {
            help_body_lines(tab, theme)
        };
        let para = Paragraph::new(lines)
            .style(Style::default().fg(Color::from(&theme.editor_fg)))
            .scroll((scroll_y, 0));
        f.render_widget(para, content);
    }

    scrollbar::render(f, help_scrollbar_rect(popup, idun), bar, theme);

    if inner.height > 0 {
        let footer_area = Rect::new(
            inner.x,
            inner.y + inner.height.saturating_sub(1),
            inner.width,
            1,
        );
        let footer = if idun {
            "Esc closes. Up/Down scroll."
        } else {
            "Press F1 or Esc to close. Tab or 1/2/3 to switch sections."
        };
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(footer, dim))),
            footer_area,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typical_term() -> Rect {
        Rect::new(0, 0, 80, 24)
    }

    #[test]
    fn idun_help_body_uses_the_tab_rows() {
        let popup = help_rect(Rect::new(0, 0, 80, 24), true);
        let inner = help_inner(popup);
        let body = help_body_area(popup, true);
        assert_eq!(body.y, inner.y);
        assert_eq!(body.height, inner.height.saturating_sub(1));
        let normal = help_rect(typical_term(), false);
        assert!(help_body_area(normal, false).y > help_inner(normal).y);
    }

    #[test]
    fn idun_help_rect_is_the_whole_terminal() {
        let area = Rect::new(0, 0, 80, 24);
        assert_eq!(help_rect(area, true), area);
        assert_ne!(help_rect(area, false), area);
    }

    #[test]
    fn help_shortcuts_overflows_default_popup() {
        let popup = help_rect(typical_term(), false);
        let vis = help_body_area(popup, false).height as usize;
        assert!(help_body_line_count(HelpTab::Shortcuts) > vis);
        assert!(help_overflow_bar(HelpTab::Shortcuts, popup, 0, false).overflowing());
    }

    #[test]
    fn help_scrollbar_hidden_when_about_fits() {
        let popup = help_rect(typical_term(), false);
        assert!(!help_overflow_bar(HelpTab::About, popup, 0, false).overflowing());
    }

    #[test]
    fn clamp_help_scroll_caps_at_max() {
        let popup = help_rect(typical_term(), false);
        let vis = help_body_area(popup, false).height as usize;
        let total = help_body_line_count(HelpTab::Shortcuts);
        let max = total.saturating_sub(vis) as u16;
        assert_eq!(clamp_help_scroll(0, HelpTab::Shortcuts, popup, false), 0);
        assert_eq!(
            clamp_help_scroll(max, HelpTab::Shortcuts, popup, false),
            max
        );
        assert_eq!(
            clamp_help_scroll(u16::MAX, HelpTab::Shortcuts, popup, false),
            max
        );
    }

    #[test]
    fn help_tab_strip_stays_on_inner_row_one() {
        let popup = help_rect(typical_term(), false);
        // handle_help_click uses popup.y + 1 as the tab row.
        assert_eq!(help_inner(popup).y, popup.y + 1);
        let body = help_body_area(popup, false);
        assert!(body.y > popup.y + 1, "body must sit below the tab strip");
    }

    #[test]
    fn help_scrollbar_rect_is_rightmost_body_column() {
        let popup = help_rect(typical_term(), false);
        let body = help_body_area(popup, false);
        let sb = help_scrollbar_rect(popup, false);
        assert_eq!(sb.y, body.y);
        assert_eq!(sb.height, body.height);
        assert_eq!(sb.width, 1);
        assert_eq!(sb.x, body.x + body.width - 1);
    }

    #[test]
    fn about_tab_shows_version_and_readme() {
        let lines = help_body_lines(HelpTab::About, &Theme::default());
        let text: String = lines
            .iter()
            .flat_map(|line| line.spans.iter().map(|span| span.content.as_ref()))
            .collect();
        assert!(text.contains(&format!("Version {}", env!("CARGO_PKG_VERSION"))));
        assert!(text.contains("README.md"));
        assert!(!text.contains("AGENTS.md"));
        assert!(!text.contains("design spec"));
        assert!(text.contains("A fast keyboard-and-mouse text and code editor"));
        assert!(text.contains("for the Linux terminal."));
        assert!(text.contains("Tabs, syntax highlighting, themes, find and replace,"));
        assert!(text.contains("and full mouse support."));
        for line in &lines {
            let width: usize = line
                .spans
                .iter()
                .map(|span| span.content.chars().count())
                .sum();
            assert!(
                width <= 58,
                "about line is {width} columns; min help body is 58"
            );
        }
    }

    #[test]
    fn language_rows_fit_the_narrow_help_body() {
        for (name, ext) in languages_rows() {
            assert!(
                name.chars().count() < 17,
                "{name} leaves no gap in the 17-column name"
            );
            let pad = 17usize.saturating_sub(name.chars().count());
            let width = 2 + name.chars().count() + pad + ext.chars().count();
            assert!(
                width <= 58,
                "{name} / {ext} is {width} columns; min help body is 58"
            );
        }
    }

    #[test]
    fn help_lists_basic_and_kickass() {
        let rows = languages_rows();
        assert!(rows.contains(&("BASIC", ".bas".to_string())));
        assert!(rows
            .iter()
            .any(|(name, ext)| *name == "KickAss" && ext.contains(".asm")));
        let basic = rows.iter().position(|row| row.0 == "BASIC").unwrap();
        let batch = rows.iter().position(|row| row.0 == "Batch").unwrap();
        let bash = rows.iter().position(|row| row.0 == "Bash / Shell").unwrap();
        assert!(
            bash < basic && basic < batch,
            "BASIC sits between Bash and Batch"
        );
        let kick = rows.iter().position(|row| row.0 == "KickAss").unwrap();
        let jsonc = rows.iter().position(|row| row.0 == "JSONC").unwrap();
        let latex = rows.iter().position(|row| row.0 == "LaTeX").unwrap();
        assert!(jsonc < kick && kick < latex);
    }

    #[test]
    fn idun_help_scrolls_past_one_page() {
        let text = idun_help_text();
        assert!(!text.contains("F7"), "{text}");
        assert!(!text.contains("Alt+F"), "{text}");
        let mut at = 0;
        for key in [
            "Arrows",
            "Ctrl+B, then arrows",
            "Ctrl+A",
            "Ctrl+X / C / V",
            "DEL / HOME",
            "STOP",
            "Left-arrow",
            "Ctrl+I",
            "Ctrl+R",
            "Ctrl+N / O / W",
            "Ctrl+P",
            "Ctrl+G / Ctrl+L",
            "Ctrl+Q / S / F",
            "Ctrl+Z / Y",
            "Ctrl+U / E",
            "Ctrl+T / D",
            "Ctrl+J / Ctrl+K",
            "Buttons",
            "Save As, lists, spelling",
            "Renumber Lines",
            "Compile to PRG",
            "--bas2prg",
            "Colors",
            "F1-F8 and Alt",
        ] {
            let found = text[at..]
                .find(key)
                .unwrap_or_else(|| panic!("missing {key} in {text}"));
            at += found + key.len();
        }
        assert!(text.contains("Do not arrive"), "{text}");
        assert!(!text.contains('←'), "{text}");
        assert!(!text.contains('–'), "{text}");
        let popup = help_rect(Rect::new(0, 0, 80, 24), true);
        assert!(help_overflow_bar(HelpTab::Shortcuts, popup, 0, true).overflowing());
        assert_eq!(
            clamp_help_scroll(u16::MAX, HelpTab::Shortcuts, popup, true),
            3
        );
        for (key, desc) in idun_help_rows() {
            assert!(key.is_ascii() && desc.is_ascii(), "{key} / {desc}");
            let pad = 28usize.saturating_sub(key.chars().count());
            let width = 2 + key.chars().count() + pad + 2 + desc.chars().count();
            assert!(width <= 77, "{key} / {desc} is {width} columns");
        }
    }

    fn shortcuts_text() -> String {
        help_body_lines(HelpTab::Shortcuts, &Theme::default())
            .iter()
            .flat_map(|line| line.spans.iter().map(|span| span.content.as_ref()))
            .collect()
    }

    #[test]
    fn desktop_help_lists_syntax_highlighting_without_a_chord() {
        let text = shortcuts_text();
        assert!(text.contains("Toggle Syntax Highlighting"), "{text}");
        assert!(text.contains("Tools: plain text, no color parse"), "{text}");
        assert!(
            text.contains("Syntax highlighting")
                && text.contains("Configure or Tools: color code, or plain text"),
            "{text}"
        );
        assert!(!text.contains("Syntax highlighting ("), "{text}");
    }

    #[test]
    fn desktop_help_lists_the_basic_tools() {
        let text = shortcuts_text();
        assert!(text.contains("Renumber Lines"), "{text}");
        assert!(text.contains("Compile to PRG"), "{text}");
        assert!(text.contains("Step 10, asks about REM"), "{text}");
        assert!(text.contains("Compile a file and exit"), "{text}");
    }

    #[test]
    fn idun_help_lists_colors() {
        let rows = idun_help_rows();
        assert!(rows.iter().any(|(key, desc)| {
            *key == "Colors" && *desc == "Settings. Recolor text and the UI"
        }));
    }

    #[test]
    fn shortcuts_page_matches_keys_that_run() {
        let text = shortcuts_text();
        assert!(text.contains("Ctrl+/"), "{text}");
        assert!(text.contains("Toggle comment"), "{text}");
        assert!(text.contains("Left / Right / Tab"), "{text}");
        assert!(
            text.contains("Switch File / Edit / Tools / Settings"),
            "{text}"
        );
        assert!(text.contains("Alt+W"), "{text}");
        assert!(text.contains("Word count"), "{text}");
        assert!(text.contains("Format Document"), "{text}");
        assert!(text.contains("Reformat the open file"), "{text}");
        assert!(text.contains("Installed formatter, else cleanup"), "{text}");
        assert!(text.contains("Function panel, prefers left"), "{text}");
        assert!(text.contains("Variable panel, prefers right"), "{text}");
        assert!(text.contains("Enter or a click jumps to a name"), "{text}");
        assert!(text.contains("Alt+Left / Alt+Right"), "{text}");
        assert!(text.contains("Focus the open list on that side"), "{text}");
        assert!(text.contains("[ / ]"), "{text}");
        assert!(text.contains("Narrow or widen the focused panel"), "{text}");
        assert!(text.contains("Open Project Folder"), "{text}");
        assert!(text.contains("Project Browser"), "{text}");
        assert!(text.contains("Hide the tree; the folder stays"), "{text}");
        assert!(text.contains("Hidden files: browse or project"), "{text}");
        // 80-column help body is 69 columns once the scrollbar is reserved.
        // Descriptions start at column 32, so each of these lines must be <= 37.
        for (key, desc) in [
            ("Format Document", "Reformat the open file"),
            ("", "Installed formatter, else cleanup"),
            ("Function List", "Function panel, prefers left"),
            ("", "Enter or a click jumps to a name"),
            ("Variables List", "Variable panel, prefers right"),
            ("Alt+Left / Alt+Right", "Focus the open list on that side"),
            ("Open Project Folder", "Pick a folder; recents are kept"),
            ("Project Browser", "Show or hide that folder's tree"),
            ("Project Browser", "Folder tree starts at 36 columns"),
            ("[ / ]", "Narrow or widen the focused panel"),
            ("Drag panel edge", "Resize that panel"),
            ("", "Enter opens a file or a folder"),
            ("", "Replaces the left panel"),
            ("x / [x]", "Hide the tree; the folder stays"),
            ("r", "Reload the open folders"),
            ("Ctrl+H", "Hidden files: browse or project"),
        ] {
            let pad = 28usize.saturating_sub(key.chars().count());
            let width = 2 + key.chars().count() + pad + 2 + desc.chars().count();
            assert!(
                width <= 69,
                "{key:?} / {desc} is {width} columns; 80-col help body is 69"
            );
        }
        assert!(text.contains("Clear selection"), "{text}");
        assert!(text.contains("Shift+PgUp / PgDn"), "{text}");
        assert!(text.contains("Shift+wheel"), "{text}");
        assert!(text.contains("Vertical and horizontal bars"), "{text}");
        assert!(!text.contains("Shift+W"), "{text}");
        assert!(!text.contains("Ctrl+B"), "{text}");
        assert!(!text.contains("Markdown bold"), "{text}");
        assert!(!text.contains("Ctrl+Shift+F"), "{text}");
        // Ctrl+H remains the file-browser hidden-files toggle.
        assert!(text.contains("Ctrl+H"), "{text}");
        assert!(text.contains("[x] / Del / Backspace"), "{text}");
        assert!(text.contains("[ Clear ]"), "{text}");
        assert!(text.contains("Go to Line"), "{text}");
        assert!(text.contains("Open the bar. Tools does too"), "{text}");
        assert!(text.contains("Jump. A missing line stays"), "{text}");
        assert!(text.contains("Close the bar"), "{text}");
    }

    #[test]
    fn help_click_is_scrollbar_false_when_about_fits() {
        let popup = help_rect(typical_term(), false);
        let sb = help_scrollbar_rect(popup, false);
        assert!(!help_click_is_scrollbar(
            sb.x as usize,
            sb.y as usize,
            popup,
            HelpTab::About,
            0,
            false
        ));
        assert!(help_click_is_scrollbar(
            sb.x as usize,
            sb.y as usize,
            popup,
            HelpTab::Shortcuts,
            0,
            false
        ));
    }
}
