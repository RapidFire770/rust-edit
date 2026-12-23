// Button component for dialog popups. Provides consistent button rendering,
// hover states, and keyboard navigation support.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::theme::Theme;
use crate::ui::layout::POPUP_PAD;

/// State of a button for visual feedback
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonState {
    /// Default appearance
    Normal,
    /// Mouse over but not keyboard-selected
    Hovered,
    /// Keyboard-selected via arrows
    Selected,
}

/// A single button with label and state
#[derive(Debug, Clone)]
pub struct Button<'a> {
    pub label: &'a str,
    pub state: ButtonState,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            state: ButtonState::Normal,
        }
    }
}

/// Manages a group of 2 buttons with navigation and hit-testing
pub struct ButtonGroup<'a> {
    pub buttons: [Button<'a>; 2],
    pub selected_index: usize,
    pub hovered_index: Option<usize>,
}

impl<'a> ButtonGroup<'a> {
    pub fn new(labels: [&'a str; 2]) -> Self {
        Self {
            buttons: [Button::new(labels[0]), Button::new(labels[1])],
            selected_index: 0,
            hovered_index: None,
        }
    }

    /// Render the buttons centered in a popup `popup_w` columns wide.
    pub fn render(&self, theme: &Theme, popup_w: u16) -> Line<'static> {
        button_line(
            &[self.buttons[0].label, self.buttons[1].label],
            active_button(&self.buttons),
            popup_w,
            theme,
        )
    }

    /// Select the left button (index 0)
    pub fn left(&mut self) {
        self.selected_index = 0;
        self.buttons[0].state = ButtonState::Selected;
        self.buttons[1].state = ButtonState::Normal;
    }

    /// Select the right button (index 1)
    pub fn right(&mut self) {
        self.selected_index = 1;
        self.buttons[0].state = ButtonState::Normal;
        self.buttons[1].state = ButtonState::Selected;
    }

    /// Update hover state based on mouse position
    pub fn set_hover(&mut self, index: Option<usize>) {
        self.hovered_index = index;

        match index {
            Some(idx) if idx < 2 => {
                self.buttons[idx].state = ButtonState::Hovered;
                self.buttons[1 - idx].state = ButtonState::Normal;
                if self.selected_index == idx {
                    self.selected_index = idx;
                }
            }
            _ => {
                self.buttons[0].state = if self.selected_index == 0 {
                    ButtonState::Selected
                } else {
                    ButtonState::Normal
                };
                self.buttons[1].state = if self.selected_index == 1 {
                    ButtonState::Selected
                } else {
                    ButtonState::Normal
                };
            }
        }
    }
}

/// A button group of arbitrary length. Used by popups that need three or more
/// buttons (e.g. the file browser's `[ Up ] [ Recent ] [ Hidden ] [ Cancel ]`).
///
/// The existing two-button [`ButtonGroup`] is kept untouched so `confirm.rs`
/// and its tests remain stable.
pub struct ButtonRow<'a> {
    pub buttons: Vec<Button<'a>>,
    pub selected_index: usize,
    pub hovered_index: Option<usize>,
}

impl<'a> ButtonRow<'a> {
    /// Caller owns the slice lifetimes; internal `Vec` copies the `Button`s.
    pub fn new(labels: &[&'a str]) -> Self {
        assert!(!labels.is_empty(), "ButtonRow needs at least one label");
        let mut buttons: Vec<Button<'a>> = labels.iter().map(|l| Button::new(l)).collect();
        buttons[0].state = ButtonState::Selected;
        Self {
            buttons,
            selected_index: 0,
            hovered_index: None,
        }
    }

    /// Screen columns `(start, end)` of each footer button in `popup`.
    /// [`button_line`] and [`idun_button_line`] paint the same columns, so
    /// hover and click agree with the renderer.
    pub fn button_x_ranges(popup: Rect, labels: &[&str], idun: bool) -> Vec<(u16, u16)> {
        let (lead, gap) = if idun {
            (POPUP_PAD, BUTTON_GAP)
        } else {
            footer_spacing(popup.width, labels)
        };
        let mut ranges = Vec::with_capacity(labels.len());
        let mut cursor = popup.x.saturating_add(1).saturating_add(lead);
        for label in labels {
            let end = cursor.saturating_add(label.chars().count() as u16);
            ranges.push((cursor, end));
            cursor = end.saturating_add(gap);
        }
        ranges
    }

    /// Select an explicit index. Hover state is preserved independently.
    pub fn select(&mut self, idx: Option<usize>) {
        self.selected_index = idx.unwrap_or(self.selected_index);
        for (i, b) in self.buttons.iter_mut().enumerate() {
            b.state = if i == self.selected_index {
                ButtonState::Selected
            } else {
                ButtonState::Normal
            };
        }
        // Re-apply hover last so it wins over selection visuals.
        if let Some(h) = self.hovered_index {
            if h < self.buttons.len() {
                self.buttons[h].state = ButtonState::Hovered;
            }
        }
    }

    /// Update hover state from a mouse position (or `None` when the cursor
    /// leaves all buttons). Selection is preserved. While a hover is active
    /// only the hovered button is highlighted (matching `ButtonGroup`).
    pub fn set_hover(&mut self, idx: Option<usize>) {
        self.hovered_index = idx;
        for (i, b) in self.buttons.iter_mut().enumerate() {
            b.state = match (idx, i == self.selected_index) {
                (Some(h), _) if h == i => ButtonState::Hovered,
                (Some(_), _) => ButtonState::Normal,
                (_, true) => ButtonState::Selected,
                _ => ButtonState::Normal,
            };
        }
    }

    /// Render the buttons centered in a popup `popup_w` columns wide.
    pub fn render(&self, theme: &Theme, popup_w: u16) -> Line<'static> {
        let labels: Vec<&str> = self.buttons.iter().map(|b| b.label).collect();
        button_line(&labels, active_button(&self.buttons), popup_w, theme)
    }
}

