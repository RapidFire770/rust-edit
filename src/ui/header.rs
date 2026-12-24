// Menu bar + file tabs + [+] button.
// Presentation only.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::App;

pub fn render(f: &mut Frame, area: Rect, app: &App) {
    let header = Paragraph::new(Line::from(header_spans(app, area.width)))
        .style(app.current_theme().header_style());
    f.render_widget(header, area);
}

#[cfg(test)]
pub(crate) fn header_line_text(app: &App, width: u16) -> String {
    header_spans(app, width)
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

fn header_spans(app: &App, width: u16) -> Vec<Span<'static>> {
    let theme = app.current_theme();
    let active_menu = app.active_menu.as_deref();

    // Menu buttons with a consistent single-space pad on each side and a thin
    // `│` separator between them, so each label reads as its own clickable button.
    let menu_base_style = theme.header_style();
    let menu_highlight = if app.idun {
        idun_header_highlight(theme)
    } else {
        Style::default()
            .bg(Color::from(&theme.accent))
            .fg(Color::from(&theme.header_fg))
            .add_modifier(Modifier::BOLD)
    };
    let sep_style = Style::default()
        .bg(Color::from(&theme.header_bg))
        .fg(Color::from(&theme.header_fg));

    let menu_sep = if app.idun { "|" } else { "│" };
    let mut header_spans: Vec<Span<'static>> = Vec::new();
    for (i, button) in MENU_BUTTONS.iter().enumerate() {
        if i > 0 {
            header_spans.push(Span::styled(menu_sep, sep_style));
        }
        let style = if active_menu == Some(button.name) {
            menu_highlight
        } else {
            menu_base_style
        };
        header_spans.push(Span::styled(button.label, style));
    }
    // A slightly wider gap between the menu block and the file tabs.
    header_spans.push(Span::styled("  ", menu_base_style));

    // File tabs — consume layout_tab_strip so overflow paints arrows and keeps
    // [+] on-screen. The desktop active tab uses the accent background. Idun
    // never sends a background, so the current tab is the selection foreground
    // and the others are chrome.
    let active_tab_style = if app.idun {
        theme.selection_style()
    } else {
        Style::default()
            .bg(Color::from(&theme.accent))
            .fg(Color::from(&theme.header_fg))
            .add_modifier(Modifier::BOLD)
    };
    let inactive_tab_style = if app.idun {
        Style::default().fg(Color::from(&theme.editor_fg))
    } else {
        menu_base_style
    };
    let dim_arrow_style = menu_base_style.add_modifier(Modifier::DIM);

    let names = app.tab_names();
    let layout = layout_tab_strip(&names, width as usize, app.tab_scroll);
    // Columns already consumed by the menu block + gap (`MENU_BLOCK_COLS`).
    let mut col = MENU_BLOCK_COLS;

    if let Some(ax) = layout.left_arrow_x {
        let left_style = if layout.can_scroll_left {
            menu_base_style
        } else {
            dim_arrow_style
        };
        pad_header_spans(&mut header_spans, &mut col, ax, menu_base_style);
        header_spans.push(Span::styled("[<]", left_style));
        col += ARROW_COLS;
        header_spans.push(Span::styled(" ", menu_base_style));
        col += ARROW_PAD;
    }

    for geom in &layout.tabs {
        pad_header_spans(&mut header_spans, &mut col, geom.x, menu_base_style);
        let name = names.get(geom.index).map(String::as_str).unwrap_or("");
        if geom.index == app.active {
            let (label, sep) = split_tab_label(name, geom, app.idun);
            header_spans.push(Span::styled(label, active_tab_style));
            if !sep.is_empty() {
                header_spans.push(Span::styled(sep, inactive_tab_style));
            }
        } else {
            header_spans.push(Span::styled(
                tab_label(name, geom, app.idun),
                inactive_tab_style,
            ));
        }
        col += geom.width;
    }

    if let Some(ax) = layout.right_arrow_x {
        let right_style = if layout.can_scroll_right {
            menu_base_style
        } else {
            dim_arrow_style
        };
        pad_header_spans(&mut header_spans, &mut col, ax, menu_base_style);
        header_spans.push(Span::styled("[>]", right_style));
        col += ARROW_COLS;
        header_spans.push(Span::styled(" ", menu_base_style));
        col += ARROW_PAD;
    }

    pad_header_spans(&mut header_spans, &mut col, layout.plus_x, menu_base_style);
    header_spans.push(Span::styled("[+]", menu_base_style));
    header_spans
}

/// Pad with spaces so widgets sit on their layout columns (hit-test alignment).
fn pad_header_spans(spans: &mut Vec<Span>, col: &mut usize, target: usize, style: Style) {
    if target > *col {
        spans.push(Span::styled(" ".repeat(target - *col), style));
        *col = target;
    }
}

/// Full tab widget text (`[ name ]` plus trailing space), clipped to `geom.width`.
fn tab_label(name: &str, geom: &TabGeom, ascii: bool) -> String {
    let inner = geom.width.saturating_sub(5);
    let inner_text = tab_inner_text(name, inner, ascii);

    let mut label = format!("[ {inner_text} ] ");
    let count = label.chars().count();
    if count > geom.width {
        label = label.chars().take(geom.width).collect();
    } else {
        while label.chars().count() < geom.width {
            label.push(' ');
        }
    }
    label
}

/// Pad or ellipsize `name` to exactly `inner` chars (0 inner → empty).
/// Short names are centered; leftover pad goes on the right when `inner - len` is odd.
/// If `name` ends with `•` or `*` and must shrink, keep that mark as the last character.
fn tab_inner_text(name: &str, inner: usize, ascii: bool) -> String {
    if inner == 0 {
        return String::new();
    }
    let clip = if ascii { '>' } else { '…' };
    let mod_mark = if ascii { '*' } else { '•' };
    let modified = name.ends_with('•') || name.ends_with('*');
    let stem: String = if modified {
        name.chars()
            .take(name.chars().count().saturating_sub(1))
            .collect()
    } else {
        name.to_string()
    };
    let stem_len = stem.chars().count();
    let full_len = stem_len + usize::from(modified);

    if full_len <= inner {
        let pad = inner - full_len;
        let left = pad / 2;
        let right = pad - left;
        let mut s = " ".repeat(left);
        s.push_str(&stem);
        if modified {
            s.push(mod_mark);
        }
        s.push_str(&" ".repeat(right));
        return s;
    }

    if modified && inner >= 2 {
        let keep = inner - 2; // room for clip and modified mark
        let mut s: String = stem.chars().take(keep).collect();
        s.push(clip);
        s.push(mod_mark);
        return s;
    }
    if modified && inner == 1 {
        return mod_mark.to_string();
    }
    let keep = inner.saturating_sub(1);
    let mut s: String = stem.chars().take(keep).collect();
    s.push(clip);
    s
}

