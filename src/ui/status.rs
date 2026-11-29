// Status bar.
// Presentation only.

use ratatui::layout::Rect;
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::App;

pub fn render(f: &mut Frame, area: Rect, app: &App) {
    let text = status_line(app, area.width as usize);
    let status = Paragraph::new(text).style(app.current_theme().status_style());
    f.render_widget(status, area);
}

pub(crate) fn status_line(app: &App, width: usize) -> String {
    let buf = app.active_buffer();
    let (row, col) = buf.cursor_position();
    let path = buf
        .path
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "[No Name]".into());
    let modified = if buf.is_modified {
        if app.idun {
            "*"
        } else {
            "•"
        }
    } else {
        ""
    };
    let lang = buf.language.label();

    // Everything after the path is fixed-width content that must stay visible.
    // Truncate the path from the left when it would push these off-screen.
    // A long format notice may still overflow a tiny terminal; trim the rest
    // from the right so the bar always fits.
    let hint_override = if app.format_status.is_some() {
        app.format_status.as_deref()
    } else if buf.read_only {
        Some("Read-only")
    } else {
        None
    };
    let mut fixed_rest = status_fixed_rest(
        lang,
        row + 1,
        col + 1,
        buf.line_count(),
        hint_override,
        app.idun,
        app.select_latched,
    );
    let modified_len = modified.chars().count();
    if 1 + modified_len + fixed_rest.chars().count() > width {
        let max_rest = width.saturating_sub(1 + modified_len);
        fixed_rest = fixed_rest.chars().take(max_rest).collect();
    }
    let fixed_width = 1 + modified_len + fixed_rest.chars().count();
    let available = width.saturating_sub(fixed_width);
    let path_display = truncate_left(&path, available);

    format!(" {}{}{}", path_display, modified, fixed_rest)
}

/// Fixed-width suffix of the status bar (language, cursor, line count, hint).
/// When `format_status` is set, it replaces the `Ctrl+Q quit | F1 help` hint.
pub(crate) fn status_fixed_rest(
    lang: &str,
    row_1based: usize,
    col_1based: usize,
    lines: usize,
    format_status: Option<&str>,
    idun: bool,
    select_latched: bool,
) -> String {
    let hint = format_status.unwrap_or(if idun && select_latched {
        "Sel  Ctrl+Q quit  Ctrl+G help"
    } else if idun {
        "Ctrl+Q quit  Ctrl+G help"
    } else {
        "Ctrl+Q quit  |  F1 help"
    });
    format!(
        "  |  {}  |  Ln {}, Col {}  |  {} lines  |  {} ",
        lang, row_1based, col_1based, lines, hint
    )
}

/// Shorten `s` from the left with an ellipsis so it fits in `max_chars`
/// columns (char count, matching the wrap module's width convention).
/// The tail is kept so the file name stays visible.
fn truncate_left(s: &str, max_chars: usize) -> String {
    let n = s.chars().count();
    if n <= max_chars {
        return s.to_string();
    }
    if max_chars < 3 {
        return s.chars().skip(n - max_chars).collect();
    }
    let keep = max_chars - 3;
    let suffix: String = s.chars().skip(n - keep).collect();
    format!("...{}", suffix)
}

#[cfg(test)]
mod tests {
    use super::{status_fixed_rest, status_line, truncate_left};

    #[test]
    fn short_string_unchanged() {
        assert_eq!(truncate_left("abc", 5), "abc");
    }

    #[test]
    fn exact_fit_unchanged() {
        assert_eq!(truncate_left("abc", 3), "abc");
    }

    #[test]
    fn long_string_truncated_with_ellipsis() {
        // 28 chars; keep last 7 after the ellipsis.
        let out = truncate_left("/home/user/projects/file.txt", 10);
        assert_eq!(out, "...ile.txt");
        assert_eq!(out.chars().count(), 10);
    }

    #[test]
    fn tiny_width_has_no_room_for_ellipsis() {
        let out = truncate_left("abcdef", 2);
        assert_eq!(out, "ef");
    }

    #[test]
    fn zero_width_is_empty() {
        assert_eq!(truncate_left("abcdef", 0), "");
    }

    #[test]
    fn multibyte_chars_counted_per_char() {
        // 6 chars (a,b,c,é,中,x); keep the last 2 after the ellipsis.
        // Byte-based counting would break this, so it must be char-based.
        let out = truncate_left("abcé中x", 5);
        assert_eq!(out, "...中x");
        assert_eq!(out.chars().count(), 5);
    }

    #[test]
    fn status_read_only_hint_when_no_format_notice() {
        let rest = status_fixed_rest("Plain", 1, 1, 1, Some("Read-only"), false, false);
        assert!(rest.contains("Read-only"));
        assert!(!rest.contains("Ctrl+Q quit"));
    }

    #[test]
    fn status_prefers_format_notice() {
        let rest = status_fixed_rest(
            "Rust",
            1,
            1,
            10,
            Some("Formatted with rustfmt"),
            false,
            false,
        );
        assert!(rest.contains("Formatted with rustfmt"));
        assert!(!rest.contains("Ctrl+Q quit"));
        assert!(rest.contains("Ln 1, Col 1"));
        assert!(rest.contains("10 lines"));
    }

    #[test]
    fn idun_status_uses_star_and_ctrl_g() {
        let mut app = crate::app::App::new(&[], true);
        app.active_buffer_mut().insert("hi");
        let line = status_line(&app, 80);
        assert!(line.contains('*'), "{line}");
        assert!(!line.contains('•'), "{line}");
        assert!(line.contains("Ctrl+Q quit  Ctrl+G help"), "{line}");
        assert!(!line.contains("F1"), "{line}");
        assert!(line.chars().count() <= 80, "{line}");
    }

    #[test]
    fn status_hint_stays_f1_when_idun_is_off() {
        let rest = status_fixed_rest("Rust", 1, 1, 1, None, false, false);
        assert!(rest.contains("Ctrl+Q quit  |  F1 help"));
        assert!(!rest.contains("Ctrl+G"));
    }

    #[test]
    fn idun_status_shows_sel_while_the_latch_is_on() {
        let mut app = crate::app::App::new(&[], true);
        app.select_latched = true;
        let line = status_line(&app, 80);
        assert!(line.contains("Sel"), "{line}");
        app.select_latched = false;
        let line = status_line(&app, 80);
        assert!(!line.contains("Sel"), "{line}");
    }
}