/// Columns between two footer buttons.
const BUTTON_GAP: u16 = 3;

fn active_button(buttons: &[Button]) -> Option<usize> {
    buttons.iter().position(|b| b.state != ButtonState::Normal)
}

/// Columns a footer needs, padding and borders included.
pub fn footer_popup_width(labels: &[&str]) -> u16 {
    let text: usize = labels.iter().map(|l| l.chars().count()).sum();
    let gaps = labels.len().saturating_sub(1) as u16 * BUTTON_GAP;
    text as u16 + gaps + 2 * POPUP_PAD + 2
}

/// `(lead, gap)` that center the buttons between the popup's borders. The gap
/// closes up on a narrow terminal so the last button stays inside the popup.
fn footer_spacing(popup_w: u16, labels: &[&str]) -> (u16, u16) {
    let inner = popup_w.saturating_sub(2);
    let text = labels.iter().map(|l| l.chars().count()).sum::<usize>() as u16;
    let gaps = labels.len().saturating_sub(1) as u16;
    let room = inner.saturating_sub(text + 2 * POPUP_PAD);
    let gap = (room / gaps.max(1)).clamp(1, BUTTON_GAP);
    (inner.saturating_sub(text + gap * gaps) / 2, gap)
}

/// Desktop dialog footer. The active button is accent and bold.
pub fn button_line(
    labels: &[&str],
    active: Option<usize>,
    popup_w: u16,
    theme: &Theme,
) -> Line<'static> {
    let accent_bold = Style::default()
        .fg(Color::from(&theme.accent))
        .add_modifier(Modifier::BOLD);
    let dim = Style::default().fg(Color::from(&theme.editor_fg));
    let (lead, gap) = footer_spacing(popup_w, labels);

    let mut spans = vec![Span::raw(" ".repeat(lead as usize))];
    for (i, label) in labels.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(" ".repeat(gap as usize)));
        }
        let style = if active == Some(i) { accent_bold } else { dim };
        spans.push(Span::styled((*label).to_string(), style));
    }
    Line::from(spans)
}

/// Idun (C64) dialog footer: `>` replaces the space before the selected label.
/// The row starts at the text column. Spacing matches
/// [`ButtonRow::button_x_ranges`].
pub fn idun_button_line(labels: &[&str], selected: Option<usize>, theme: &Theme) -> Line<'static> {
    let accent = Style::default().fg(Color::from(&theme.accent));
    let dim = Style::default().fg(Color::from(&theme.editor_fg));

    let mut spans: Vec<Span<'static>> = Vec::new();
    let lead = if selected == Some(0) {
        vec![Span::raw(" "), Span::styled(">", accent)]
    } else {
        vec![Span::raw("  ")]
    };
    spans.extend(lead);

    for (i, label) in labels.iter().enumerate() {
        if i > 0 {
            if selected == Some(i) {
                spans.push(Span::raw("  "));
                spans.push(Span::styled(">", accent));
            } else {
                spans.push(Span::raw("   "));
            }
        }
        let style = if selected == Some(i) { accent } else { dim };
        spans.push(Span::styled((*label).to_string(), style));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_button_group_creation() {
        let group = ButtonGroup::new(["Save", "Cancel"]);
        assert_eq!(group.selected_index, 0);
        assert_eq!(group.hovered_index, None);
        assert_eq!(group.buttons[0].label, "Save");
        assert_eq!(group.buttons[1].label, "Cancel");
    }

    #[test]
    fn test_left_navigation() {
        let mut group = ButtonGroup::new(["Save", "Cancel"]);
        group.right();
        group.left();
        assert_eq!(group.selected_index, 0);
        assert_eq!(group.buttons[0].state, ButtonState::Selected);
        assert_eq!(group.buttons[1].state, ButtonState::Normal);
    }

    #[test]
    fn test_right_navigation() {
        let mut group = ButtonGroup::new(["Save", "Cancel"]);
        group.right();
        assert_eq!(group.selected_index, 1);
        assert_eq!(group.buttons[0].state, ButtonState::Normal);
        assert_eq!(group.buttons[1].state, ButtonState::Selected);
    }

    #[test]
    fn test_hover_state() {
        let mut group = ButtonGroup::new(["Save", "Cancel"]);
        group.set_hover(Some(0));
        assert_eq!(group.hovered_index, Some(0));
        assert_eq!(group.buttons[0].state, ButtonState::Hovered);
        assert_eq!(group.buttons[1].state, ButtonState::Normal);

        group.set_hover(None);
        assert_eq!(group.hovered_index, None);
        assert_eq!(group.buttons[0].state, ButtonState::Selected);
    }
}

