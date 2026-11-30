// Ratatui Layout helpers.
// Keeps layout concerns separate from rendering details.

#![allow(dead_code)]

use ratatui::layout::{Constraint, Direction, Layout, Rect};

/// Total rows occupied by the header (menu bar only — no separator rule).
/// Mouse hit-testing and hardware-cursor Y math add this as an offset.
pub const HEADER_ROWS: u16 = 1;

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

/// Simple centered popup area.
pub fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let popup_width = area.width * percent_x / 100;
    let popup_height = area.height * percent_y / 100;
    let x = (area.width.saturating_sub(popup_width)) / 2;
    let y = (area.height.saturating_sub(popup_height)) / 2;
    Rect::new(
        x,
        y,
        popup_width.min(area.width),
        popup_height.min(area.height),
    )
}
