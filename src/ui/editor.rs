// Main editing view, line numbers, cursor, selection, syntax spans.
// Presentation only. Receives state from App/Buffer + highlighter.

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::app::App;
use crate::buffer::Buffer;
use crate::theme::Theme;
use crate::ui::spans::paint_line_spans;

pub fn render(f: &mut Frame, area: Rect, app: &App) {
    let buf = app.active_buffer();
    let theme = app.current_theme();
    // Single source of truth: `ui()` already applied the predicate and
    // shrank `visible_lines`. Recomputing from `buf.visible_lines` here
    // would double-subtract.
    let show_hbar = app.editor_hscrollbar_visible.get();

    let (main_area, hbar_area) = if show_hbar {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(1), Constraint::Length(1)])
            .split(area);
        (chunks[0], Some(chunks[1]))
    } else {
        (area, None)
    };

    let inner = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(main_area);
    let content_area = inner[0];
    let vbar_area = inner[1];

    let visible_lines = content_area.height as usize;
    let cache = app.cached_visible_spans();
    let mut lines: Vec<Line<'static>> = if app.config.word_wrap {
        render_wrapped(buf, app, visible_lines, cache)
    } else {
        render_unwrapped(buf, app, visible_lines, cache)
    };
    while lines.len() < visible_lines {
        lines.push(Line::from(""));
    }

    let mut block = Block::default().borders(Borders::NONE);
    if app.idun {
        block = block.border_set(crate::idun::ASCII_BORDER);
    }
    f.render_widget(
        Paragraph::new(lines)
            .style(editor_base_style(app.idun, &app.idun_palette, theme))
            .block(block),
        content_area,
    );

    // vertical bar (always) — height is content rows, not including h-bar
    let vis = (vbar_area.height as usize).max(1);
    let (total_rows, scroll_pos) = if app.config.word_wrap {
        let total = buf
            .cached_wrap()
            .map(|layout| layout.total_screen_rows)
            .unwrap_or(0);
        (total, buf.scroll_offset.0.min(total.saturating_sub(1)))
    } else {
        (buf.line_count(), buf.scroll_offset.0)
    };
    crate::ui::scrollbar::render_always(
        f,
        vbar_area,
        crate::ui::scrollbar::OverflowBar {
            total: total_rows,
            position: scroll_pos,
            viewport: vis,
        },
        theme,
    );

    if let Some(hbar_row) = hbar_area {
        // Full width, including the vertical-bar column, so `┘` meets `↓`
        // instead of leaving a dead corner hole on the right.
        f.render_widget(
            Paragraph::new("").style(editor_base_style(app.idun, &app.idun_palette, theme)),
            hbar_row,
        );
        crate::ui::scrollbar::render_horizontal(
            f,
            hbar_row,
            crate::ui::scrollbar::OverflowBar {
                // +1 so max_position == max_hscroll (extra EOL caret column).
                total: buf.max_line_width.saturating_add(1),
                position: buf.scroll_offset.1,
                viewport: buf.visible_width.max(1),
            },
            theme,
        );
    }
}

/// Line-number prefix for one screen row.
///
/// Shown: `"   12| "` (6 ASCII cells) on the first sub-row of a logical line,
/// or 6 spaces on wrap continuation rows so text columns line up.
/// Hidden: empty string so content starts at column 0. Never use U+2502
/// (`│`) — East-Asian-Width Ambiguous, desyncs the hardware cursor (AGENTS §1).
pub(crate) fn plain_text_style(
    idun: bool,
    palette: &crate::idun::IdunPalette,
    theme: &Theme,
) -> Style {
    if idun {
        palette.style(crate::idun::IdunRole::Text)
    } else {
        Style::default().fg(Color::from(&theme.editor_fg))
    }
}

pub(crate) fn plain_line_spans(raw: &str, style: Style) -> Vec<Span<'static>> {
    let text = raw.trim_end_matches(['\n', '\r']);
    vec![Span::styled(text.to_string(), style)]
}