/// Split `[ inner ] ` into `(label, separator)`. When the tab is unclipped and
/// the trailing separator space is present, returns `("[ inner ]", " ")` so the
/// caller can paint the separator with the base style and keep the accent
/// highlight ending at the closing `]`. Otherwise returns `(whole_label, "")`
/// and the caller paints a single span (clipped/ellipsed tabs never have the
/// trailing-space issue).
fn split_tab_label(name: &str, geom: &TabGeom, ascii: bool) -> (String, String) {
    let label = tab_label(name, geom, ascii);
    if geom.clipped || !label.ends_with(' ') {
        return (label, String::new());
    }
    let sep_count = label.chars().count();
    let label_part: String = label.chars().take(sep_count - 1).collect();
    (label_part, " ".to_string())
}

pub struct MenuButton {
    pub name: &'static str,
    pub label: &'static str,
    pub x: u16,
}

pub const MENU_BUTTONS: &[MenuButton] = &[
    MenuButton {
        name: "File",
        label: " File ",
        x: 0,
    },
    MenuButton {
        name: "Edit",
        label: " Edit ",
        x: 7,
    },
    MenuButton {
        name: "Tools",
        label: " Tools ",
        x: 14,
    },
    MenuButton {
        name: "Settings",
        label: " Settings ",
        x: 22,
    },
];

pub const MENU_ORDER: [&str; 4] = ["File", "Edit", "Tools", "Settings"];
pub const MENU_BLOCK_COLS: usize = 34;

pub fn file_menu_items(idun: bool) -> Vec<String> {
    let save_as = if idun {
        "Save As"
    } else {
        "Save As (Ctrl+Alt+S)"
    };
    let mut items: Vec<String> = [
        "New (Ctrl+N)",
        "Open (Ctrl+O)",
        "Open Project Folder",
        "Project Browser",
        "Save (Ctrl+S)",
        save_as,
        "Close Tab (Ctrl+W)",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    if idun {
        items.push("Next Tab (Ctrl+R)".to_string());
    }
    items.push("Quit (Ctrl+Q)".to_string());
    items
}

pub fn edit_menu_items() -> &'static [&'static str] {
    &[
        "Undo (Ctrl+Z)",
        "Redo (Ctrl+Y)",
        "Cut (Ctrl+X)",
        "Copy (Ctrl+C)",
        "Paste (Ctrl+V)",
        "Select All (Ctrl+A)",
    ]
}

/// Tools dropdown labels. Shortcuts named here must be chords the editor
/// actually receives. Format has no portable chord (Ctrl+Shift+F arrives as
/// Ctrl+F). Find & Replace opens the same bar as Ctrl+F (query focused; Tab
/// reaches the replace field).
pub fn tools_menu_items(idun: bool, basic: bool) -> Vec<String> {
    let word_count = if idun {
        "Word Count"
    } else {
        "Word Count (Alt+W)"
    };
    let wrap = if idun {
        "Toggle Word Wrap"
    } else {
        "Toggle Word Wrap (Alt+Z)"
    };
    let comment = if idun {
        "Toggle Comment (Ctrl+K)"
    } else {
        "Toggle Comment (Ctrl+/)"
    };
    let spelling = if idun { "Spelling" } else { "Spelling (F7)" };
    let goto = if idun {
        "Go to Line"
    } else {
        "Go to Line (Ctrl+G)"
    };
    let mut items: Vec<String> = [
        "Find & Replace (Ctrl+F)",
        goto,
        word_count,
        "Format Document",
        wrap,
        "Toggle Syntax Highlighting",
        comment,
        "Toggle Spellcheck",
        spelling,
        "Dictionary",
        "Function List",
        "Variables List",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    if basic {
        items.push("Renumber Lines...".to_string());
        items.push("Compile to PRG...".to_string());
    }
    items
}

pub fn settings_menu_items(idun: bool) -> Vec<String> {
    if idun {
        vec![
            "Configure...".to_string(),
            "Colors...".to_string(),
            "Check for Updates...".to_string(),
            "Help (Ctrl+G)".to_string(),
        ]
    } else {
        vec![
            "Configure...".to_string(),
            "Themes...".to_string(),
            "Check for Updates...".to_string(),
            "Help (F1)".to_string(),
        ]
    }
}

/// Text before a `" ("` chord suffix. `"Save As"` and `"Themes..."` stay whole.
pub fn dispatch_label(label: &str) -> &str {
    label
        .split_once(" (")
        .map(|(stem, _)| stem)
        .unwrap_or(label)
}

pub fn menu_items(name: &str, idun: bool, basic: bool) -> Vec<String> {
    match name {
        "File" => file_menu_items(idun),
        "Edit" => edit_menu_items()
            .iter()
            .map(|item| (*item).to_string())
            .collect(),
        "Tools" => tools_menu_items(idun, basic),
        "Settings" => settings_menu_items(idun),
        _ => Vec::new(),
    }
}

pub fn menu_len(name: &str, idun: bool, basic: bool) -> usize {
    menu_items(name, idun, basic).len()
}

pub fn menu_x(name: &str) -> u16 {
    MENU_BUTTONS
        .iter()
        .find(|button| button.name == name)
        .map(|button| button.x)
        .unwrap_or(0)
}

fn idun_header_highlight(theme: &crate::theme::Theme) -> Style {
    Style::default()
        .fg(Color::from(&theme.header_fg))
        .bg(Color::Black)
}

fn idun_dropdown_style(theme: &crate::theme::Theme) -> Style {
    idun_header_highlight(theme)
}

/// Render a dropdown popup for a menu.
/// Positioned below header. Uses simple bordered list.
pub fn render_dropdown(
    f: &mut Frame,
    menu: &str,
    area: Rect,
    theme: &crate::theme::Theme,
    selected: usize,
    idun: bool,
    basic: bool,
) {
    use ratatui::widgets::{Block, Borders, List, ListItem};

    let item_strs = menu_items(menu, idun, basic);
    let dropdown_area = dropdown_rect(area, menu, idun, basic);

    let items: Vec<ListItem> = if idun {
        let row = idun_dropdown_style(theme);
        item_strs
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mark = if i == selected { '>' } else { ' ' };
                ListItem::new(Span::styled(format!("{mark} {s}"), row))
            })
            .collect()
    } else {
        item_strs
            .iter()
            .enumerate()
            .map(|(i, s)| {
                if i == selected {
                    ListItem::new(Span::styled(
                        format!("> {}", s),
                        Style::default()
                            .fg(Color::from(&theme.accent))
                            .add_modifier(Modifier::BOLD),
                    ))
                } else {
                    ListItem::new(format!("  {}", s))
                }
            })
            .collect()
    };

    let mut block = Block::default().borders(Borders::ALL);
    if idun {
        block = block
            .border_set(crate::idun::ASCII_BORDER)
            .style(idun_dropdown_style(theme));
    } else {
        block = block.style(theme.editor_bg_style());
    }

    let list = if idun {
        List::new(items)
            .block(block)
            .style(idun_dropdown_style(theme))
    } else {
        List::new(items).block(block).style(
            Style::default()
                .fg(Color::from(&theme.editor_fg))
                .bg(Color::from(&theme.editor_bg)),
        )
    };

    // Clear under to avoid bleed
    f.render_widget(ratatui::widgets::Clear, dropdown_area);
    f.render_widget(list, dropdown_area);
}

