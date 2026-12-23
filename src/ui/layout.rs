// Ratatui Layout helpers.
// Keeps layout concerns separate from rendering details.

use ratatui::layout::{Constraint, Direction, Layout, Rect};

/// Total rows occupied by the header (menu bar only — no separator rule).
/// Mouse hit-testing and hardware-cursor Y math add this as an offset.
pub const HEADER_ROWS: u16 = 1;

/// Blank columns between a popup's side borders and its text.
pub const POPUP_PAD: u16 = 2;

/// Where a popup paints its lines: inside the border, without the right
/// padding. Each line starts with its own left padding, because a list row
/// draws its `> ` marker there.
pub fn popup_lines(popup: Rect) -> Rect {
    Rect::new(
        popup.x.saturating_add(1),
        popup.y.saturating_add(1),
        popup.width.saturating_sub(2 + POPUP_PAD),
        popup.height.saturating_sub(2),
    )
}

/// The text columns of a popup, with the padding taken off both sides.
pub fn popup_text(popup: Rect) -> Rect {
    let lines = popup_lines(popup);
    Rect::new(
        lines.x.saturating_add(POPUP_PAD),
        lines.y,
        lines.width.saturating_sub(POPUP_PAD),
        lines.height,
    )
}

/// Returns the main three areas: header (1), editor (flex), status (1).
pub fn main_layout(area: Rect) -> Vec<Rect> {
    Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(HEADER_ROWS), // header
            Constraint::Min(1),              // editor
            Constraint::Length(1),           // status
        ])
        .split(area)
        .to_vec()
}

/// Editor band above a find bar of `rows` lines. `rows` is at least 1.
pub fn editor_with_find_layout(area: Rect, rows: u16) -> (Rect, Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(rows.max(1))])
        .split(area);
    (chunks[0], chunks[1])
}
