// Batch highlight tokens into ratatui spans (hscroll / selection / wrap clip).
// Splits only at those edges — never one Span per character unless styles differ.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;
use std::ops::Range;

/// Turn highlight token spans into batched ratatui spans.
/// Splits only at hscroll, selection edges, and optional absolute-byte clip
/// (wrapped sub-rows). Never one Span per character unless styles actually differ.
/// Columns follow `wrap::char_cols`: a tab paints as spaces to the next stop,
/// counted from the row start, and a tab or wide character cut by `hscroll_cols`
/// paints its visible columns as spaces. Ratatui would drop the tab outright.
#[allow(clippy::too_many_arguments)] // clip, selection, and spell marks share one paint loop
pub fn paint_line_spans(
    highlight: &[Span<'static>],
    line_start_byte: usize,
    hscroll_cols: usize,
    tab: usize,
    selection: Option<&Range<usize>>,
    selection_style: Style,
    byte_clip: Option<Range<usize>>,
    misspellings: &[Range<usize>],
    spell_color: Color,
    spell_as_color: bool,
) -> Vec<Span<'static>> {
    let tab = tab.max(1);
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut run = String::new();
    let mut run_style: Option<Style> = None;
    let mut byte_in_line = 0usize;
    let mut col = 0usize;

    for sp in highlight {
        for ch in sp.content.chars() {
            let abs_byte = line_start_byte + byte_in_line;
            byte_in_line += ch.len_utf8();
            if byte_clip
                .as_ref()
                .is_some_and(|clip| !clip.contains(&abs_byte))
            {
                continue;
            }
            let start = col;
            col += crate::wrap::char_cols(ch, start, tab);
            if col <= hscroll_cols && start < hscroll_cols {
                continue;
            }
            let selected = selection.is_some_and(|sel| sel.contains(&abs_byte));
            let mut style = sp.style;
            if misspellings.iter().any(|range| range.contains(&abs_byte)) {
                style = if spell_as_color {
                    style.fg(spell_color)
                } else {
                    style
                        .add_modifier(Modifier::UNDERLINED)
                        .underline_color(spell_color)
                };
            }
            if selected {
                style = style.patch(selection_style);
            }
            if let Some(prev) = run_style.filter(|prev| *prev != style) {
                out.push(Span::styled(std::mem::take(&mut run), prev));
            }
            run_style = Some(style);
            if ch == '\t' || start < hscroll_cols {
                let shown = col - start.max(hscroll_cols);
                run.extend(std::iter::repeat_n(' ', shown));
            } else {
                run.push(ch);
            }
        }
    }
    if let Some(style) = run_style {
        if !run.is_empty() {
            out.push(Span::styled(run, style));
        }
    }

    // Syntect yields `[Span { content: "" }]` for blank lines, so treat "no
    // visible chars produced" the same as an empty highlight: emit a space
    // when selection covers this line's start (skip wrapped continuation rows).
    if out.is_empty()
        && hscroll_cols == 0
        && selection.is_some_and(|sel| sel.contains(&line_start_byte))
        && byte_clip
            .as_ref()
            .is_none_or(|clip| clip.contains(&line_start_byte))
    {
        out.push(Span::styled(" ", selection_style));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::paint_line_spans;
    use ratatui::style::{Color, Modifier, Style};
    use ratatui::text::Span;

    fn hl(text: &str, color: Color) -> Span<'static> {
        Span::styled(text.to_string(), Style::default().fg(color))
    }

    fn text_of(spans: &[Span<'static>]) -> String {
        spans.iter().map(|sp| sp.content.as_ref()).collect()
    }

    #[test]
    fn tab_paints_as_spaces_to_the_next_stop() {
        let out = paint_line_spans(
            &[hl("a\tb", Color::Red)],
            0,
            0,
            4,
            None,
            Style::default(),
            None,
            &[],
            Color::Red,
            false,
        );
        assert_eq!(text_of(&out), "a   b");
    }

    #[test]
    fn hscroll_inside_a_tab_or_wide_char_paints_the_visible_columns() {
        let tab = paint_line_spans(
            &[hl("\tx", Color::Red)],
            0,
            1,
            4,
            None,
            Style::default(),
            None,
            &[],
            Color::Red,
            false,
        );
        assert_eq!(text_of(&tab), "   x");
        let wide = paint_line_spans(
            &[hl("日x", Color::Red)],
            0,
            1,
            4,
            None,
            Style::default(),
            None,
            &[],
            Color::Red,
            false,
        );
        assert_eq!(text_of(&wide), " x");
    }

    #[test]
    fn keeps_whole_span_when_no_selection_or_hscroll() {
        let out = paint_line_spans(
            &[hl("fn ", Color::Red), hl("main", Color::Blue)],
            0,
            0,
            4,
            None,
            Style::default(),
            None,
            &[],
            Color::Red,
            false,
        );
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].content, "fn ");
        assert_eq!(out[1].content, "main");
    }

    #[test]
    fn splits_only_at_selection_edges() {
        let sel = 3..7; // "main"
        let out = paint_line_spans(
            &[hl("fn main()", Color::White)],
            0,
            0,
            4,
            Some(&sel),
            Style::default().bg(Color::Blue),
            None,
            &[],
            Color::Red,
            false,
        );
        let joined: String = out.iter().map(|s| s.content.clone().into_owned()).collect();
        assert_eq!(joined, "fn main()");
        assert!(out.len() >= 3, "unselected + selected + unselected");
        assert_eq!(out[1].content, "main");
    }

    #[test]
    fn hscroll_drops_prefix_without_per_char_spans() {
        let out = paint_line_spans(
            &[hl("abcdefghij", Color::White)],
            0,
            4,
            4,
            None,
            Style::default(),
            None,
            &[],
            Color::Red,
            false,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].content, "efghij");
    }

    #[test]
    fn byte_clip_keeps_sub_row_run() {
        // line_start_byte=0, clip bytes 3..7 of "abcdefghij" => "defg" as one span
        let out = paint_line_spans(
            &[hl("abcdefghij", Color::White)],
            0,
            0,
            4,
            None,
            Style::default(),
            Some(3..7),
            &[],
            Color::Red,
            false,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].content, "defg");
    }

    #[test]
    fn empty_highlight_emits_selection_space() {
        let sel = 0..1;
        let style = Style::default().bg(Color::Blue);
        let out = paint_line_spans(
            &[],
            0,
            0,
            4,
            Some(&sel),
            style,
            None,
            &[],
            Color::Red,
            false,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].content, " ");
        assert_eq!(out[0].style, style);
    }

    #[test]
    fn empty_content_span_still_emits_selection_space() {
        let sel = 0..1;
        let style = Style::default().bg(Color::Blue);
        let out = paint_line_spans(
            &[Span::raw("")],
            0,
            0,
            4,
            Some(&sel),
            style,
            None,
            &[],
            Color::Red,
            false,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].content, " ");
        assert_eq!(out[0].style, style);
    }

    #[test]
    fn empty_content_span_skips_selection_space_on_wrapped_continuation() {
        // Continuation rows: clip does not contain line_start_byte.
        let sel = 0..1;
        let style = Style::default().bg(Color::Blue);
        let out = paint_line_spans(
            &[Span::raw("")],
            0,
            0,
            4,
            Some(&sel),
            style,
            Some(1..5),
            &[],
            Color::Red,
            false,
        );
        assert!(out.is_empty());
    }

    #[test]
    fn empty_content_span_emits_when_clip_contains_line_start() {
        let sel = 0..1;
        let style = Style::default().bg(Color::Blue);
        let out = paint_line_spans(
            &[Span::raw("")],
            0,
            0,
            4,
            Some(&sel),
            style,
            Some(0..1),
            &[],
            Color::Red,
            false,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].content, " ");
        assert_eq!(out[0].style, style);
    }

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn misspelling_underlines_only_that_word_and_keeps_selection() {
        let out = paint_line_spans(
            &[hl("say teh now", Color::White)],
            0,
            0,
            4,
            Some(&(0..3)),
            Style::default().bg(Color::Blue),
            None,
            &[4..7],
            Color::Red,
            false,
        );
        let teh = out.iter().find(|span| span.content == "teh").unwrap();
        assert!(teh.style.add_modifier.contains(Modifier::UNDERLINED));
        assert_eq!(teh.style.underline_color, Some(Color::Red));
        assert_eq!(teh.style.fg, Some(Color::White));
        let say = out.iter().find(|span| span.content == "say").unwrap();
        assert!(!say.style.add_modifier.contains(Modifier::UNDERLINED));
        assert_eq!(say.style.bg, Some(Color::Blue));
    }

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn misspelling_as_color_when_idun_mode() {
        let spell = Color::LightRed;
        let out = paint_line_spans(
            &[hl("say teh now", Color::White)],
            0,
            0,
            4,
            None,
            Style::default(),
            None,
            &[4..7],
            spell,
            true,
        );
        let teh = out.iter().find(|span| span.content == "teh").unwrap();
        assert_eq!(teh.style.fg, Some(spell));
        assert!(!teh.style.add_modifier.contains(Modifier::UNDERLINED));
    }
}