/// Dropdown rect shared by paint and hit-testing.
///
/// Height is the items plus the border, and it stops above the status row.
/// Width fits the longest label (`> ` plus the text, inside the border).
pub fn dropdown_rect(area: Rect, menu_name: &str, idun: bool, basic: bool) -> Rect {
    let items = menu_items(menu_name, idun, basic);
    let max_item_len = items.iter().map(|s| s.len()).max().unwrap_or(20);
    let width = (max_item_len as u16 + 4).max(26);
    let height = (items.len() as u16).saturating_add(2);
    let y = crate::ui::layout::HEADER_ROWS;
    let x = menu_x(menu_name);
    let max_h = area.height.saturating_sub(y).saturating_sub(1).max(1);
    let max_w = area.width.saturating_sub(x).max(1);
    Rect::new(x, y, width.min(max_w), height.min(max_h))
}

pub const PLUS_COLS: usize = 3;
pub const ARROW_COLS: usize = 3; // "[<]" / "[>]"
pub const ARROW_PAD: usize = 1; // trailing space after an arrow
/// Inner filename columns. `TAB_COLS = TAB_INNER_COLS + 5` (`[ ` + inner + ` ] `).
/// Chosen so 3 tabs + `[+]` fit on 80 columns: 34 + 3*14 + 3 = 79.
pub const TAB_INNER_COLS: usize = 9;
pub const TAB_COLS: usize = TAB_INNER_COLS + 5;

pub struct TabGeom {
    pub index: usize,
    pub x: usize,     // screen column of '['
    pub width: usize, // includes trailing space; may be clipped
    pub clipped: bool,
}