fn content_spans<'a>(
    app: &App,
    buf: &Buffer,
    line_idx: usize,
    cache: &'a crate::highlight_cache::HighlightCache,
    theme: &Theme,
) -> Option<std::borrow::Cow<'a, [Span<'static>]>> {
    if !app.config.syntax_highlighting {
        let style = plain_text_style(app.idun, &app.idun_palette, theme);
        return Some(std::borrow::Cow::Owned(plain_line_spans(
            &buf.line(line_idx),
            style,
        )));
    }
    cache.line_spans(line_idx).map(std::borrow::Cow::Borrowed)
}

fn gutter_prefix(show: bool, line_1based: usize, continuation: bool) -> String {
    if !show {
        String::new()
    } else if continuation {
        " ".repeat(Buffer::GUTTER_WIDTH)
    } else {
        let s = format!("{:>4}| ", line_1based);
        debug_assert_eq!(s.chars().count(), Buffer::GUTTER_WIDTH);
        s
    }
}

/// Original 1-line-per-row render path. Unchanged from the pre-wrap version.
fn render_unwrapped(
    buf: &Buffer,
    app: &App,
    visible_lines: usize,
    cache: &crate::highlight_cache::HighlightCache,
) -> Vec<Line<'static>> {
    let theme = app.current_theme();
    let start_line = buf.scroll_offset.0;
    let n_lines = buf.line_count();

    let mut lines: Vec<Line<'static>> = Vec::new();
    let hscroll = buf.scroll_offset.1;
    let tab = app.config.tab_size as usize;
    for ii in 0..visible_lines.max(1) {
        let line_idx = start_line + ii;
        if line_idx >= n_lines {
            break;
        }
        // Gutter MUST be pure ASCII: `│` (U+2502) is East-Asian-Width Ambiguous
        // and renders as 2 cells in some terminals/fonts, which shifts content
        // right by 1 vs GUTTER_WIDTH and desyncs the hardware cursor. AGENTS §1.
        let gutter = gutter_prefix(app.config.show_line_numbers, line_idx + 1, false);
        let Some(hline) = content_spans(app, buf, line_idx, cache, theme) else {
            debug_assert!(false, "highlight cache must cover visible line {line_idx}");
            // still emit gutter so the row exists; do NOT Span::raw the whole line
            lines.push(Line::from(vec![Span::styled(
                gutter,
                theme.line_number_style(),
            )]));
            continue;
        };
        let line_start_byte = buf.rope.line_to_byte(line_idx);
        let spell = app.spell_ranges_for_line(line_idx);
        let mut spans = vec![Span::styled(gutter, theme.line_number_style())];
        spans.extend(paint_line_spans(
            hline.as_ref(),
            line_start_byte,
            hscroll,
            tab,
            buf.selection.as_ref(),
            theme.selection_style(),
            None,
            spell.as_ref(),
            Color::from(&theme.spell_error),
            app.idun,
        ));
        lines.push(Line::from(spans));
    }
    lines
}