#[cfg(test)]
mod button_row_tests {
    use super::*;
    use crate::theme::{ColorDef, Theme};
    use ratatui::style::Color;

    #[test]
    fn button_row_creation_and_default_selection() {
        let row = ButtonRow::new(&["A", "B", "C"]);
        assert_eq!(row.buttons.len(), 3);
        assert_eq!(row.selected_index, 0);
        assert_eq!(row.hovered_index, None);
        assert_eq!(row.buttons[0].state, ButtonState::Selected);
        assert_eq!(row.buttons[1].state, ButtonState::Normal);
    }

    #[test]
    fn button_row_set_hover_clears_others() {
        let mut row = ButtonRow::new(&["A", "B", "C"]);
        row.set_hover(Some(2));
        assert_eq!(row.hovered_index, Some(2));
        assert_eq!(row.buttons[2].state, ButtonState::Hovered);
        // Non-hovered, non-selected -> Normal.
        assert_eq!(row.buttons[0].state, ButtonState::Normal);
        assert_eq!(row.buttons[1].state, ButtonState::Normal);

        row.set_hover(None);
        assert_eq!(row.buttons[0].state, ButtonState::Selected);
    }

    #[test]
    fn button_row_render_smoke() {
        // Just confirm it produces N styled spans + separators without panic.
        let mut row = ButtonRow::new(&["[ A ]", "[ B ]", "[ C ]"]);
        row.set_hover(Some(1));
        let _line = row.render(&Theme::dark_red(), 40);
    }

    #[test]
    fn painted_buttons_sit_on_the_hit_test_columns() {
        let labels = ["[ Up ]", "[ Use folder ]", "[ Cancel ]"];
        for (width, idun) in [(80, true), (80, false), (45, false), (38, false)] {
            let popup = Rect::new(4, 2, width, 9);
            let line = if idun {
                idun_button_line(&labels, None, &Theme::idun())
            } else {
                button_line(&labels, None, width, &Theme::dark_red())
            };
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            for (label, (start, end)) in labels
                .iter()
                .zip(ButtonRow::button_x_ranges(popup, &labels, idun))
            {
                let from = (start - popup.x - 1) as usize;
                let to = (end - popup.x - 1) as usize;
                assert_eq!(text.get(from..to), Some(*label), "width {width}");
            }
        }
    }

    #[test]
    fn footer_popup_width_leaves_the_padding_on_both_sides() {
        let labels = ["[ Up ]", "[ Cancel ]"];
        let popup = Rect::new(0, 0, footer_popup_width(&labels), 9);
        let ranges = ButtonRow::button_x_ranges(popup, &labels, false);
        assert_eq!(ranges[0].0, 1 + POPUP_PAD);
        assert_eq!(ranges[1].0 - ranges[0].1, BUTTON_GAP);
        assert_eq!(ranges[1].1, popup.width - 1 - POPUP_PAD);
    }

    #[test]
    fn idun_button_line_uses_accent_and_editor_fg_without_bold() {
        let mut theme = Theme::idun();
        theme.accent = ColorDef::Named("lightred".to_string());
        theme.editor_fg = ColorDef::Named("cyan".to_string());
        let line = idun_button_line(&["[ Save ]", "[ Cancel ]"], Some(0), &theme);
        let save = line.spans.iter().find(|s| s.content == "[ Save ]").unwrap();
        let cancel = line
            .spans
            .iter()
            .find(|s| s.content == "[ Cancel ]")
            .unwrap();
        assert_eq!(save.style.fg, Some(Color::LightRed));
        assert_eq!(cancel.style.fg, Some(Color::Cyan));
        assert!(save.style.add_modifier.is_empty());
    }

    #[test]
    fn idun_button_line_marks_the_first_label() {
        let line = idun_button_line(
            &["[ Open ]", "[ Browse ]", "[ Cancel ]"],
            Some(0),
            &Theme::idun(),
        );
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, " >[ Open ]   [ Browse ]   [ Cancel ]");
        assert!(!text.contains('…'));
    }

    #[test]
    fn idun_button_line_marks_the_selected_label() {
        let line = idun_button_line(
            &["[ Open ]", "[ Browse ]", "[ Cancel ]"],
            Some(1),
            &Theme::idun(),
        );
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, "  [ Open ]  >[ Browse ]   [ Cancel ]");
        assert!(!text.contains('…'));
    }
}