pub struct TabStripLayout {
    pub overflowing: bool,
    pub first_visible: usize, // clamped
    pub left_arrow_x: Option<usize>,
    pub right_arrow_x: Option<usize>,
    pub plus_x: usize,
    pub tabs: Vec<TabGeom>,
    pub can_scroll_left: bool,
    pub can_scroll_right: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderHit {
    Menu(&'static str),
    Tab(usize),
    Plus,
    ScrollLeft,
    ScrollRight,
    Miss,
}

fn tab_width(_name: &str) -> usize {
    TAB_COLS
}

/// Walk from the end, packing whole tab widths into `viewport`. A single
/// too-wide tab still occupies the viewport (clipped). The first index of
/// that packed-from-end window is the max scroll.
fn max_first_visible(names: &[String], viewport: usize) -> usize {
    if names.is_empty() {
        return 0;
    }
    let mut acc: usize = 0;
    let mut first = names.len() - 1;
    for i in (0..names.len()).rev() {
        let w = tab_width(&names[i]);
        if acc.saturating_add(w) <= viewport {
            acc += w;
            first = i;
        } else if acc == 0 {
            first = i;
            break;
        } else {
            break;
        }
    }
    first
}

fn pack_visible_tabs(
    names: &[String],
    first_visible: usize,
    start_x: usize,
    viewport: usize,
) -> Vec<TabGeom> {
    let mut tabs = Vec::new();
    let mut used: usize = 0;
    for (offset, name) in names.get(first_visible..).unwrap_or(&[]).iter().enumerate() {
        let index = first_visible + offset;
        let w = tab_width(name);
        if used.saturating_add(w) <= viewport {
            tabs.push(TabGeom {
                index,
                x: start_x + used,
                width: w,
                clipped: false,
            });
            used += w;
        } else if tabs.is_empty() {
            // First visible tab does not fit: clip it to the remaining viewport.
            if viewport > 0 {
                tabs.push(TabGeom {
                    index,
                    x: start_x,
                    width: viewport,
                    clipped: true,
                });
            }
            break;
        } else {
            break;
        }
    }
    tabs
}

/// `names` are the inner labels (`untitled`, `main.rs`, `foo.rs•`), no brackets.
pub fn layout_tab_strip(
    names: &[String],
    header_width: usize,
    first_visible: usize,
) -> TabStripLayout {
    let remaining = header_width.saturating_sub(MENU_BLOCK_COLS);
    let total_tabs: usize = names.iter().map(|n| tab_width(n)).sum();
    let fits = total_tabs.saturating_add(PLUS_COLS) <= remaining;

    if fits {
        let mut tabs = Vec::with_capacity(names.len());
        let mut x = MENU_BLOCK_COLS;
        for (index, name) in names.iter().enumerate() {
            let width = tab_width(name);
            tabs.push(TabGeom {
                index,
                x,
                width,
                clipped: false,
            });
            x += width;
        }
        return TabStripLayout {
            overflowing: false,
            first_visible: 0,
            left_arrow_x: None,
            right_arrow_x: None,
            plus_x: x,
            tabs,
            can_scroll_left: false,
            can_scroll_right: false,
        };
    }

    let chrome = (ARROW_COLS + ARROW_PAD) * 2 + PLUS_COLS;
    if remaining < chrome {
        return layout_degraded_overflow(names, header_width, first_visible);
    }

    let viewport = remaining.saturating_sub(chrome);
    let first_visible = first_visible.min(max_first_visible(names, viewport));
    let tab_start = MENU_BLOCK_COLS + ARROW_COLS + ARROW_PAD;
    let tabs = pack_visible_tabs(names, first_visible, tab_start, viewport);
    let right_arrow_x = tab_start + viewport;
    let plus_x = right_arrow_x + ARROW_COLS + ARROW_PAD;
    let can_scroll_right = can_scroll_right(&tabs, names, first_visible);

    TabStripLayout {
        overflowing: true,
        first_visible,
        left_arrow_x: Some(MENU_BLOCK_COLS),
        right_arrow_x: Some(right_arrow_x),
        plus_x,
        tabs,
        can_scroll_left: first_visible > 0,
        can_scroll_right,
    }
}

/// Overflow chrome (`[<] [>] [+]`) does not fit. Drop arrows rather than sliding
/// `[+]` onto menus, and pack tabs into `[MENU_BLOCK_COLS, plus_x)`.
fn layout_degraded_overflow(
    names: &[String],
    header_width: usize,
    first_visible: usize,
) -> TabStripLayout {
    let plus_x = if header_width >= MENU_BLOCK_COLS + PLUS_COLS {
        header_width.saturating_sub(PLUS_COLS).max(MENU_BLOCK_COLS)
    } else {
        MENU_BLOCK_COLS
    };
    let leftover = plus_x.saturating_sub(MENU_BLOCK_COLS);
    let first_visible = first_visible.min(max_first_visible(names, leftover));
    let tabs = pack_visible_tabs(names, first_visible, MENU_BLOCK_COLS, leftover);
    let can_scroll_right = can_scroll_right(&tabs, names, first_visible);

    TabStripLayout {
        overflowing: true,
        first_visible,
        left_arrow_x: None,
        right_arrow_x: None,
        plus_x,
        tabs,
        can_scroll_left: first_visible > 0,
        can_scroll_right,
    }
}

fn can_scroll_right(tabs: &[TabGeom], names: &[String], first_visible: usize) -> bool {
    match tabs.last().map(|g| g.index) {
        Some(i) => i < names.len().saturating_sub(1),
        None => !names.is_empty() && first_visible < names.len().saturating_sub(1),
    }
}

pub fn hit_test_header(x: usize, layout: &TabStripLayout) -> HeaderHit {
    // Menu ranges are independent of the tab-strip layout and are checked first.
    // Separator columns between labels stay misses.
    for button in MENU_BUTTONS {
        let start = button.x as usize;
        let end = start + button.label.chars().count();
        if x >= start && x < end {
            return HeaderHit::Menu(button.name);
        }
    }

    if let Some(ax) = layout.left_arrow_x {
        if x >= ax && x < ax + ARROW_COLS {
            return HeaderHit::ScrollLeft;
        }
    }
    for tab in &layout.tabs {
        if x >= tab.x && x < tab.x + tab.width {
            return HeaderHit::Tab(tab.index);
        }
    }
    if let Some(ax) = layout.right_arrow_x {
        if x >= ax && x < ax + ARROW_COLS {
            return HeaderHit::ScrollRight;
        }
    }
    if x >= layout.plus_x && x < layout.plus_x + PLUS_COLS {
        return HeaderHit::Plus;
    }
    HeaderHit::Miss
}

/// Filename or `"untitled"`, plus `'•'` or `'*'` when modified (`ascii` selects which).
pub fn buffer_tab_name(buf: &crate::buffer::Buffer, ascii: bool) -> String {
    let mut name = buf
        .path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("untitled")
        .to_string();
    if buf.is_modified {
        name.push(if ascii { '*' } else { '•' });
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    fn untitled_names(n: usize) -> Vec<String> {
        vec!["untitled".to_string(); n]
    }

    #[test]
    fn idun_dirty_header_uses_a_star() {
        let mut app = crate::app::App::new(&[], true);
        app.active_buffer_mut().insert("x");
        let text = header_line_text(&app, 80);
        assert!(text.contains('*'), "{text}");
        assert!(!text.contains('•'), "{text}");
        assert!(text.contains('|'), "{text}");
        assert!(!text.contains('│'), "{text}");
    }

    #[test]
    fn header_keeps_unicode_chrome_when_idun_is_off() {
        let mut app = crate::app::App::new(&[], false);
        app.active_buffer_mut().insert("x");
        let text = header_line_text(&app, 80);
        assert!(text.contains('•'), "{text}");
        assert!(text.contains('│'), "{text}");
        assert!(!text.contains('*'), "{text}");
    }

    #[test]
    fn idun_settings_menu_has_no_themes_entry() {
        let items = menu_items("Settings", true, false);
        assert!(items.iter().any(|item| item.starts_with("Help")));
        assert!(!items.iter().any(|item| item.contains("Themes")));
        assert!(menu_items("Settings", false, false)
            .iter()
            .any(|item| item.contains("Themes")));
        assert!(items.iter().any(|item| item == "Colors..."));
        assert!(!menu_items("Settings", false, false)
            .iter()
            .any(|item| item == "Colors..."));
    }

    #[test]
    fn menu_stems_ignore_the_chord_suffix() {
        assert_eq!(dispatch_label("Help (F1)"), "Help");
        assert_eq!(dispatch_label("Help (Ctrl+G)"), "Help");
        assert_eq!(dispatch_label("Save As"), "Save As");
    }

    #[test]
    fn idun_file_and_tools_drop_chords_that_do_not_arrive() {
        let file = menu_items("File", true, false);
        assert_eq!(file.len(), 9);
        assert!(file.iter().any(|item| item == "Save As"));
        assert!(file.iter().any(|item| item == "Next Tab (Ctrl+R)"));
        assert!(!file.iter().any(|item| item.contains("Ctrl+Alt")));
        let normal = menu_items("File", false, false);
        assert!(normal.iter().any(|item| item == "Save As (Ctrl+Alt+S)"));

        let tools = menu_items("Tools", true, false);
        for label in [
            "Find & Replace (Ctrl+F)",
            "Go to Line",
            "Word Count",
            "Format Document",
            "Toggle Word Wrap",
            "Toggle Syntax Highlighting",
            "Toggle Comment (Ctrl+K)",
            "Toggle Spellcheck",
            "Spelling",
            "Dictionary",
            "Function List",
            "Variables List",
        ] {
            assert!(tools.iter().any(|item| item == label), "missing {label}");
        }
        assert!(!tools.iter().any(|item| item.contains("Alt+")));
        assert!(!tools.iter().any(|item| item.contains("F7")));
        assert!(!tools.iter().any(|item| item.contains("Ctrl+/")));
        assert!(!tools
            .iter()
            .any(|item| item.contains("Go to Line (Ctrl+G)")));
    }

    #[test]
    fn tools_menu_labels_match_working_shortcuts() {
        let items = tools_menu_items(false, false);
        assert_eq!(
            items,
            &[
                "Find & Replace (Ctrl+F)",
                "Go to Line (Ctrl+G)",
                "Word Count (Alt+W)",
                "Format Document",
                "Toggle Word Wrap (Alt+Z)",
                "Toggle Syntax Highlighting",
                "Toggle Comment (Ctrl+/)",
                "Toggle Spellcheck",
                "Spelling (F7)",
                "Dictionary",
                "Function List",
                "Variables List",
            ]
        );
        let joined = items.join("\n");
        assert!(!joined.contains("Ctrl+H"), "{joined}");
        assert!(!joined.contains("Ctrl+Shift+F"), "{joined}");
        assert_eq!(items.iter().filter(|s| s.contains("Find")).count(), 1);
    }

    #[test]
    fn tools_menu_appends_basic_items_for_a_bas_file() {
        let plain = tools_menu_items(false, false);
        let basic = tools_menu_items(false, true);
        assert_eq!(plain.len(), 12);
        assert_eq!(basic.len(), plain.len() + 2);
        assert_eq!(basic[basic.len() - 2], "Renumber Lines...");
        assert_eq!(basic[basic.len() - 1], "Compile to PRG...");
        assert!(!plain.iter().any(|item| item.starts_with("Renumber")));
    }

    #[test]
    fn menu_len_matches_item_slices() {
        assert_eq!(menu_len("File", false, false), file_menu_items(false).len());
        assert_eq!(menu_len("Edit", false, false), edit_menu_items().len());
        assert_eq!(
            menu_len("Tools", false, false),
            tools_menu_items(false, false).len()
        );
        assert_eq!(
            menu_len("Settings", false, false),
            settings_menu_items(false).len()
        );
        assert_eq!(menu_len("Edit", false, false), 6);
        assert_eq!(menu_len("Tools", false, false), 12);
        assert_eq!(MENU_ORDER, ["File", "Edit", "Tools", "Settings"]);
    }

    #[test]
    fn edit_menu_labels_match_chords() {
        assert_eq!(
            edit_menu_items(),
            &[
                "Undo (Ctrl+Z)",
                "Redo (Ctrl+Y)",
                "Cut (Ctrl+X)",
                "Copy (Ctrl+C)",
                "Paste (Ctrl+V)",
                "Select All (Ctrl+A)",
            ]
        );
        assert_eq!(menu_len("Edit", false, false), 6);
        assert_eq!(MENU_ORDER, ["File", "Edit", "Tools", "Settings"]);
    }

    #[test]
    fn menu_buttons_are_separated_by_one_column() {
        assert!(!MENU_BUTTONS.is_empty());
        assert_eq!(MENU_BUTTONS[0].x, 0);
        for pair in MENU_BUTTONS.windows(2) {
            let prev_end = pair[0].x as usize + pair[0].label.chars().count();
            assert_eq!(pair[1].x as usize, prev_end + 1);
        }
        let settings = MENU_BUTTONS.last().unwrap();
        let settings_end = settings.x as usize + settings.label.chars().count();
        assert_eq!(MENU_BLOCK_COLS, settings_end + 2);
    }

    #[test]
    fn idun_dropdown_row_is_the_menu_color_without_bold() {
        use crate::theme::ColorDef;
        let mut theme = crate::theme::Theme::idun();
        theme.header_fg = ColorDef::Named("yellow".to_string());
        let style = idun_dropdown_style(&theme);
        assert_eq!(style.fg, Some(Color::Yellow));
        assert_eq!(style.bg, Some(Color::Black));
        assert!(style.add_modifier.is_empty());

        theme.header_fg = ColorDef::Named("lightyellow".to_string());
        let style = idun_dropdown_style(&theme);
        assert_eq!(style.fg, Some(Color::LightYellow));
    }

    #[test]
    fn idun_open_menu_and_active_tab_skip_bold() {
        let mut app = crate::App::new(&[], true);
        app.active_menu = Some("File".to_string());
        let spans = super::header_spans(&app, 80);
        let menu = spans
            .iter()
            .find(|s| s.content.as_ref() == " File ")
            .expect("File menu span");
        assert_eq!(menu.style.bg, Some(Color::Black));
        assert!(menu.style.add_modifier.is_empty());
        let tab = spans
            .iter()
            .find(|s| s.content.as_ref().contains("untitled"))
            .expect("active tab span");
        assert_eq!(tab.style.fg, app.current_theme().selection_style().fg);
        assert!(tab.style.bg.is_none());
        assert!(tab.style.add_modifier.is_empty());
    }

    #[test]
    fn idun_active_tab_uses_selection_and_other_tabs_use_chrome() {
        use crate::theme::ColorDef;
        let mut app = crate::App::new(&[], true);
        app.theme.selection_bg = ColorDef::Named("lightred".to_string());
        app.theme.header_fg = ColorDef::Named("yellow".to_string());
        app.theme.editor_fg = ColorDef::Named("cyan".to_string());
        app.buffers[0].set_path(std::path::PathBuf::from("one.rs"));
        app.new_tab();
        app.buffers[1].set_path(std::path::PathBuf::from("two.rs"));
        app.active = 0;

        let spans = super::header_spans(&app, 80);
        let one = spans
            .iter()
            .find(|s| s.content.as_ref().contains("one.rs"))
            .expect("active tab");
        let two = spans
            .iter()
            .find(|s| s.content.as_ref().contains("two.rs"))
            .expect("inactive tab");
        assert_eq!(one.style.fg, Some(Color::LightRed));
        assert_eq!(two.style.fg, Some(Color::Cyan));
        assert!(one.style.add_modifier.is_empty());
        assert!(two.style.add_modifier.is_empty());
    }

    #[test]
    fn test_dropdown_rect_file() {
        let area = Rect::new(0, 0, 100, 50);
        let rect = dropdown_rect(area, "File", false, false);
        assert_eq!(rect.x, 0);
        assert_eq!(rect.y, crate::ui::layout::HEADER_ROWS);
        assert_eq!(rect.width, 26);
        assert_eq!(rect.height, 10);
    }

    #[test]
    fn test_dropdown_rect_edit() {
        let area = Rect::new(0, 0, 100, 50);
        let rect = dropdown_rect(area, "Edit", false, false);
        assert_eq!(rect.x, 7);
        assert_eq!(rect.y, crate::ui::layout::HEADER_ROWS);
        assert_eq!(rect.width, 26);
        assert_eq!(rect.height, 8);
    }

    #[test]
    fn test_dropdown_rect_tools() {
        let area = Rect::new(0, 0, 100, 50);
        let rect = dropdown_rect(area, "Tools", false, false);
        assert_eq!(rect.x, 14);
        assert_eq!(rect.y, crate::ui::layout::HEADER_ROWS);
        assert_eq!(rect.width, 30);
        assert_eq!(rect.height, 14);

        let small = Rect::new(0, 0, 80, 24);
        let basic = dropdown_rect(small, "Tools", false, true);
        assert_eq!(basic.height, 16);
    }

    #[test]
    fn test_dropdown_rect_settings() {
        let area = Rect::new(0, 0, 100, 50);
        let rect = dropdown_rect(area, "Settings", false, false);
        assert_eq!(rect.x, 22);
        assert_eq!(rect.y, crate::ui::layout::HEADER_ROWS);
        assert_eq!(rect.width, 26);
        assert_eq!(rect.height, 6);
    }

    #[test]
    fn tabs_that_fit_have_no_arrows_and_plus_after_last() {
        // 1 untitled: tabs start at MENU_BLOCK_COLS, width TAB_COLS, plus after it.
        let l = layout_tab_strip(&untitled_names(1), 80, 0);
        assert!(!l.overflowing);
        assert_eq!(l.left_arrow_x, None);
        assert_eq!(l.plus_x, MENU_BLOCK_COLS + TAB_COLS);
        assert_eq!(l.tabs.len(), 1);
        assert_eq!(hit_test_header(l.plus_x, &l), HeaderHit::Plus);
        assert_eq!(hit_test_header(MENU_BLOCK_COLS, &l), HeaderHit::Tab(0));
    }

    #[test]
    fn four_untitled_tabs_overflow_80_cols() {
        // 34 + 4*14 + 3 = 93 > 80
        let l = layout_tab_strip(&untitled_names(4), 80, 0);
        assert!(l.overflowing);
        assert_eq!(l.left_arrow_x, Some(MENU_BLOCK_COLS));
        assert!(l.can_scroll_right);
        assert!(!l.can_scroll_left);
        assert!(l.plus_x + PLUS_COLS <= 80);
        assert_eq!(hit_test_header(l.plus_x, &l), HeaderHit::Plus);
        assert_eq!(hit_test_header(MENU_BLOCK_COLS, &l), HeaderHit::ScrollLeft);
        assert_eq!(
            hit_test_header(l.right_arrow_x.unwrap(), &l),
            HeaderHit::ScrollRight
        );
    }

    #[test]
    fn first_visible_clamps_so_viewport_stays_packed() {
        let l = layout_tab_strip(&untitled_names(4), 80, 99);
        assert!(l.first_visible > 0);
        assert!(l.can_scroll_left);
        assert!(!l.can_scroll_right);
    }

    #[test]
    fn too_wide_single_tab_is_clipped_and_plus_stays_on_screen() {
        let names = vec!["a".repeat(80)];
        let l = layout_tab_strip(&names, 40, 0);
        assert!(l.overflowing);
        assert_eq!(l.tabs.len(), 1);
        assert!(l.tabs[0].clipped);
        assert!(l.plus_x + PLUS_COLS <= 40);
    }

    #[test]
    fn menus_still_win_hit_test() {
        let l = layout_tab_strip(&untitled_names(1), 80, 0);
        assert_eq!(hit_test_header(1, &l), HeaderHit::Menu("File"));
        assert_eq!(hit_test_header(8, &l), HeaderHit::Menu("Edit"));
        assert_eq!(hit_test_header(15, &l), HeaderHit::Menu("Tools"));
        assert_eq!(hit_test_header(23, &l), HeaderHit::Menu("Settings"));
    }

    #[test]
    fn modified_name_width_counts_bullet_as_one_char() {
        let names = vec!["main.rs•".to_string()];
        let l = layout_tab_strip(&names, 80, 0);
        assert!(!l.overflowing);
        assert_eq!(l.tabs.len(), 1);
        assert_eq!(l.tabs[0].width, TAB_COLS);
        assert_eq!(l.plus_x, MENU_BLOCK_COLS + TAB_COLS);
        let label = tab_label("main.rs•", &l.tabs[0], false);
        assert!(label.contains('•'));
        assert_eq!(label.chars().count(), TAB_COLS);
    }

    #[test]
    fn tab_label_matches_geom_width_and_ellipsis() {
        let full = TabGeom {
            index: 0,
            x: 0,
            width: TAB_COLS,
            clipped: false,
        };
        let s = tab_label("untitled", &full, false);
        // "untitled" (8) in 9 columns: pad 1, all of it on the right.
        assert_eq!(s, "[ untitled  ] ");
        assert_eq!(s.chars().count(), TAB_COLS);

        // geom.width is still honored when it is not TAB_COLS.
        let honored = TabGeom {
            index: 0,
            x: 0,
            width: 13,
            clipped: false,
        };
        let s = tab_label("untitled", &honored, false);
        assert_eq!(s, "[ untitled ] ");
        assert_eq!(s.chars().count(), 13);

        let clip = TabGeom {
            index: 0,
            x: 0,
            width: 10,
            clipped: true,
        };
        let s = tab_label("untitled", &clip, false);
        assert_eq!(s, "[ unti… ] ");
        assert_eq!(s.chars().count(), 10);
    }

    #[test]
    fn split_tab_label_separates_trailing_space_for_unclipped() {
        let full = TabGeom {
            index: 0,
            x: 0,
            width: TAB_COLS,
            clipped: false,
        };
        let (label, sep) = split_tab_label("untitled", &full, false);
        assert_eq!(label, "[ untitled  ]");
        assert_eq!(sep, " ");
        assert_eq!(label.chars().count(), TAB_COLS - 1);
    }

    #[test]
    fn split_tab_label_returns_single_span_for_clipped() {
        let clip = TabGeom {
            index: 0,
            x: 0,
            width: 10,
            clipped: true,
        };
        let (label, sep) = split_tab_label("untitled", &clip, false);
        assert_eq!(label, "[ unti… ] ");
        assert_eq!(sep, "");
    }

    #[test]
    fn buffer_tab_name_untitled_unmodified() {
        let buf = crate::buffer::Buffer::new();
        assert_eq!(buffer_tab_name(&buf, false), "untitled");
    }

    #[test]
    fn buffer_tab_name_appends_bullet_when_modified() {
        let mut buf = crate::buffer::Buffer::new();
        buf.is_modified = true;
        assert_eq!(buffer_tab_name(&buf, false), "untitled•");
    }

    #[test]
    fn ascii_tabs_use_star_and_angle() {
        let mut buf = crate::buffer::Buffer::new();
        buf.is_modified = true;
        assert_eq!(buffer_tab_name(&buf, true), "untitled*");
        let inner = tab_inner_text("very-long-filename.rs*", 9, true);
        assert!(inner.ends_with('*'), "{inner}");
        assert!(inner.contains('>'), "{inner}");
        assert!(!inner.contains('…'), "{inner}");
    }

    #[test]
    fn four_untitled_at_80_packs_two_tabs_and_stable_plus() {
        let l = layout_tab_strip(&untitled_names(4), 80, 0);
        assert_eq!(l.tabs.len(), 2);
        assert_eq!(l.first_visible, 0);
        assert_eq!(l.tabs[0].index, 0);
        let tab_start = MENU_BLOCK_COLS + ARROW_COLS + ARROW_PAD;
        assert_eq!(l.tabs[0].x, tab_start);
        assert_eq!(l.tabs[0].width, TAB_COLS);
        assert!(!l.tabs.iter().any(|t| t.clipped));
        let viewport = 80 - MENU_BLOCK_COLS - (ARROW_COLS + ARROW_PAD) * 2 - PLUS_COLS;
        assert!((TAB_COLS * 2..TAB_COLS * 3).contains(&viewport));
        assert_eq!(l.right_arrow_x, Some(tab_start + viewport));
        assert_eq!(l.plus_x, tab_start + viewport + ARROW_COLS + ARROW_PAD);
        assert_eq!(l.right_arrow_x, Some(73));
        assert_eq!(l.plus_x, 77);
        assert_on_screen_widgets_disjoint(&l, 80);
    }

    #[test]
    fn all_tabs_use_the_same_fixed_width() {
        let names = vec![
            "a".to_string(),
            "untitled".to_string(),
            "highlight_cache.rs".to_string(),
            "main.rs•".to_string(),
        ];
        let l = layout_tab_strip(&names, 120, 0);
        assert!(!l.overflowing);
        assert_eq!(l.tabs.len(), names.len());
        for t in &l.tabs {
            assert_eq!(t.width, TAB_COLS);
            assert!(!t.clipped);
        }
        assert_eq!(l.plus_x, MENU_BLOCK_COLS + TAB_COLS * names.len());
    }

    #[test]
    fn tab_inner_text_pads_short_names_and_ellipsizes_long() {
        assert_eq!(
            tab_inner_text("untitled", TAB_INNER_COLS, false)
                .chars()
                .count(),
            TAB_INNER_COLS
        );
        // 8-char name in 9: leftover pad of 1 sits on the right.
        assert_eq!(
            tab_inner_text("untitled", TAB_INNER_COLS, false),
            "untitled "
        );
        assert_eq!(tab_inner_text("a", TAB_INNER_COLS, false), "    a    ");
        let long = tab_inner_text("highlight_cache.rs", TAB_INNER_COLS, false);
        assert_eq!(long.chars().count(), TAB_INNER_COLS);
        assert!(long.ends_with('…'), "got {long:?}");
        assert!(!long.contains("cache.rs"));
    }

    #[test]
    fn tab_inner_text_keeps_modified_bullet_when_truncating() {
        let inner = tab_inner_text("very-long-filename.rs•", TAB_INNER_COLS, false);
        assert_eq!(inner.chars().count(), TAB_INNER_COLS);
        assert!(inner.ends_with('•'), "got {inner:?}");
        assert!(inner.contains('…'), "got {inner:?}");
    }

    #[test]
    fn three_fixed_tabs_still_fit_on_80_cols() {
        let l = layout_tab_strip(&untitled_names(3), 80, 0);
        assert!(!l.overflowing);
        assert_eq!(l.tabs.len(), 3);
        assert_eq!(l.plus_x, MENU_BLOCK_COLS + TAB_COLS * 3);
        assert_eq!(l.plus_x + PLUS_COLS, 79);
    }

    #[test]
    fn four_fixed_tabs_overflow_80_cols() {
        let l = layout_tab_strip(&untitled_names(4), 80, 0);
        assert!(l.overflowing);
        assert_eq!(l.left_arrow_x, Some(MENU_BLOCK_COLS));
        assert!(l.plus_x + PLUS_COLS <= 80);
    }

    #[test]
    fn long_single_name_does_not_overflow_80_cols() {
        let names = vec!["a".repeat(80)];
        let l = layout_tab_strip(&names, 80, 0);
        assert!(!l.overflowing);
        assert_eq!(l.tabs[0].width, TAB_COLS);
        assert!(!l.tabs[0].clipped);
    }

    fn occupy(owner: &mut [Option<&'static str>], start: usize, end: usize, label: &'static str) {
        let header_width = owner.len();
        let start = start.min(header_width);
        let end = end.min(header_width);
        for (x, slot) in owner.iter_mut().enumerate().take(end).skip(start) {
            assert!(
                slot.is_none(),
                "column {x} already {:?} would also be {label}",
                slot
            );
            *slot = Some(label);
        }
    }

    /// Geometric ranges of Menu / arrows / tabs / plus must not share a column
    /// inside `0..header_width`. `hit_test_header` is first-match and would hide
    /// overlaps, so this inspects the layout rects directly.
    fn assert_on_screen_widgets_disjoint(layout: &TabStripLayout, header_width: usize) {
        let mut owner = vec![None; header_width];
        for button in MENU_BUTTONS {
            let start = button.x as usize;
            let end = start + button.label.chars().count();
            occupy(&mut owner, start, end, "Menu");
        }
        if let Some(ax) = layout.left_arrow_x {
            occupy(&mut owner, ax, ax + ARROW_COLS, "ScrollLeft");
        }
        for tab in &layout.tabs {
            occupy(&mut owner, tab.x, tab.x + tab.width, "Tab");
        }
        if let Some(ax) = layout.right_arrow_x {
            occupy(&mut owner, ax, ax + ARROW_COLS, "ScrollRight");
        }
        occupy(&mut owner, layout.plus_x, layout.plus_x + PLUS_COLS, "Plus");
    }

    #[test]
    fn empty_names_place_plus_at_menu_block() {
        let l = layout_tab_strip(&[], 80, 0);
        assert!(!l.overflowing);
        assert!(l.tabs.is_empty());
        assert_eq!(l.plus_x, MENU_BLOCK_COLS);
        assert_eq!(l.left_arrow_x, None);
        assert_eq!(l.right_arrow_x, None);
        assert_eq!(hit_test_header(MENU_BLOCK_COLS, &l), HeaderHit::Plus);
        assert_on_screen_widgets_disjoint(&l, 80);
    }

    #[test]
    fn four_untitled_when_remaining_equals_chrome() {
        // Width MENU_BLOCK_COLS + 11. remaining == chrome, viewport = 0.
        // Arrows stay, [+] stays on screen, and no tab is painted.
        let width = MENU_BLOCK_COLS + 11;
        let l = layout_tab_strip(&untitled_names(4), width, 0);
        assert!(l.overflowing);
        let tab_start = MENU_BLOCK_COLS + ARROW_COLS + ARROW_PAD;
        assert_eq!(l.left_arrow_x, Some(MENU_BLOCK_COLS));
        assert_eq!(l.right_arrow_x, Some(tab_start));
        assert_eq!(l.plus_x, tab_start + ARROW_COLS + ARROW_PAD);
        assert!(l.plus_x + PLUS_COLS <= width);
        assert!(l.tabs.is_empty());
        assert_eq!(hit_test_header(MENU_BLOCK_COLS, &l), HeaderHit::ScrollLeft);
        assert_eq!(hit_test_header(tab_start, &l), HeaderHit::ScrollRight);
        assert_eq!(hit_test_header(l.plus_x, &l), HeaderHit::Plus);
        assert_on_screen_widgets_disjoint(&l, width);
    }

    #[test]
    fn width_30_drops_arrows_and_keeps_plus_off_menus() {
        // remaining < chrome: no arrows. plus_x is MENU_BLOCK_COLS, off screen.
        let l = layout_tab_strip(&untitled_names(4), 30, 0);
        assert!(l.overflowing);
        assert_eq!(l.left_arrow_x, None);
        assert_eq!(l.right_arrow_x, None);
        assert_eq!(l.plus_x, MENU_BLOCK_COLS);
        assert!(l.plus_x >= 30);
        assert!(l.tabs.is_empty());
        assert_eq!(hit_test_header(22, &l), HeaderHit::Menu("Settings"));
        assert_ne!(hit_test_header(22, &l), HeaderHit::Plus);
        assert_on_screen_widgets_disjoint(&l, 30);
    }

    #[test]
    fn width_20_plus_stays_off_menus() {
        // plus sits at MENU_BLOCK_COLS (off screen) and is not a menu column.
        let l = layout_tab_strip(&untitled_names(4), 20, 0);
        assert!(l.overflowing);
        assert_eq!(l.left_arrow_x, None);
        assert_eq!(l.right_arrow_x, None);
        assert_eq!(l.plus_x, MENU_BLOCK_COLS);
        assert!(l.plus_x >= 20);
        assert!(l.tabs.is_empty());
        assert_eq!(hit_test_header(8, &l), HeaderHit::Menu("Edit"));
        assert_eq!(hit_test_header(16, &l), HeaderHit::Menu("Tools"));
        let plus_on_menu = MENU_BUTTONS.iter().any(|button| {
            let start = button.x as usize;
            let end = start + button.label.chars().count();
            (start..end).contains(&l.plus_x)
        });
        assert!(!plus_on_menu);
        assert_on_screen_widgets_disjoint(&l, 20);
    }
}