/// Wrapped render path. Emits one `Line` per screen row. The first sub-row of
/// each logical line carries the gutter; continuation rows carry 6 spaces.
/// Hscroll is ignored (wrap replaces horizontal scrolling).
fn render_wrapped(
    buf: &Buffer,
    app: &App,
    visible_lines: usize,
    cache: &crate::highlight_cache::HighlightCache,
) -> Vec<Line<'static>> {
    let theme = app.current_theme();
    let n_lines = buf.line_count();
    let scroll_screen_row = buf.scroll_offset.0; // under wrap, this is a SCREEN ROW

    let full_layout = buf
        .cached_wrap()
        .expect("apply_editor_viewport fills the wrap cache before paint");
    if full_layout.total_screen_rows == 0 {
        return Vec::new();
    }

    let tab = app.config.tab_size as usize;
    let mut lines: Vec<Line<'static>> = Vec::with_capacity(visible_lines);
    // Global screen row where each logical line starts, counted as we go.
    let mut line_first_global_row = 0usize;

    'outer: for (lidx, line_breaks) in full_layout.breaks.iter().enumerate() {
        let rows_in_line = line_breaks.len() + 1;
        if line_first_global_row + rows_in_line <= scroll_screen_row {
            line_first_global_row += rows_in_line;
            continue;
        }
        let line_start_byte = buf.rope.line_to_byte(lidx);
        let line_end_byte = if lidx + 1 < n_lines {
            buf.rope.line_to_byte(lidx + 1)
        } else {
            buf.rope.len_bytes()
        };

        for sub in 0..rows_in_line {
            let global_row = line_first_global_row + sub;
            if global_row < scroll_screen_row {
                continue;
            }
            if lines.len() >= visible_lines {
                break 'outer;
            }
            // A break byte is the first byte of the next sub-row.
            let sub_start_byte = if sub == 0 {
                line_start_byte
            } else {
                line_breaks[sub - 1]
            };
            let sub_end_byte = line_breaks.get(sub).copied().unwrap_or(line_end_byte);
            let is_first_sub = sub == 0;
            let gutter = Span::styled(
                gutter_prefix(app.config.show_line_numbers, lidx + 1, !is_first_sub),
                if is_first_sub && app.config.show_line_numbers {
                    theme.line_number_style()
                } else {
                    Style::default()
                },
            );
            let Some(hline) = content_spans(app, buf, lidx, cache, theme) else {
                debug_assert!(false, "highlight cache must cover visible line {lidx}");
                lines.push(Line::from(vec![gutter]));
                continue;
            };
            let spell = app.spell_ranges_for_line(lidx);
            let mut spans = vec![gutter];
            spans.extend(paint_line_spans(
                hline.as_ref(),
                line_start_byte,
                0,
                tab,
                buf.selection.as_ref(),
                theme.selection_style(),
                Some(sub_start_byte..sub_end_byte),
                spell.as_ref(),
                Color::from(&theme.spell_error),
                app.idun,
            ));
            lines.push(Line::from(spans));
        }
        line_first_global_row += rows_in_line;
    }

    lines
}

pub(crate) fn editor_base_style(
    idun: bool,
    palette: &crate::idun::IdunPalette,
    theme: &Theme,
) -> Style {
    if idun {
        palette.style(crate::idun::IdunRole::Text).bg(Color::Black)
    } else {
        theme.editor_bg_style()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::idun::{parse_idun_color, IdunRole};

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn plain_line_is_one_text_colored_span() {
        let theme = Theme::default();
        let palette = crate::idun::IdunPalette::builtin();
        let style = plain_text_style(false, &palette, &theme);
        let line = "fn main() {}";
        let plain = plain_line_spans(line, style);
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].content.as_ref(), line);
        assert_eq!(plain[0].style.fg, Some(Color::from(&theme.editor_fg)));

        let idun = plain_text_style(true, &palette, &theme);
        assert_eq!(idun.fg, palette.style(crate::idun::IdunRole::Text).fg);
        let idun_line = plain_line_spans("fn main() {}\n", idun);
        assert_eq!(idun_line[0].content.as_ref(), "fn main() {}");
        assert_eq!(idun_line[0].style.fg, idun.fg);

        let split = paint_line_spans(
            &plain,
            0,
            0,
            4,
            Some(&(0..2)),
            theme.selection_style(),
            None,
            &[],
            Color::Red,
            false,
        );
        assert!(split.len() >= 2, "{split:?}");

        let marked = paint_line_spans(
            &plain,
            0,
            0,
            4,
            None,
            Style::default(),
            None,
            &[3..7],
            Color::Red,
            false,
        );
        assert!(
            marked
                .iter()
                .any(|span| span.style.underline_color == Some(Color::Red)),
            "{marked:?}"
        );

        let blank = plain_line_spans("\n", style);
        let selected = paint_line_spans(
            &blank,
            0,
            0,
            4,
            Some(&(0..1)),
            theme.selection_style(),
            None,
            &[],
            Color::Red,
            false,
        );
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].content.as_ref(), " ");
    }

    #[test]
    fn idun_editor_base_uses_the_text_color() {
        let mut app = App::new(&[], true);
        app.idun_palette
            .set(IdunRole::Text, parse_idun_color("yellow").unwrap());
        app.idun_palette
            .set(IdunRole::Chrome, parse_idun_color("green").unwrap());
        let style = editor_base_style(app.idun, &app.idun_palette, app.current_theme());
        assert_eq!(style.fg, Some(Color::LightYellow));
        assert_eq!(style.bg, Some(Color::Black));
    }
}
