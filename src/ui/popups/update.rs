// New-release prompt. `update.rs` does the checking and installing. This module
// is paint and hit-test geometry only (AGENTS §6, one popup = one file).

use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;

use crate::theme::Theme;
use crate::ui::button::{button_line, idun_button_line};
use crate::ui::layout::popup_lines;
use crate::update::{Release, VERSION};

pub struct UpdatePrompt {
    pub release: Release,
    /// Set once the user picks Update. The only button left is Hide.
    pub installing: bool,
    pub selected: usize,
    pub button_hover: Option<usize>,
}

impl UpdatePrompt {
    pub fn new(release: Release) -> Self {
        Self {
            release,
            installing: false,
            selected: 0,
            button_hover: None,
        }
    }

    pub fn button_labels(&self) -> &'static [&'static str] {
        if self.installing {
            &["[ Hide ]"]
        } else {
            &["[ Update ]", "[ Later ]", "[ Skip this version ]"]
        }
    }
}

pub fn update_rect(area: Rect, idun: bool) -> Rect {
    if idun {
        return area;
    }
    let (w, h) = (60.min(area.width), 8.min(area.height));
    Rect::new((area.width - w) / 2, (area.height - h) / 2, w, h)
}

/// Screen y of the button row (matches `render`).
pub fn button_row_y(popup: Rect) -> u16 {
    popup.y + 5
}

pub fn render(f: &mut Frame, area: Rect, theme: &Theme, prompt: &UpdatePrompt, idun: bool) {
    let popup = update_rect(area, idun);
    let mut block = Block::default()
        .title(" Update ")
        .borders(Borders::ALL)
        .style(theme.editor_bg_style());
    if idun {
        block = block.border_set(crate::idun::ASCII_BORDER);
    }

    let version = &prompt.release.version;
    let text = if prompt.installing {
        [
            format!("  Installing rust-edit {version}..."),
            "  You can hide this and keep working.".to_string(),
        ]
    } else {
        [
            format!("  rust-edit {version} is available. You have {VERSION}."),
            "  Install it now? Your open files are not touched.".to_string(),
        ]
    };
    let labels = prompt.button_labels();
    let buttons = if idun {
        idun_button_line(labels, Some(prompt.selected), theme)
    } else {
        let active = prompt.button_hover.unwrap_or(prompt.selected);
        button_line(labels, Some(active), popup.width, theme)
    };
    let [first, second] = text;
    let lines = vec![
        Line::from(""),
        Line::from(first),
        Line::from(second),
        Line::from(""),
        buttons,
    ];

    f.render_widget(Clear, popup);
    f.render_widget(block, popup);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().fg(Color::from(&theme.editor_fg))),
        popup_lines(popup),
    );
}
