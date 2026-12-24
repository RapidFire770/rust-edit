//! rust-edit — terminal text & code editor (Ratatui TUI)

#![allow(unreachable_patterns)]

mod app;
mod basic;
mod buffer;
mod config;
mod file_watch;
mod format;
mod fs_access;
mod highlight_cache;
mod idun;
mod project_files;
mod project_tree;
mod spellcheck;
mod symbol_c_family;
mod symbol_families;
mod symbols;
mod syntax;
mod theme;
mod themes;
mod ui;
mod update;
mod utils;
mod wrap;

use anyhow::Result;
use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
        EnableFocusChange, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
        MouseButton, MouseEvent, MouseEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::{Backend, CrosstermBackend},
    layout::Rect,
    Frame, Terminal,
};
use std::io::stdout;
use std::time::{Duration, Instant};

use crate::app::{App, PopupFocus, ReloadChoice};
#[cfg(test)]
use crate::buffer::Buffer;
use crate::ui::find::FindFocus;
use crate::ui::popups;

#[cfg(target_env = "musl")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// What to do with CLI args before the terminal is initialized.
#[derive(Debug, PartialEq, Eq)]
enum Startup {
    /// Open these paths. Empty means the untitled placeholder.
    Run {
        files: Vec<String>,
        idun: Option<bool>,
    },
    /// Print `rust-edit <version>` and exit.
    Version,
    /// Print the option list and exit.
    Help,
    /// Compile one `.bas` file to a PRG and exit.
    Bas2Prg {
        input: String,
        output: Option<String>,
        step: u32,
        strip_rem: bool,
    },
    /// `--bas2prg` was given without a usable input or option. Says which.
    Bas2PrgUsage(&'static str),
}

/// `-h` and `--help` print the option list. `--version` and `-V` print the
/// version. The first of those flags wins. `--` ends flag parsing so a file
/// named `--help` can still be opened. `--bas2prg` compiles one `.bas` file
/// and exits. Every other argument is a path, including names that start
/// with `-`.
fn startup_from_args<I>(args: I) -> Startup
where
    I: IntoIterator,
    I::Item: AsRef<str>,
{
    let mut files = Vec::new();
    let mut literal = false;
    let mut idun = None;
    let mut bas2prg = false;
    let mut output = None;
    let mut step = None;
    let mut strip_rem = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let arg = arg.as_ref();
        if literal {
            files.push(arg.to_string());
            continue;
        }
        match arg {
            "--" => literal = true,
            "--version" | "-V" => return Startup::Version,
            "-h" | "--help" => return Startup::Help,
            "--bas2prg" => bas2prg = true,
            "--idun" | "--no-idun" if bas2prg => {
                return Startup::Bas2PrgUsage("--idun and --no-idun do not apply to --bas2prg")
            }
            "--idun" => idun = Some(true),
            "--no-idun" => idun = Some(false),
            "-o" | "--output" if bas2prg => match args.next() {
                Some(path) => output = Some(path.as_ref().to_string()),
                None => return Startup::Bas2PrgUsage("-o needs a file name"),
            },
            "--step" if bas2prg => {
                let Some(raw) = args.next() else {
                    return Startup::Bas2PrgUsage("--step needs a number");
                };
                let raw = raw.as_ref();
                if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Startup::Bas2PrgUsage("--step takes a whole number");
                }
                // A digit string past u32::MAX is still past 63999. compile
                // reports that range; it is not a usage error.
                step = Some(raw.parse::<u32>().unwrap_or(u32::MAX));
            }
            "--strip-rem" if bas2prg => strip_rem = true,
            other => files.push(other.to_string()),
        }
    }
    if !bas2prg {
        return Startup::Run { files, idun };
    }
    if idun.is_some() {
        return Startup::Bas2PrgUsage("--idun and --no-idun do not apply to --bas2prg");
    }
    if files.len() != 1 {
        return Startup::Bas2PrgUsage("give exactly one .bas file");
    }
    Startup::Bas2Prg {
        input: files.remove(0),
        output,
        step: step.unwrap_or(10),
        strip_rem,
    }
}

fn cli_help() -> String {
    format!(
        "\
rust-edit {version}
{description}

Usage:
  rust-edit [options] [FILE...]
  rust-edit --bas2prg [-o FILE] [--step N] [--strip-rem] FILE.bas

Options:
  -h, --help         Show this help and exit
  -V, --version      Print the version and exit
  --idun             Use the Idun cartridge layout for this run
  --no-idun          Use the desktop layout for this run
  --                 Treat every later argument as a file name

BASIC:
  --bas2prg          Compile one .bas file to a PRG and exit
  -o, --output FILE  Where to write the PRG (default: the .bas name with .prg)
  --step N           Line number step, default 10
  --strip-rem        Leave REM comments out of the PRG

The Idun layout turns on by itself when TERM is vt100.
Settings are kept in ~/.config/rust-edit/config.toml.
Press F1 in the editor for every shortcut.
",
        version = env!("CARGO_PKG_VERSION"),
        description = env!("CARGO_PKG_DESCRIPTION"),
    )
}

fn main() -> Result<()> {
    let (files, flag) = match startup_from_args(std::env::args().skip(1)) {
        Startup::Version => {
            println!("rust-edit {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Startup::Help => {
            print!("{}", cli_help());
            return Ok(());
        }
        Startup::Bas2PrgUsage(reason) => {
            eprintln!("rust-edit: {reason}");
            eprintln!("usage: rust-edit --bas2prg [-o FILE] [--step N] [--strip-rem] file.bas");
            std::process::exit(2);
        }
        Startup::Bas2Prg {
            input,
            output,
            step,
            strip_rem,
        } => {
            let text = match std::fs::read_to_string(&input) {
                Ok(text) => text,
                Err(err) => {
                    eprintln!("{input}: {err}");
                    std::process::exit(1);
                }
            };
            let read = |path: &std::path::Path| {
                std::fs::read_to_string(path).map_err(|err| err.to_string())
            };
            let bytes = match basic::compile(&text, &input, &read, step, strip_rem) {
                Ok(bytes) => bytes,
                Err(err) => {
                    eprintln!("{err}");
                    std::process::exit(1);
                }
            };
            let out = output
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| basic::prg_path(std::path::Path::new(&input)));
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    if let Err(err) = std::fs::create_dir_all(parent) {
                        eprintln!("{}: {err}", out.display());
                        std::process::exit(1);
                    }
                }
            }
            if let Err(err) = std::fs::write(&out, bytes) {
                eprintln!("{}: {err}", out.display());
                std::process::exit(1);
            }
            println!("wrote {}", out.display());
            return Ok(());
        }
        Startup::Run { files, idun } => (files, idun),
    };
    let (config, config_notice) = crate::config::Config::load();
    let idun_on = idun::active(
        idun::Setting::parse(&config.idun),
        std::env::var("TERM").ok().as_deref(),
        flag == Some(true),
        flag == Some(false),
    );
    restore_terminal_on_panic(idun_on);
    enable_raw_mode()?;
    let mut stdout = stdout();
    if idun_on {
        // No alternate screen, mouse, focus, or bracketed paste.
    } else {
        execute!(
            stdout,
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableFocusChange,
            EnableBracketedPaste
        )?;
    }
    let mut app = App::with_config(&files, idun_on, config, config_notice);
    app.can_update = update::is_installed_copy();
    if app.can_update && app.config.check_updates {
        app.update_job = Some(update::check());
    }
    let res = if idun_on {
        // Stdout's own buffer is 1 KB and flushes when full, so a full frame
        // went out in pieces and the slow C64 terminal showed it half drawn.
        // Ratatui flushes once per frame.
        let out = std::io::BufWriter::with_capacity(8 * 1024, stdout);
        let mut terminal = Terminal::new(idun::AnsiBackend::new(out))?;
        let res = run_app(&mut terminal, &mut app);
        terminal.clear()?;
        disable_raw_mode()?;
        terminal.show_cursor()?;
        res
    } else {
        let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;
        let res = run_app(&mut terminal, &mut app);
        disable_raw_mode()?;
        execute!(
            terminal.backend_mut(),
            LeaveAlternateScreen,
            DisableMouseCapture,
            DisableFocusChange,
            DisableBracketedPaste
        )?;
        terminal.show_cursor()?;
        res
    };

    if let Err(err) = res {
        eprintln!("Error: {:?}", err);
        std::process::exit(1);
    }

    Ok(())
}

/// A panic otherwise leaves the shell in raw mode, and on the desktop on the
/// alternate screen with mouse capture on, which looks like a hung terminal.
/// Put the terminal back before the default hook prints the message.
fn restore_terminal_on_panic(idun_on: bool) {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let mut out = stdout();
        if idun_on {
            let _ = execute!(out, crossterm::style::ResetColor, crossterm::cursor::Show);
        } else {
            let _ = execute!(
                out,
                LeaveAlternateScreen,
                DisableMouseCapture,
                DisableFocusChange,
                DisableBracketedPaste,
                crossterm::cursor::Show
            );
        }
        default_hook(info);
    }));
}

/// Blink interval for the software cursor blink.
const BLINK_INTERVAL: Duration = Duration::from_millis(533);
/// Long poll when the cursor is hidden.
const IDLE_POLL: Duration = Duration::from_secs(3600);
/// A lone Esc (Commodore ←) is flushed after this, not after `IDLE_POLL`.
const ESC_HOLD: Duration = Duration::from_millis(50);
/// Quiet time on the keyboard before an update popup may open.
const UPDATE_IDLE: Duration = Duration::from_secs(3);
/// Max wait while an update check or install has something to show.
const UPDATE_POLL: Duration = Duration::from_millis(200);
/// Max wait between disk-stamp checks when any buffer has a path.
const DISK_POLL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct HoverVisual {
    file_dialog_button_hover: Option<usize>,
    file_dialog_selected: usize,
    browser_button_hover: Option<usize>,
    browser_button_selected: usize,
    browser_list_hover: Option<usize>,
    confirm_button_hover: Option<usize>,
    reload_button_hover: Option<usize>,
    update_button_hover: Option<usize>,
    project_item_hover: Option<(usize, Option<usize>)>,
    configure_row_hover: Option<usize>,
    configure_button_hover: Option<usize>,
    themes_list_hover: Option<usize>,
    themes_button_hover: Option<usize>,
    spelling_row_hover: Option<usize>,
    spelling_button_hover: Option<usize>,
    dictionary_row_hover: Option<usize>,
    dictionary_button_hover: Option<usize>,
    dictionary_editor_hover: Option<usize>,
    basic_tool_button_hover: Option<usize>,
    project_picker_selected: usize,
    project_picker_button: usize,
    project_picker_hover: Option<usize>,
    menu_selected: usize,
}

/// Snapshot popup hover/selection for idle-mouse redraw decisions.
fn hover_visual(app: &App) -> HoverVisual {
    HoverVisual {
        file_dialog_button_hover: app.file_dialog_button_hover,
        file_dialog_selected: app.file_dialog_selected,
        browser_button_hover: app.browser_button_hover,
        browser_button_selected: app.browser_button_selected,
        browser_list_hover: app.browser_list_hover,
        confirm_button_hover: app.confirm_button_hover,
        reload_button_hover: app.reload_button_hover,
        project_item_hover: app
            .project_item
            .as_ref()
            .map(|state| (state.selected, state.button_hover)),
        update_button_hover: app.update_prompt.as_ref().and_then(|p| p.button_hover),
        configure_row_hover: app.configure_row_hover,
        configure_button_hover: app.configure_button_hover,
        themes_list_hover: app.themes_list_hover,
        themes_button_hover: app.themes_button_hover,
        spelling_row_hover: app.spelling.as_ref().and_then(|state| state.row_hover),
        spelling_button_hover: app.spelling.as_ref().and_then(|state| state.button_hover),
        dictionary_row_hover: app.dictionary.as_ref().and_then(|state| state.row_hover),
        dictionary_button_hover: app.dictionary.as_ref().and_then(|state| state.button_hover),
        dictionary_editor_hover: app
            .dictionary
            .as_ref()
            .and_then(|state| state.editor.as_ref().and_then(|editor| editor.button_hover)),
        basic_tool_button_hover: app.basic_tool_button_hover,
        project_picker_selected: app
            .project_picker
            .as_ref()
            .map(|state| state.selected)
            .unwrap_or(0),
        project_picker_button: app
            .project_picker
            .as_ref()
            .map(|state| state.button)
            .unwrap_or(0),
        project_picker_hover: app
            .project_picker
            .as_ref()
            .and_then(|state| state.row_hover),
        menu_selected: app.menu_selected,
    }
}

/// Remaining blink interval, or `IDLE_POLL` when hidden.
fn next_blink_timeout(last_blink: Instant, interval: Duration, should_blink: bool) -> Duration {
    if !should_blink {
        return IDLE_POLL;
    }
    let elapsed = last_blink.elapsed();
    if elapsed >= interval {
        Duration::ZERO
    } else {
        interval - elapsed
    }
}

/// True when the software cursor should toggle.
fn blink_is_due(last_blink: Instant, interval: Duration, should_blink: bool) -> bool {
    should_blink && last_blink.elapsed() >= interval
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TimeoutWake {
    blink_due: bool,
    dragging_edge: bool,
    spell_due: bool,
    disk_due: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WakePlan {
    check_disk: bool,
    toggle_cursor: bool,
    redraw: bool,
}

fn plan_timeout(wake: TimeoutWake) -> WakePlan {
    WakePlan {
        check_disk: wake.disk_due,
        toggle_cursor: wake.blink_due,
        redraw: wake.dragging_edge || wake.spell_due,
    }
}

/// Where a vertical mouse-wheel burst should go. Help, the file browser,
/// and Themes scroll their own content; every other popup swallows the
/// wheel so it cannot leak through to the editor underneath.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WheelTarget {
    Editor,
    Help,
    FileBrowser,
    ProjectFolder,
    Swallow,
    TabStrip,
    Themes,
    Dictionary,
    SidePanel(crate::ui::side_panel::Side),
}

fn wheel_target(app: &App, wheel_col: u16, wheel_row: u16) -> WheelTarget {
    match app.popup_focus() {
        Some(PopupFocus::Help) => WheelTarget::Help,
        Some(PopupFocus::FileBrowser) => WheelTarget::FileBrowser,
        Some(PopupFocus::ProjectFolder) => WheelTarget::ProjectFolder,
        Some(PopupFocus::Themes) => WheelTarget::Themes,
        Some(PopupFocus::Dictionary) => {
            if app
                .dictionary
                .as_ref()
                .is_some_and(|state| state.editor.is_some())
            {
                WheelTarget::Swallow
            } else {
                WheelTarget::Dictionary
            }
        }
        Some(_) => WheelTarget::Swallow,
        None => {
            if (wheel_row as usize) < crate::ui::layout::HEADER_ROWS as usize
                && (wheel_col as usize) >= crate::ui::header::MENU_BLOCK_COLS
            {
                let names = app.tab_names();
                let width = app.header_width.get().max(1);
                let layout = crate::ui::header::layout_tab_strip(&names, width, app.tab_scroll);
                if layout.overflowing {
                    return WheelTarget::TabStrip;
                }
            }
            if crate::ui::side_panel::point_in(app.left_panel_area.get(), wheel_col, wheel_row) {
                return WheelTarget::SidePanel(crate::ui::side_panel::Side::Left);
            }
            if crate::ui::side_panel::point_in(app.right_panel_area.get(), wheel_col, wheel_row) {
                return WheelTarget::SidePanel(crate::ui::side_panel::Side::Right);
            }
            WheelTarget::Editor
        }
    }
}

fn term_area() -> Rect {
    let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
    Rect::new(0, 0, tw, th)
}

fn apply_help_scroll(app: &mut App, delta: i32) {
    let popup = popups::help::help_rect(term_area(), app.idun);
    let next = (app.help_content_scroll.0 as i32 + delta).max(0) as u16;
    app.help_content_scroll.0 =
        popups::help::clamp_help_scroll(next, app.help_tab, popup, app.idun);
}

fn apply_help_scrollbar_at(app: &mut App, y: u16) {
    let popup = popups::help::help_rect(term_area(), app.idun);
    let sb = popups::help::help_scrollbar_rect(popup, app.idun);
    let bar =
        popups::help::help_overflow_bar(app.help_tab, popup, app.help_content_scroll.0, app.idun);
    if let Some(pos) = bar.target_for_row(y, sb) {
        app.help_content_scroll.0 =
            popups::help::clamp_help_scroll(pos as u16, app.help_tab, popup, app.idun);
    }
}

fn apply_themes_role_scrollbar_at(app: &mut App, y: u16) {
    let popup = popups::themes::edit_rect(term_area());
    let Some(edit) = app.themes_edit.as_mut() else {
        return;
    };
    let bar = popups::themes::roles_overflow_bar(edit.role_scroll);
    if !bar.overflowing() {
        return;
    }
    let sb = popups::themes::roles_scrollbar_rect(popup);
    if let Some(pos) = bar.target_for_row(y, sb) {
        edit.role_scroll = bar.clamp_position(pos) as u16;
    }
}

fn apply_browser_scrollbar_at(app: &mut App, y: u16) {
    let popup = popups::file_browser::file_browser_rect(term_area(), app.idun);
    let reserve = app.browser_origin_is_save;
    let sb = popups::file_browser::list_scrollbar_rect(popup, reserve);
    let bar = popups::file_browser::list_overflow_bar(
        app.browser_entries.len(),
        app.browser_selected,
        popup,
        reserve,
    );
    if !bar.overflowing() {
        return;
    }
    if let Some(pos) = bar.target_for_row(y, sb) {
        // Properly map the scrollbar position to the selection index range
        let max_pos = bar.max_position();
        let total = app.browser_entries.len();
        let sel = if max_pos == 0 || total == 0 {
            0
        } else {
            // Scale from [0, max_pos] to [0, total-1]
            ((pos as f64 / max_pos as f64) * (total - 1) as f64).round() as usize
        };
        app.browser_select_index(sel);
        app.browser_list_hover = None;
        app.browser_button_selected = popups::file_browser::FOCUS_LIST;
    }
}

/// True for pointer motion that should not, by itself, force a redraw.
fn event_is_idle_mouse_move(event: &Event) -> bool {
    matches!(
        event,
        Event::Mouse(m) if matches!(m.kind, MouseEventKind::Moved)
    )
}

/// True when this drained batch must produce a new frame.
/// `wheel_delta` is applied before dispatch and is a visual change even if
/// the wheel events were then dropped from `events`.
fn batch_needs_redraw(
    events: &[Event],
    wheel_delta: isize,
    hover_before: HoverVisual,
    hover_after: HoverVisual,
) -> bool {
    if wheel_delta != 0 {
        return true;
    }
    if hover_before != hover_after {
        return true;
    }
    events.iter().any(|e| !event_is_idle_mouse_move(e))
}

fn app_term_area(app: &App) -> ratatui::layout::Rect {
    let w = app.frame_width.get().max(1);
    let h = app.frame_height.get().max(1);
    ratatui::layout::Rect::new(0, 0, w, h)
}

fn idun_button_mark(popup: Rect, labels: &[&str], selected: usize, row_y: u16) -> (u16, u16) {
    let ranges = crate::ui::button::ButtonRow::button_x_ranges(popup, labels, true);
    let idx = selected.min(ranges.len().saturating_sub(1));
    (ranges[idx].0.saturating_sub(1), row_y)
}

fn idun_corner_cursor(area: ratatui::layout::Rect) -> (u16, u16) {
    (0, area.height.saturating_sub(1))
}

/// Idun: park the hardware cursor on the focused control instead of the editor caret.
fn idun_focus_cursor(app: &App) -> Option<(u16, u16)> {
    if !app.idun {
        return None;
    }
    let area = app_term_area(app);

    if let Some(focus) = app.popup_focus() {
        use crate::app::PopupFocus;
        return Some(match focus {
            PopupFocus::FileDialog => {
                let popup = popups::file_dialog::file_dialog_rect(area, true);
                let labels = popups::file_dialog::button_labels(app.file_dialog_is_save);
                idun_button_mark(
                    popup,
                    &labels,
                    app.file_dialog_selected,
                    popups::file_dialog::file_dialog_button_row(popup),
                )
            }
            PopupFocus::Reload => {
                let popup = popups::reload::reload_rect(area, &app.reload_message, true);
                let labels = popups::reload::button_labels();
                idun_button_mark(
                    popup,
                    &labels,
                    app.reload_selected,
                    popups::reload::button_row_y(popup),
                )
            }
            PopupFocus::ProjectItem => idun_project_item_cursor(app.project_item.as_ref()?, area),
            PopupFocus::Update => {
                let prompt = app.update_prompt.as_ref()?;
                let popup = popups::update::update_rect(area, true);
                idun_button_mark(
                    popup,
                    prompt.button_labels(),
                    prompt.selected,
                    popups::update::button_row_y(popup),
                )
            }
            PopupFocus::Confirm => {
                let msg = app.confirm_message.clone();
                let popup = popups::confirm::confirm_rect(area, &msg, true);
                let labels = popups::confirm::BUTTON_LABELS;
                idun_button_mark(
                    popup,
                    &labels,
                    app.confirm_selected,
                    popups::confirm::confirm_button_row(popup),
                )
            }
            PopupFocus::FileBrowser => {
                let popup = popups::file_browser::file_browser_rect(area, true);
                if app.browser_button_selected < popups::file_browser::FOCUS_LIST {
                    let labels = app.browser_footer_labels();
                    idun_button_mark(
                        popup,
                        &labels,
                        app.browser_button_selected,
                        popups::file_browser::footer_button_row(popup),
                    )
                } else {
                    let reserve = app.browser_origin_is_save;
                    let (list_start, list_end) = popups::file_browser::list_area(popup, reserve);
                    let body_h = list_end.saturating_sub(list_start).max(1);
                    let scroll = popups::file_browser::compute_scroll(app.browser_selected, body_h)
                        .min(app.browser_entries.len().saturating_sub(1));
                    let rel = app.browser_selected.saturating_sub(scroll);
                    (popup.x + 1, list_start as u16 + rel as u16)
                }
            }
            PopupFocus::ProjectFolder => {
                let popup = popups::file_browser::file_browser_rect(area, true);
                let state = app.project_picker.as_ref().expect("project picker open");
                if state.button < popups::project_folder::footer_labels(state.mode).len() {
                    let labels = popups::project_folder::footer_labels(state.mode);
                    idun_button_mark(
                        popup,
                        labels,
                        state.button,
                        popups::file_browser::footer_button_row(popup),
                    )
                } else {
                    let (list_start, list_end) = popups::file_browser::list_area(popup, false);
                    let body_h = list_end.saturating_sub(list_start).max(1);
                    let scroll = popups::file_browser::compute_scroll(state.selected, body_h)
                        .min(state.entries.len().saturating_sub(1));
                    let rel = state.selected.saturating_sub(scroll);
                    (popup.x + 1, list_start as u16 + rel as u16)
                }
            }
            PopupFocus::Configure => {
                let popup = popups::configure::configure_rect(area, true);
                let rows = popups::configure::row_ys(popup);
                let idx = app.configure_selected.min(popups::configure::ROW_COUNT - 1);
                (popup.x + 1, rows[idx])
            }
            PopupFocus::IdunColors => {
                let popup = popups::idun_colors::colors_rect(area);
                if let Some(i) = app.idun_color_footer {
                    idun_button_mark(
                        popup,
                        &popups::idun_colors::footer_labels(),
                        i,
                        popups::idun_colors::footer_y(popup),
                    )
                } else {
                    let visible = popups::idun_colors::visible_roles(popup);
                    let scroll = popups::idun_colors::role_scroll(app.idun_color_row, visible);
                    (
                        popup.x + 1,
                        popups::idun_colors::role_y(popup, app.idun_color_row, scroll),
                    )
                }
            }
            PopupFocus::Spelling => {
                let state = app.spelling.as_ref().expect("spelling open");
                let popup = popups::spelling::spelling_rect(area, &state.suggestions, true);
                if state.focus == popups::spelling::SpellingFocus::Buttons {
                    let labels = popups::spelling::footer_labels();
                    idun_button_mark(
                        popup,
                        &labels,
                        state.button,
                        popups::spelling::footer_y(popup, state.suggestions.len()),
                    )
                } else {
                    let rows = popups::spelling::suggestion_ys(popup, state.suggestions.len());
                    let idx = state.selected.min(rows.len().saturating_sub(1));
                    (popup.x + 1, rows[idx])
                }
            }
            PopupFocus::Dictionary => {
                let state = app.dictionary.as_ref().expect("dictionary open");
                let popup = popups::dictionary::dictionary_rect(area, true);
                if let Some(editor) = &state.editor {
                    let editor_popup = popups::dictionary::editor_rect(area, true);
                    if editor.focus == popups::dictionary::EditorFocus::Buttons {
                        let labels = popups::dictionary::editor_labels();
                        idun_button_mark(
                            editor_popup,
                            &labels,
                            editor.button,
                            popups::dictionary::editor_button_y(editor_popup),
                        )
                    } else {
                        let field = popups::dictionary::editor_field_rect(editor_popup);
                        let width = field.width as usize;
                        let scroll =
                            crate::ui::text_field::field_scroll(editor.caret, width.max(1));
                        let col = editor.caret.saturating_sub(scroll);
                        (field.x + col as u16, field.y)
                    }
                } else if state.focus == popups::dictionary::DictionaryFocus::Buttons {
                    let labels = popups::dictionary::footer_labels();
                    idun_button_mark(
                        popup,
                        &labels,
                        state.button,
                        popups::dictionary::footer_y(popup),
                    )
                } else {
                    let viewport = popups::dictionary::list_viewport(popup);
                    let scroll = state.scroll.min(state.words.len().saturating_sub(viewport));
                    let rel = state.selected.saturating_sub(scroll);
                    (popup.x + 1, popup.y + 1 + rel as u16)
                }
            }
            PopupFocus::Help | PopupFocus::WordCount | PopupFocus::Themes => {
                idun_corner_cursor(area)
            }
            PopupFocus::BasicTool => idun_basic_tool_cursor(app, area),
        });
    }

    if app.active_menu.is_some() {
        let menu = app.active_menu.as_deref().unwrap();
        let dropdown = crate::ui::header::dropdown_rect(area, menu, true, active_is_basic(app));
        let x = dropdown.x + 1;
        let y = dropdown.y + 1 + app.menu_selected as u16;
        let x = x.min(dropdown.x.saturating_add(dropdown.width.saturating_sub(1)));
        let y = y.min(dropdown.y.saturating_add(dropdown.height.saturating_sub(1)));
        return Some((x, y));
    }

    if let Some((side, kind)) = idun_open_panel(app) {
        let geom = crate::ui::side_panel::panel_geom(area, side, app.idun);
        let nav = match kind {
            crate::ui::side_panel::PanelKind::Functions => app.function_nav,
            crate::ui::side_panel::PanelKind::Variables => app.variable_nav,
            crate::ui::side_panel::PanelKind::Project => app.project_nav,
        };
        let rel = nav.selected.saturating_sub(nav.scroll);
        let y = geom.list.y.saturating_add(rel as u16);
        let x = geom.list.x.saturating_add(1);
        return Some((x, y));
    }

    None
}

/// Compute the screen position of the cursor, or None if it's not in view.
/// Returns (x, y) in terminal coordinates.
fn compute_cursor_position(app: &App) -> Option<(u16, u16)> {
    // Hide cursor when any modal/popup is open
    if app.show_help
        || app.show_word_count
        || app.show_configure
        || app.show_idun_colors
        || app.show_themes
        || app.show_file_dialog
        || app.show_file_browser
        || app.show_confirm
        || app.show_reload
        || app.spelling.is_some()
        || app.dictionary.is_some()
        || app.basic_tool.is_some()
        || app.update_prompt.is_some()
        || app.project_item.is_some()
        || app.active_menu.is_some()
    {
        return None;
    }
    if app.idun
        && (app.left_panel.is_some() || app.right_panel.is_some() || app.project_picker.is_some())
    {
        return None;
    }

    let vis = app.editor_visible_lines.get().max(1);

    if app.config.word_wrap {
        let buf = app.active_buffer();
        let computed;
        let layout = match buf.cached_wrap() {
            Some(cached) => cached,
            None => {
                computed = crate::wrap::compute_layout(
                    &buf.rope,
                    0,
                    buf.line_count(),
                    buf.visible_width.max(1),
                    app.config.tab_size,
                );
                &computed
            }
        };
        let cursor_screen_row = crate::wrap::screen_row_of_byte(layout, &buf.rope, 0, buf.cursor);
        let scroll_row = buf.scroll_offset.0;
        if cursor_screen_row >= scroll_row {
            let view_row = cursor_screen_row - scroll_row;
            if view_row >= vis {
                return None;
            }
            let screen_y = crate::ui::layout::HEADER_ROWS + view_row as u16;
            let col_offset = crate::wrap::screen_col_of_byte(layout, &buf.rope, 0, buf.cursor);
            let screen_x =
                app.editor_origin_x.get() + app.gutter_width() as u16 + col_offset as u16;
            Some((screen_x, screen_y))
        } else {
            None
        }
    } else {
        let buf = app.active_buffer();
        let (cur_row, cur_col) = buf.cursor_position();
        let scroll_row = buf.scroll_offset.0;
        let hscroll = buf.scroll_offset.1;
        if cur_row >= scroll_row {
            let view_row = cur_row - scroll_row;
            if view_row >= vis {
                return None;
            }
            // Header now occupies HEADER_ROWS (menu + separator rule).
            let screen_y = crate::ui::layout::HEADER_ROWS + view_row as u16;
            // Hardware cursor must compensate hscroll: the drawn content starts at logical hscroll.
            let vis_width = buf.visible_width.max(1);
            let content_col = cur_col.saturating_sub(hscroll);
            // Hide rather than paint on the vertical scrollbar column.
            if content_col >= vis_width {
                return None;
            }
            let screen_x =
                app.editor_origin_x.get() + app.gutter_width() as u16 + content_col as u16;
            Some((screen_x, screen_y))
        } else {
            None
        }
    }
}

fn apply_hardware_cursor<B: Backend>(terminal: &mut Terminal<B>, app: &App, blink_on: bool) {
    if let Some((x, y)) = idun_focus_cursor(app) {
        terminal.set_cursor_position((x, y)).ok();
        terminal.show_cursor().ok();
    } else if let Some((x, y)) = compute_cursor_position(app) {
        if blink_on {
            terminal.set_cursor_position((x, y)).ok();
            terminal.show_cursor().ok();
        } else {
            terminal.hide_cursor().ok();
        }
    } else {
        terminal.hide_cursor().ok();
    }
    terminal.backend_mut().flush().ok();
}

/// One byte from stdin, with no userspace buffer.
///
/// `std::io::stdin()` is a `BufReader`. Filling that buffer would hide the
/// rest of an escape sequence from the next readiness check. `event::read`
/// is not used here: crossterm drops the lowercase arrow bytes this terminal
/// sends.
fn read_stdin_byte() -> std::io::Result<u8> {
    use std::os::fd::AsRawFd;
    let fd = std::io::stdin().as_raw_fd();
    let mut buf = [0u8; 1];
    loop {
        // SAFETY: `fd` is this process's stdin, and `buf` is a one-byte stack slot
        // that outlives the call.
        let n = unsafe { raw_stdio::read(fd, buf.as_mut_ptr().cast(), 1) };
        if n == 1 {
            return Ok(buf[0]);
        }
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "stdin closed",
            ));
        }
        let err = std::io::Error::last_os_error();
        if err.kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        return Err(err);
    }
}

/// Wait until stdin is readable. This is `poll(2)` on fd 0, not
/// `crossterm::event::poll`: that call reads the tty and throws away bytes
/// its parser does not know, including `ESC [ a`.
fn stdin_is_ready(timeout: Duration) -> std::io::Result<bool> {
    use std::os::fd::AsRawFd;
    let fd = std::io::stdin().as_raw_fd();
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let millis = i32::try_from(left.as_millis()).unwrap_or(i32::MAX);
        let mut fds = [raw_stdio::PollFd {
            fd,
            events: raw_stdio::POLLIN,
            revents: 0,
        }];
        // SAFETY: `fds` is one stack `pollfd` and the count is 1.
        let rc = unsafe { raw_stdio::poll(fds.as_mut_ptr(), 1, millis) };
        if rc > 0 {
            // Readable, or hung up. A later `read_stdin_byte` returns the byte or EOF.
            return Ok(fds[0].revents != 0);
        }
        if rc == 0 {
            return Ok(false);
        }
        let err = std::io::Error::last_os_error();
        if err.kind() == std::io::ErrorKind::Interrupted && !left.is_zero() {
            continue;
        }
        if err.kind() == std::io::ErrorKind::Interrupted {
            return Ok(false);
        }
        return Err(err);
    }
}

mod raw_stdio {
    #[repr(C)]
    pub struct PollFd {
        pub fd: i32,
        pub events: i16,
        pub revents: i16,
    }

    /// Linux `POLLIN`.
    pub const POLLIN: i16 = 0x001;

    unsafe extern "C" {
        pub fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
        pub fn read(fd: i32, buf: *mut std::ffi::c_void, count: usize) -> isize;
    }
}

fn run_app<B: Backend>(terminal: &mut Terminal<B>, app: &mut App) -> Result<()> {
    // Software cursor blink state
    let mut cursor_blink_on = true;
    let mut last_blink = Instant::now();
    let mut last_disk_check = Instant::now();
    let mut input = idun::Input::new();
    let mut last_key: Option<Instant> = None;
    let mut last_term_size = crossterm::terminal::size().ok();

    'outer: loop {
        if app.idun {
            if let Ok(size) = crossterm::terminal::size() {
                if last_term_size != Some(size) {
                    // `Event::Resize` is a no-op. Ratatui reads the new size on draw.
                    last_term_size = Some(size);
                }
            }
        }
        // Keep each buffer's notion of the viewport fresh so that the internal
        // adjust_scroll (run on edits/moves) clamps against the *real* height and
        // width instead of stale defaults. Fixes half-screen scroll jumping and
        // adds horizontal auto-scroll that follows the cursor on long lines.
        let vis = app.editor_visible_lines.get().max(1);
        let hwidth = app.editor_visible_width.get().max(1);
        let wrap = app.config.word_wrap;
        let tab = app.config.tab_size;
        for b in app.buffers.iter_mut() {
            b.visible_lines = vis;
            b.visible_width = hwidth;
            b.word_wrap = wrap;
            b.tab_size = tab;
        }

        if app.redraw_all {
            terminal
                .clear()
                .map_err(|e| anyhow::anyhow!("clear error: {}", e))?;
            app.redraw_all = false;
        }
        terminal.hide_cursor().ok();
        terminal
            .draw(|f| ui(f, app))
            .map_err(|e| anyhow::anyhow!("draw error: {}", e))?;

        // Position the real terminal cursor (after draw) so it's always visible at the exact
        // position, including on whitespace, spaces, and end-of-line. Hide it for popups/modals.
        // The cursor blinks in software: only show it when the blink phase is "on".
        let cursor_pos = compute_cursor_position(app);
        if let Some((x, y)) = idun_focus_cursor(app) {
            terminal.set_cursor_position((x, y)).ok();
            terminal.show_cursor().ok();
        } else if let Some((x, y)) = cursor_pos {
            if cursor_blink_on {
                terminal.set_cursor_position((x, y)).ok();
                terminal.show_cursor().ok();
            } else {
                terminal.hide_cursor().ok();
            }
        } else {
            terminal.hide_cursor().ok();
        }

        // Draw, then wait for a batch that actually changes the frame.
        // Idle mouse-moves stay in this wait loop so we never hide/draw/show
        // (which flashes the hardware caret). Blink due is checked first so
        // queued motion cannot starve the 533ms phase toggle. Only a cursor
        // byte change resets the blink timer; mouse-move does not.
        'wait: loop {
            if app.poll_update(last_key.is_none_or(|at| at.elapsed() >= UPDATE_IDLE)) {
                break 'wait;
            }
            if any_modal_open(app) {
                app.mouse_drag_active = false;
                app.scrollbar_drag_active = false;
                app.hscrollbar_drag_active = false;
            }
            let cursor_should_blink = !app.idun
                && idun_focus_cursor(app).is_none()
                && compute_cursor_position(app).is_some();
            if blink_is_due(last_blink, BLINK_INTERVAL, cursor_should_blink) {
                cursor_blink_on = !cursor_blink_on;
                last_blink = Instant::now();
                apply_hardware_cursor(terminal, app, cursor_blink_on);
            }
            let edge = if app.mouse_drag_active {
                drag_edge_delta(app)
            } else {
                None
            };
            let mut poll_timeout = if edge.is_some() {
                Duration::from_millis(30)
            } else {
                next_blink_timeout(last_blink, BLINK_INTERVAL, cursor_should_blink)
            };
            if app.buffers.iter().any(|b| b.path.is_some()) {
                poll_timeout = poll_timeout.min(DISK_POLL);
            }
            if app.update_job.is_some() || app.update_result.is_some() {
                poll_timeout = poll_timeout.min(UPDATE_POLL);
            }
            let spell_remain = app.spell_settle_timeout(Instant::now());
            let spell_armed = spell_remain.is_some();
            if let Some(remain) = spell_remain {
                poll_timeout = poll_timeout.min(remain);
            }

            let mut events = Vec::new();
            let timed_out = if app.idun {
                // Bytes only. `event::poll` / `event::read` would take the same
                // stdin and drop a lowercase arrow before `read_stdin_byte`.
                // A two-byte arrow prefix keeps `poll_timeout`. Only a lone Esc
                // is capped, so ← can close a dialog before the idle poll.
                let idun_timeout = if input.held == [0x1b] {
                    poll_timeout.min(ESC_HOLD)
                } else {
                    poll_timeout
                };
                if stdin_is_ready(idun_timeout)? {
                    let byte = read_stdin_byte()?;
                    events.extend(input.push(byte).into_iter().map(Event::Key));
                    while stdin_is_ready(Duration::ZERO)? {
                        let byte = read_stdin_byte()?;
                        events.extend(input.push(byte).into_iter().map(Event::Key));
                    }
                    false
                } else if let Some(key) = input.flush() {
                    events.push(Event::Key(key));
                    false
                } else {
                    true
                }
            } else if event::poll(poll_timeout)? {
                events.push(event::read()?);
                while event::poll(Duration::ZERO)? {
                    events.push(event::read()?);
                }
                false
            } else {
                true
            };
            if timed_out {
                if let Some((drow, dcol)) = edge {
                    // Timed out: no input arrived, but we're dragging at an edge.
                    // Advance the viewport one step and re-extend the selection.
                    let vis = app.editor_visible_lines.get().max(1);
                    if drow != 0 {
                        if app.config.word_wrap {
                            let buf = app.active_buffer_mut();
                            buf.ensure_wrap_layout();
                            let total = buf
                                .cached_wrap()
                                .map(|layout| layout.total_screen_rows)
                                .unwrap_or(0);
                            buf.scroll_wrapped(drow, total);
                        } else {
                            app.active_buffer_mut().scroll(drow);
                            app.active_buffer_mut().clamp_scroll(vis);
                        }
                    }
                    if dcol != 0 && !app.config.word_wrap {
                        app.active_buffer_mut().scroll_horizontal(dcol);
                    }
                    extend_drag_to_mouse(app);
                }
                let disk_due = app.buffers.iter().any(|b| b.path.is_some())
                    && last_disk_check.elapsed() >= DISK_POLL;
                let spell_due = spell_armed && app.spell_settle_timeout(Instant::now()).is_none();
                let plan = plan_timeout(TimeoutWake {
                    blink_due: blink_is_due(last_blink, BLINK_INTERVAL, cursor_should_blink),
                    dragging_edge: edge.is_some(),
                    spell_due,
                    disk_due,
                });
                let mut redraw = plan.redraw;
                if plan.check_disk {
                    if app.check_external_changes() {
                        redraw = true;
                    }
                    last_disk_check = Instant::now();
                }
                if plan.toggle_cursor {
                    cursor_blink_on = !cursor_blink_on;
                    last_blink = Instant::now();
                    if !redraw {
                        apply_hardware_cursor(terminal, app, cursor_blink_on);
                    }
                }
                if redraw {
                    break 'wait;
                }
                continue 'wait;
            }
            if events.is_empty() {
                // A partial escape is held in `input` until the next byte or flush.
                continue 'wait;
            }

            let hover_before = hover_visual(app);
            let cursor_pos_before = app.active_buffer().cursor;
            // Apply the accumulated wheel delta directly (one scroll op), then drop
            // all wheel events so only key/click/other events remain for the dispatch.
            let wheel_delta = events.iter().filter_map(wheel_lines).sum::<isize>();
            if wheel_delta != 0 {
                let (wheel_col, wheel_row) =
                    events.iter().rev().find_map(wheel_pos).unwrap_or((0, 0));
                match wheel_target(app, wheel_col, wheel_row) {
                    WheelTarget::FileBrowser => {
                        app.browser_move_cursor(wheel_delta as i32);
                    }
                    WheelTarget::ProjectFolder => {
                        app.project_picker_move_public(wheel_delta);
                    }
                    WheelTarget::Help => {
                        apply_help_scroll(app, wheel_delta as i32);
                    }
                    WheelTarget::Themes => {
                        if app.themes_mode == popups::themes::ThemesMode::Edit {
                            if let Some(edit) = app.themes_edit.as_mut() {
                                edit.scroll_roles(wheel_delta.signum() as i32);
                            }
                        } else {
                            themes_popup_handle_vert(app, wheel_delta.signum() as i32);
                        }
                    }
                    WheelTarget::Dictionary => {
                        let viewport = dictionary_viewport(app);
                        app.dictionary_wheel(wheel_delta as i32, viewport);
                    }
                    WheelTarget::Swallow => {}
                    WheelTarget::TabStrip => {
                        app.scroll_tab_strip(wheel_delta.signum() * (wheel_delta.abs() / 3).max(1));
                    }
                    WheelTarget::SidePanel(side) => app.scroll_panel(side, wheel_delta),
                    WheelTarget::Editor => {
                        if app.config.word_wrap {
                            let buf = app.active_buffer_mut();
                            buf.ensure_wrap_layout();
                            let total = buf
                                .cached_wrap()
                                .map(|layout| layout.total_screen_rows)
                                .unwrap_or(0);
                            buf.scroll_wrapped(wheel_delta, total);
                        } else {
                            let visible = app.editor_visible_lines.get().max(5);
                            app.active_buffer_mut().scroll(wheel_delta);
                            app.active_buffer_mut().clamp_scroll(visible);
                        }
                    }
                }
            }
            events.retain(|e| wheel_lines(e).is_none());

            for event in events.clone() {
                match event {
                    Event::Paste(text) => apply_bracketed_paste(app, &text),
                    Event::Key(key) if key.kind == KeyEventKind::Press => {
                        app.format_status = None;
                        last_key = Some(Instant::now());
                        if key.modifiers.contains(KeyModifiers::CONTROL) {
                            if app.popup_is_open() {
                                match popup_ctrl_action(key.code, app) {
                                    Some(PopupCtrl::Quit) => app.request_quit(),
                                    Some(PopupCtrl::BrowserToggleHidden) => {
                                        app.browser_toggle_hidden()
                                    }
                                    Some(PopupCtrl::ProjectToggleHidden) => {
                                        app.project_picker_toggle_hidden();
                                    }
                                    None => {}
                                }
                                continue;
                            }
                            match key.code {
                                // Browser Ctrl+H is handled in popup_ctrl_action.
                                KeyCode::Char('q') => {
                                    app.request_quit();
                                }
                                KeyCode::Char('s') if key.modifiers.contains(KeyModifiers::ALT) => {
                                    // Ctrl+Alt+S: Save As. Placed before plain Ctrl+S so the
                                    // ALT variant doesn't fall through to save_current().
                                    app.show_file_dialog(true);
                                }
                                KeyCode::Char('s') => {
                                    let _ = app.save_current();
                                }
                                KeyCode::Char('o') => {
                                    app.show_file_dialog(false);
                                }
                                KeyCode::Char('n') => app.new_tab(),
                                KeyCode::Char('w') => app.close_current_tab(),
                                KeyCode::Char('c') => {
                                    app.copy_selection_or_line();
                                }
                                KeyCode::Char('v') => {
                                    app.paste();
                                }
                                KeyCode::Char('x') => {
                                    app.cut();
                                }
                                KeyCode::Char('f')
                                    if !key.modifiers.contains(KeyModifiers::SHIFT) =>
                                {
                                    // Single Find/Replace shortcut (Ctrl+F). The bar has
                                    // separate Query/Replace fields reachable via Tab, so a
                                    // second Ctrl+H shortcut is no longer needed.
                                    if app.idun
                                        && (app.left_panel.is_some() || app.right_panel.is_some())
                                    {
                                        close_open_list(app);
                                    }
                                    let was_open = app.is_find_active();
                                    app.toggle_find();
                                    if !was_open {
                                        if let Some(fs) = &mut app.find_state {
                                            fs.focus = FindFocus::Query;
                                        }
                                    }
                                }
                                KeyCode::Char('a') => {
                                    editor_ctrl_a(app);
                                }
                                KeyCode::Char('f')
                                    if key.modifiers.contains(KeyModifiers::SHIFT) =>
                                {
                                    // Most terminals send Ctrl+Shift+F as plain Ctrl+F
                                    // (no Shift bit). Help points at the Tools menu.
                                    // This arm runs only when Shift is actually reported.
                                    app.format_current_document();
                                }
                                KeyCode::Char('z') => {
                                    // Ctrl+Y is the documented redo chord. Shift is set
                                    // only when the terminal reports it; a Ctrl+Z byte
                                    // arrives with Control alone.
                                    if key.modifiers.contains(KeyModifiers::SHIFT) {
                                        app.redo();
                                    } else {
                                        app.undo();
                                    }
                                }
                                KeyCode::Char('y') => {
                                    app.redo();
                                }
                                // 0x1F. Crossterm reports it as Ctrl+7. That is the
                                // unshifted Ctrl+/ press (also Ctrl+_). Ctrl+? is
                                // 0x7F and stays Backspace.
                                KeyCode::Char('7') | KeyCode::Char('/') => {
                                    app.toggle_line_comment();
                                }
                                KeyCode::Char('h') if app.project_panel_focused() => {
                                    app.toggle_project_hidden();
                                }
                                KeyCode::Char('g') if !app.idun => {
                                    desktop_ctrl_g(app);
                                }
                                _ if app.idun && idun_ctrl(app, key.code) => {}
                                _ => {}
                            }
                            continue;
                        }

                        if let Some(focus) = app.popup_focus() {
                            let handled = match focus {
                                PopupFocus::BasicTool => handle_basic_tool_key(key.code, app),
                                PopupFocus::Confirm => {
                                    if handle_confirm_key(key.code, app) {
                                        return Ok(());
                                    }
                                    true
                                }
                                PopupFocus::Reload => {
                                    handle_reload_key(key.code, app);
                                    true
                                }
                                PopupFocus::ProjectItem => {
                                    handle_project_item_key(key.code, app);
                                    true
                                }
                                PopupFocus::Update => {
                                    handle_update_key(key.code, app);
                                    true
                                }
                                PopupFocus::ProjectFolder => {
                                    app.project_picker_key(key.code);
                                    true
                                }
                                PopupFocus::FileBrowser => {
                                    handle_file_browser_key(key.code, app);
                                    true
                                }
                                PopupFocus::FileDialog => {
                                    handle_file_dialog_key(key.code, app);
                                    true
                                }
                                PopupFocus::Help => {
                                    handle_help_key(key.code, app);
                                    true
                                }
                                PopupFocus::Configure => {
                                    handle_configure_key(key.code, app);
                                    true
                                }
                                PopupFocus::IdunColors => {
                                    app.idun_colors_key(key.code);
                                    true
                                }
                                PopupFocus::Themes => {
                                    handle_themes_key(key.code, app);
                                    true
                                }
                                PopupFocus::WordCount => {
                                    handle_word_count_key(key.code, app);
                                    true
                                }
                                PopupFocus::Spelling => {
                                    handle_spelling_key(key.code, app);
                                    true
                                }
                                PopupFocus::Dictionary => {
                                    handle_dictionary_key(key.code, app);
                                    true
                                }
                            };
                            if handled {
                                continue;
                            }
                        }

                        // Popups already returned. Alt+Left / Alt+Right focus an open
                        // list from the editor, the other list, Find, or a menu.
                        if handle_panel_focus_chord(&key, app) {
                            continue;
                        }

                        if app.panel_focus.is_some()
                            && app.active_menu.is_none()
                            && !panel_key_reaches_global(&key, app)
                            && handle_panel_key(&key, app)
                        {
                            continue;
                        }

                        match key.code {
                            KeyCode::F(1) => {
                                app.open_help();
                            }
                            KeyCode::F(7) => {
                                app.open_spelling();
                            }
                            KeyCode::Char('z') if key.modifiers.contains(KeyModifiers::ALT) => {
                                app.toggle_word_wrap();
                            }
                            KeyCode::Char('w') if key.modifiers.contains(KeyModifiers::ALT) => {
                                app.compute_and_show_word_count();
                            }
                            // Alt+letter for menus (opens dropdown)
                            KeyCode::Char('f') if key.modifiers.contains(KeyModifiers::ALT) => {
                                app.open_menu("File");
                            }
                            KeyCode::Char('e') if key.modifiers.contains(KeyModifiers::ALT) => {
                                app.open_menu("Edit");
                            }
                            KeyCode::Char('t') if key.modifiers.contains(KeyModifiers::ALT) => {
                                app.open_menu("Tools");
                            }
                            KeyCode::Char('s') if key.modifiers.contains(KeyModifiers::ALT) => {
                                app.open_menu("Settings");
                            }
                            // Horizontal scroll: Alt+H left, Alt+L right (mnemonic; Ctrl+H
                            // and Ctrl+L were taken/conflicting). Auto-hscroll also follows
                            // the cursor, but these give manual control over long lines.
                            KeyCode::Char('h') if key.modifiers.contains(KeyModifiers::ALT) => {
                                app.active_buffer_mut().scroll_horizontal(-4);
                            }
                            KeyCode::Char('l') if key.modifiers.contains(KeyModifiers::ALT) => {
                                app.active_buffer_mut().scroll_horizontal(4);
                            }
                            KeyCode::Char(d)
                                if ('1'..='9').contains(&d)
                                    && key.modifiers.contains(KeyModifiers::ALT) =>
                            {
                                let idx = (d as u8 - b'1') as usize;
                                if idx < app.buffers.len() {
                                    app.active = idx;
                                    app.ensure_active_tab_visible();
                                }
                            }
                            KeyCode::Tab if app.is_find_active() && app.active_menu.is_none() => {
                                // Tab cycles focus: Query → Replace → Command → Query.
                                // This is how the user leaves the text boxes so the
                                // navigation/replace keys (n/N/r/Enter/c/x/w) become live
                                // and n/N can be typed into the boxes again. An open
                                // menu owns Tab instead, so Left/Right/Tab still cycle
                                // File, Edit, Tools, and Settings.
                                if let Some(fs) = &mut app.find_state {
                                    fs.focus = fs.focus.next();
                                }
                            }
                            // While a text box has focus, every printable char (including
                            // n/N/r/c/x/w) edits that field; Backspace deletes from it.
                            KeyCode::Char(ch)
                                if app.is_find_active()
                                    && app
                                        .find_state
                                        .as_ref()
                                        .is_some_and(|fs| fs.editing_text()) =>
                            {
                                app.update_find_input(Some(ch), false);
                            }
                            KeyCode::Backspace
                                if app.is_find_active()
                                    && app
                                        .find_state
                                        .as_ref()
                                        .is_some_and(|fs| fs.editing_text()) =>
                            {
                                app.update_find_input(None, true);
                            }
                            // Command mode: navigation, replace, and option toggles.
                            // Other keys are ignored (editor stays blocked while bar open).
                            KeyCode::Char('n')
                                if app
                                    .find_state
                                    .as_ref()
                                    .is_some_and(|fs| fs.focus == FindFocus::Command) =>
                            {
                                app.find_next();
                            }
                            KeyCode::Char('N')
                                if app
                                    .find_state
                                    .as_ref()
                                    .is_some_and(|fs| fs.focus == FindFocus::Command) =>
                            {
                                app.find_prev();
                            }
                            KeyCode::Char('r')
                                if app
                                    .find_state
                                    .as_ref()
                                    .is_some_and(|fs| fs.focus == FindFocus::Command) =>
                            {
                                app.replace_current();
                            }
                            KeyCode::Enter if app.is_find_active() && app.active_menu.is_none() => {
                                app.replace_current();
                            }
                            KeyCode::Char('c')
                                if app
                                    .find_state
                                    .as_ref()
                                    .is_some_and(|fs| fs.focus == FindFocus::Command) =>
                            {
                                if let Some(fs) = &mut app.find_state {
                                    fs.case_sensitive = !fs.case_sensitive;
                                    app.update_find_matches();
                                }
                            }
                            KeyCode::Char('x')
                                if app
                                    .find_state
                                    .as_ref()
                                    .is_some_and(|fs| fs.focus == FindFocus::Command) =>
                            {
                                if let Some(fs) = &mut app.find_state {
                                    fs.use_regex = !fs.use_regex;
                                    app.update_find_matches();
                                }
                            }
                            KeyCode::Char('w')
                                if app
                                    .find_state
                                    .as_ref()
                                    .is_some_and(|fs| fs.focus == FindFocus::Command) =>
                            {
                                if let Some(fs) = &mut app.find_state {
                                    fs.whole_word = !fs.whole_word;
                                    app.update_find_matches();
                                }
                            }
                            KeyCode::Esc if app.is_find_active() => {
                                app.clear_find();
                            }
                            code if handle_goto_key(app, code) => {}
                            // Dropdown menu keyboard navigation
                            KeyCode::Esc if app.active_menu.is_some() => {
                                app.close_menu();
                            }
                            KeyCode::Char('j') | KeyCode::Down if app.active_menu.is_some() => {
                                let len = crate::ui::header::menu_len(
                                    app.active_menu.as_deref().unwrap_or(""),
                                    app.idun,
                                    active_is_basic(app),
                                );
                                app.menu_selected = (app.menu_selected + 1) % len;
                            }
                            KeyCode::Char('k') | KeyCode::Up if app.active_menu.is_some() => {
                                let len = crate::ui::header::menu_len(
                                    app.active_menu.as_deref().unwrap_or(""),
                                    app.idun,
                                    active_is_basic(app),
                                );
                                app.menu_selected = if app.menu_selected == 0 {
                                    len - 1
                                } else {
                                    app.menu_selected - 1
                                };
                            }
                            KeyCode::Left | KeyCode::BackTab if app.active_menu.is_some() => {
                                app.cycle_open_menu(false);
                            }
                            KeyCode::Right | KeyCode::Tab if app.active_menu.is_some() => {
                                app.cycle_open_menu(true);
                            }
                            KeyCode::Enter if app.active_menu.is_some() => {
                                handle_menu_action(app);
                                app.close_menu();
                            }
                            // Find bar and dropdown menus are not centered popups
                            // (popup_focus is None). Swallow leftover keys so Space
                            // cannot type into the buffer behind them.
                            _ if any_modal_open(app) => {}
                            KeyCode::Char(ch) => {
                                if app.idun {
                                    app.select_latched = false;
                                }
                                app.active_buffer_mut().insert_char(ch);
                            }
                            KeyCode::Enter => {
                                let tab = app.config.tab_size;
                                app.active_buffer_mut().newline_with_indent(tab);
                            }
                            KeyCode::Backspace => {
                                app.active_buffer_mut().backspace();
                            }
                            KeyCode::Delete => {
                                app.active_buffer_mut().delete();
                            }
                            KeyCode::Left => {
                                let extend = key.modifiers.contains(KeyModifiers::SHIFT)
                                    || (app.idun && app.select_latched);
                                app.active_buffer_mut().move_cursor(-1, extend);
                            }
                            KeyCode::Right => {
                                let extend = key.modifiers.contains(KeyModifiers::SHIFT)
                                    || (app.idun && app.select_latched);
                                app.active_buffer_mut().move_cursor(1, extend);
                            }
                            KeyCode::Up => {
                                let extend = key.modifiers.contains(KeyModifiers::SHIFT)
                                    || (app.idun && app.select_latched);
                                if app.config.word_wrap {
                                    with_active_wrap_layout(app, |buf, layout| {
                                        buf.move_screen_rows(layout, -1, extend)
                                    });
                                } else {
                                    let vis = app.editor_visible_lines.get().max(1);
                                    app.active_buffer_mut().move_lines_up(1, extend);
                                    app.active_buffer_mut().ensure_cursor_visible(vis);
                                }
                            }
                            KeyCode::Down => {
                                let extend = key.modifiers.contains(KeyModifiers::SHIFT)
                                    || (app.idun && app.select_latched);
                                if app.config.word_wrap {
                                    with_active_wrap_layout(app, |buf, layout| {
                                        buf.move_screen_rows(layout, 1, extend)
                                    });
                                } else {
                                    let vis = app.editor_visible_lines.get().max(1);
                                    app.active_buffer_mut().move_lines_down(1, extend);
                                    app.active_buffer_mut().ensure_cursor_visible(vis);
                                }
                            }
                            KeyCode::Home => {
                                let extend = key.modifiers.contains(KeyModifiers::SHIFT)
                                    || (app.idun && app.select_latched);
                                app.active_buffer_mut().move_home(extend);
                            }
                            KeyCode::End => {
                                let extend = key.modifiers.contains(KeyModifiers::SHIFT)
                                    || (app.idun && app.select_latched);
                                app.active_buffer_mut().move_end(extend);
                            }
                            KeyCode::PageUp => {
                                let extend = key.modifiers.contains(KeyModifiers::SHIFT)
                                    || (app.idun && app.select_latched);
                                editor_page(app, false, extend);
                            }
                            KeyCode::PageDown => {
                                let extend = key.modifiers.contains(KeyModifiers::SHIFT)
                                    || (app.idun && app.select_latched);
                                editor_page(app, true, extend);
                            }
                            KeyCode::Tab => {
                                let tab = app.config.tab_size;
                                app.active_buffer_mut().insert_tab(tab);
                            }
                            KeyCode::BackTab => {
                                let tab = app.config.tab_size;
                                app.active_buffer_mut().dedent(tab);
                            }
                            KeyCode::Esc => {
                                // Drop the range and the anchor. Clearing only the
                                // range lets the next Shift-move revive the old span.
                                app.select_latched = false;
                                app.active_buffer_mut().clear_selection();
                            }
                            _ => {}
                        }
                    }
                    Event::Mouse(mouse) => handle_mouse(mouse, app),
                    Event::Resize(_, _) => {}
                    Event::FocusGained => {
                        let _ = app.check_external_changes();
                    }
                    _ => {}
                }
            }

            let cursor_pos_after = app.active_buffer().cursor;
            if cursor_pos_before != cursor_pos_after {
                cursor_blink_on = true;
                last_blink = Instant::now();
            }
            if app.should_quit {
                return Ok(());
            }
            let disk_changed = app.check_external_changes();
            if batch_needs_redraw(&events, wheel_delta, hover_before, hover_visual(app))
                || cursor_pos_before != cursor_pos_after
                || disk_changed
            {
                break 'wait; // real change → redraw
            }
            // else idle mouse-move: stay in 'wait. Do NOT hide/draw/show. Do NOT reset last_blink.
        }

        if app.should_quit {
            break 'outer;
        }
    }
    Ok(())
}

/// Signed scroll contribution of an event in lines (down positive), or None if
/// it isn't a wheel event. Used to coalesce a burst of wheel events into one
/// net delta before a single redraw.
fn wheel_lines(event: &Event) -> Option<isize> {
    if let Event::Mouse(m) = event {
        match m.kind {
            MouseEventKind::ScrollUp => Some(-3),
            MouseEventKind::ScrollDown => Some(3),
            _ => None,
        }
    } else {
        None
    }
}

/// One terminal paste is one editor undo step. `\r\n` and a lone `\r` become `\n`.
/// A focused single-line field receives the text with control characters removed.
/// Find text focus still receives it when a menu is also open, matching typed
/// characters. Find command mode, a menu with no text field, and a non-text
/// popup swallow the paste.
fn apply_bracketed_paste(app: &mut App, text: &str) {
    app.format_status = None;
    let text = normalize_paste_newlines(text);
    if text.is_empty() {
        return;
    }

    if let Some(focus) = app.popup_focus() {
        paste_into_popup(app, focus, &text);
        return;
    }
    if app.find_state.as_ref().is_some_and(|fs| fs.editing_text()) {
        app.paste_into_find(&text);
        return;
    }
    if app.goto_state.is_some() {
        app.goto_paste_digits(&text);
        return;
    }
    if app.active_menu.is_some() || app.is_find_active() || app.panel_focus.is_some() {
        return;
    }
    app.active_buffer_mut().insert(&text);
}

fn paste_into_popup(app: &mut App, focus: PopupFocus, text: &str) {
    match focus {
        PopupFocus::FileDialog => {
            for ch in text.chars().filter(|ch| !ch.is_control()) {
                app.file_dialog_input_char(ch);
            }
        }
        PopupFocus::FileBrowser => {
            let name_focused = app.browser_origin_is_save
                && app.browser_button_selected == crate::ui::popups::file_browser::FOCUS_FILENAME;
            if name_focused {
                for ch in text.chars() {
                    app.browser_filename_push(ch);
                }
            }
        }
        PopupFocus::Dictionary => {
            let on_field = app.dictionary.as_ref().is_some_and(|state| {
                state.editor.as_ref().is_some_and(|editor| {
                    editor.focus == crate::ui::popups::dictionary::EditorFocus::Field
                })
            });
            if !on_field {
                return;
            }
            if let Some(editor) = app
                .dictionary
                .as_mut()
                .and_then(|state| state.editor.as_mut())
            {
                for ch in text.chars() {
                    editor.insert_char(ch);
                }
            }
        }
        PopupFocus::Themes => {
            if app.themes_mode != popups::themes::ThemesMode::Edit {
                return;
            }
            let Some(edit) = app.themes_edit.as_mut() else {
                return;
            };
            if !edit.focus.is_text() {
                return;
            }
            for ch in text.chars().filter(|ch| !ch.is_control()) {
                edit.type_char(ch);
            }
        }
        PopupFocus::BasicTool => {
            if let Some(state) = app.basic_tool.as_mut() {
                state.paste(text);
            }
        }
        PopupFocus::ProjectItem => {
            if let Some(state) = app.project_item.as_mut() {
                state.insert(text);
            }
        }
        PopupFocus::Confirm
        | PopupFocus::Reload
        | PopupFocus::Update
        | PopupFocus::ProjectFolder
        | PopupFocus::Help
        | PopupFocus::Configure
        | PopupFocus::IdunColors
        | PopupFocus::WordCount
        | PopupFocus::Spelling => {}
    }
}

fn normalize_paste_newlines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}

fn wheel_pos(event: &Event) -> Option<(u16, u16)> {
    if let Event::Mouse(m) = event {
        match m.kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => Some((m.column, m.row)),
            _ => None,
        }
    } else {
        None
    }
}

/// Update hover states for the focused popup only. Buried popups must not
/// highlight through the top layer, so their hover fields are cleared first.
fn update_hover_states(x: u16, y: u16, app: &mut App) {
    let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
    let term_area = Rect::new(0, 0, tw, th);

    // Clear unfocused hover so a confirm/dialog underneath cannot light up.
    app.file_dialog_button_hover = None;
    app.browser_button_hover = None;
    app.browser_list_hover = None;
    app.confirm_button_hover = None;
    app.reload_button_hover = None;
    if let Some(prompt) = app.update_prompt.as_mut() {
        prompt.button_hover = None;
    }
    if let Some(state) = app.project_item.as_mut() {
        state.button_hover = None;
    }
    app.configure_row_hover = None;
    app.configure_button_hover = None;
    app.themes_list_hover = None;
    app.themes_button_hover = None;
    app.goto_go_hover = false;
    app.basic_tool_button_hover = None;
    if let Some(spelling) = app.spelling.as_mut() {
        spelling.row_hover = None;
        spelling.button_hover = None;
    }
    if let Some(dictionary) = app.dictionary.as_mut() {
        dictionary.row_hover = None;
        dictionary.button_hover = None;
        if let Some(editor) = dictionary.editor.as_mut() {
            editor.button_hover = None;
        }
    }
    if let Some(state) = app.project_picker.as_mut() {
        state.row_hover = None;
    }

    match app.popup_focus() {
        Some(PopupFocus::ProjectFolder) => {
            let popup = popups::file_browser::file_browser_rect(term_area, app.idun);
            let in_popup_x =
                x as usize >= popup.x as usize && (x as usize) < (popup.x + popup.width) as usize;
            if let Some(state) = app.project_picker.as_mut() {
                // Footer button hover uses the click handler's hit-test, so
                // the highlighted button is always the one a click would fire.
                // Hover steals the selection like the file browser: the button
                // highlight stays put when the mouse leaves the button row.
                if let Some(idx) =
                    popups::project_folder::footer_button_at(x, y, term_area, state.mode, app.idun)
                {
                    state.button = idx;
                    state.row_hover = None;
                } else {
                    state.row_hover = if in_popup_x {
                        popups::project_folder::list_row_at(y, term_area, state.selected, app.idun)
                            .filter(|&i| i < state.entries.len())
                    } else {
                        None
                    };
                    // Mouse owns focus: over the list means list focus, so a
                    // previously hovered footer button stops being highlighted.
                    if state.row_hover.is_some() {
                        state.button = popups::project_folder::FOCUS_LIST;
                    }
                }
            }
        }
        Some(PopupFocus::FileDialog) => {
            let popup = popups::file_dialog::file_dialog_rect(term_area, app.idun);
            let btn_y = popups::file_dialog::file_dialog_button_row(popup) as usize;

            if y as usize == btn_y {
                let labels = popups::file_dialog::button_labels(app.file_dialog_is_save);
                let ranges =
                    crate::ui::button::ButtonRow::button_x_ranges(popup, &labels, app.idun);
                let hit = ranges.iter().position(|(s, e)| x >= *s && x < *e);
                // `file_dialog_button_hover` is the transient hit-test used by the
                // click handler to know a button was actually clicked.
                app.file_dialog_button_hover = hit;
                // Hover steals the selection: the highlighted button follows the
                // mouse and STAYS put when the mouse leaves the button row, rather
                // than snapping back to the last keyboard-selected button. We do
                // NOT reset `file_dialog_selected` in the else-branch — that reset
                // is exactly the "jump back" behavior we're removing.
                if let Some(idx) = hit {
                    app.file_dialog_selected = idx;
                }
            }
        }
        Some(PopupFocus::FileBrowser) => {
            let popup = popups::file_browser::file_browser_rect(term_area, app.idun);
            let btn_y = popups::file_browser::footer_button_row(popup) as usize;
            let name_y = popups::file_browser::filename_row(popup) as usize;
            // Horizontal bounds of the popup. The list/Name hit-tests below check
            // the mouse's row (y) but not its column (x); without this guard the
            // row highlight and Name-field focus chase the cursor even when it is
            // off to the side of the popup.
            let in_popup_x =
                x as usize >= popup.x as usize && (x as usize) < (popup.x + popup.width) as usize;
            if y as usize == btn_y {
                let labels = app.browser_footer_labels();
                let ranges =
                    crate::ui::button::ButtonRow::button_x_ranges(popup, &labels, app.idun);
                let hit = ranges.iter().position(|(s, e)| x >= *s && x < *e);
                // Transient hit-test used by the click handler.
                app.browser_button_hover = hit;
                // Hover steals the footer-button selection so the highlight stays
                // on the last-hovered button when the mouse leaves the row, rather
                // than snapping back to the keyboard-focused button.
                if let Some(idx) = hit {
                    app.browser_button_selected = idx;
                }
            } else if app.browser_origin_is_save && in_popup_x && y as usize == name_y {
                app.browser_button_selected = popups::file_browser::FOCUS_FILENAME;
                app.browser_list_hover = None;
            }

            // List-row hover preview. Uses the same row->index math as the click
            // handler so the highlighted row is always the one that would activate
            // on a click. Entries past the last row (blank padding) yield None.
            let area = popups::file_browser::list_area(popup, app.browser_origin_is_save);
            let overflowing = popups::file_browser::list_overflow_bar(
                app.browser_entries.len(),
                app.browser_selected,
                popup,
                app.browser_origin_is_save,
            )
            .overflowing();
            let on_sb = popups::file_browser::list_click_is_scrollbar(
                x as usize,
                y as usize,
                popup,
                app.browser_origin_is_save,
                overflowing,
            );
            let list_hit = if !in_popup_x || on_sb {
                None
            } else {
                popups::file_browser::list_index_at(y as usize, area, app.browser_selected)
                    .filter(|&i| i < app.browser_entries.len())
            };
            app.browser_list_hover = list_hit;
            // Mouse owns focus: being over the list means list focus (sentinel 4),
            // so the previously-hovered footer button doesn't stay highlighted too.
            if list_hit.is_some() {
                app.browser_button_selected = popups::file_browser::FOCUS_LIST;
            }
        }
        Some(PopupFocus::Reload) => {
            let popup = popups::reload::reload_rect(term_area, &app.reload_message, app.idun);
            let btn_y = popups::reload::button_row_y(popup) as usize;
            if y as usize == btn_y {
                let labels = popups::reload::button_labels();
                let ranges =
                    crate::ui::button::ButtonRow::button_x_ranges(popup, &labels, app.idun);
                let hit = hit_button_row(x, &ranges);
                app.reload_button_hover = hit;
                if let Some(idx) = hit {
                    app.reload_selected = idx;
                }
            }
        }
        Some(PopupFocus::ProjectItem) => {
            if let Some(state) = app.project_item.as_mut() {
                let popup = popups::project_item::popup_rect(term_area, state, app.idun);
                if let Some(op) = state.op {
                    state.button_hover = popups::project_item::button_at(popup, op, x, y, app.idun);
                } else if popup.contains((x, y).into()) {
                    if let Some(row) = popups::project_item::menu_row_at(popup, state, y) {
                        state.selected = row;
                    }
                }
            }
        }
        Some(PopupFocus::Update) => {
            let popup = popups::update::update_rect(term_area, app.idun);
            if let Some(prompt) = app.update_prompt.as_mut() {
                if y == popups::update::button_row_y(popup) {
                    let ranges = crate::ui::button::ButtonRow::button_x_ranges(
                        popup,
                        prompt.button_labels(),
                        app.idun,
                    );
                    prompt.button_hover = hit_button_row(x, &ranges);
                    prompt.selected = prompt.button_hover.unwrap_or(prompt.selected);
                }
            }
        }
        Some(PopupFocus::Confirm) => {
            let msg = app.confirm_message.clone();
            let popup = popups::confirm::confirm_rect(term_area, &msg, app.idun);
            let btn_y = popups::confirm::confirm_button_row(popup) as usize;

            if y as usize == btn_y {
                let labels = popups::confirm::BUTTON_LABELS;
                let ranges =
                    crate::ui::button::ButtonRow::button_x_ranges(popup, &labels, app.idun);
                if let Some(idx) = hit_button_row(x, &ranges) {
                    app.confirm_button_hover = Some(idx);
                }
            }
        }
        Some(PopupFocus::Configure) => {
            let popup = popups::configure::configure_rect(term_area, app.idun);
            let row_ys = popups::configure::row_ys(popup);
            if y >= popup.y
                && y < popup.y + popup.height
                && x >= popup.x
                && x < popup.x + popup.width
            {
                let mut on_row = None;
                for (i, &ry) in row_ys.iter().enumerate() {
                    if y == ry {
                        on_row = Some(i);
                    }
                }
                app.configure_row_hover = on_row;
                // Footer button hover.
                let fy = popups::configure::footer_row_y(popup);
                if y == fy {
                    let labels = popups::configure::footer_labels();
                    let ranges =
                        crate::ui::button::ButtonRow::button_x_ranges(popup, &labels, app.idun);
                    app.configure_button_hover = hit_button_row(x, &ranges);
                }
            }
        }
        Some(PopupFocus::Themes) => {
            themes_popup_handle_hover(app, (x as usize, y as usize), (tw, th));
        }
        Some(PopupFocus::Help | PopupFocus::WordCount | PopupFocus::IdunColors) => {}
        Some(PopupFocus::BasicTool) => {
            if let Some(kind) = app.basic_tool.as_ref().map(|state| state.kind) {
                let popup = popups::basic_tool::basic_tool_rect(term_area, kind, app.idun);
                if y == popups::basic_tool::button_row_y(popup, kind) {
                    app.basic_tool_button_hover =
                        popups::basic_tool::button_at(popup, kind, x, y, app.idun);
                }
            }
        }
        Some(PopupFocus::Spelling) => {
            let suggestions = app
                .spelling
                .as_ref()
                .map(|state| state.suggestions.clone())
                .unwrap_or_default();
            match popups::spelling::hit_test(term_area, &suggestions, x, y, app.idun) {
                popups::spelling::SpellingHit::Suggestion(index) => {
                    if let Some(state) = app.spelling.as_mut() {
                        state.row_hover = Some(index);
                        state.selected = index;
                        state.focus = popups::spelling::SpellingFocus::List;
                    }
                }
                popups::spelling::SpellingHit::Button(index) => {
                    if let Some(state) = app.spelling.as_mut() {
                        state.button_hover = Some(index);
                        state.button = index;
                        state.focus = popups::spelling::SpellingFocus::Buttons;
                    }
                }
                popups::spelling::SpellingHit::Inside | popups::spelling::SpellingHit::Outside => {}
            }
        }
        Some(PopupFocus::Dictionary) => dictionary_hover(app, term_area, x, y),
        None => {
            // Menus are not a PopupFocus; skip them entirely while a popup owns input.
            if let Some(menu_name) = app.active_menu.as_deref() {
                let dropdown = crate::ui::header::dropdown_rect(
                    term_area,
                    menu_name,
                    app.idun,
                    active_is_basic(app),
                );

                if x >= dropdown.x
                    && x < dropdown.x + dropdown.width
                    && y >= dropdown.y
                    && y < dropdown.y + dropdown.height
                {
                    let inner_y = y - dropdown.y;
                    let item_idx = (inner_y as usize).saturating_sub(1);

                    let item_count =
                        crate::ui::header::menu_len(menu_name, app.idun, active_is_basic(app));

                    if item_idx < item_count {
                        app.menu_selected = item_idx;
                    }
                }
            }
        }
    }

    if !app.idun && app.goto_state.is_some() {
        let area = app_term_area(app);
        let row = area.height.saturating_sub(2);
        let range = crate::ui::goto::go_button_range(area.width as usize);
        if y == row && range.contains(&(x as usize)) {
            app.goto_go_hover = true;
        }
    }
}

/// Build the wrap layout for the active buffer's current viewport, or None
/// when word_wrap is off. Used by mouse/cursor handlers that need screen-row
/// translation outside the render path.
/// Run `f` on the active buffer and its wrap layout when wrap is on.
fn with_active_wrap_layout<R>(
    app: &mut App,
    f: impl FnOnce(&mut crate::buffer::Buffer, &crate::wrap::WrapLayout) -> R,
) -> Option<R> {
    if !app.config.word_wrap {
        return None;
    }
    let tab = app.config.tab_size;
    let buf = app.active_buffer_mut();
    buf.tab_size = tab;
    // `ensure_wrap_layout` returns immediately while this flag is off. The
    // frame loop sets it; a direct page chord has to as well.
    buf.word_wrap = true;
    buf.with_wrap_layout(f)
}

fn editor_page(app: &mut App, down: bool, extend: bool) {
    let visible = app.editor_visible_lines.get().max(1);
    if app.config.word_wrap {
        with_active_wrap_layout(app, |buf, layout| {
            buf.page_wrapped(layout, down, visible, extend)
        });
    } else {
        if down {
            app.active_buffer_mut().page_down(visible, extend);
        } else {
            app.active_buffer_mut().page_up(visible, extend);
        }
        app.active_buffer_mut().ensure_cursor_visible(visible);
    }
}

/// Drop whichever side list is open so a menu or the find bar can paint.
fn close_open_list(app: &mut App) {
    use crate::ui::side_panel::Side;
    if app.left_panel.is_some() {
        app.close_side(Side::Left);
    }
    if app.right_panel.is_some() {
        app.close_side(Side::Right);
    }
}

/// Commodore-style Ctrl chords when `app.idun` is on. Returns true when handled.
fn idun_ctrl(app: &mut App, code: KeyCode) -> bool {
    use idun::Chord;
    let Some(ch) = idun::chord(code, KeyModifiers::CONTROL) else {
        return false;
    };
    if ch == Chord::NextTab && app.popup_is_open() {
        return false;
    }
    match ch {
        Chord::Menu => {
            close_open_list(app);
            app.open_menu("File");
        }
        Chord::Help => app.open_help(),
        Chord::Comment => app.toggle_line_comment(),
        Chord::LatchSelect => app.select_latched = !app.select_latched,
        Chord::Dedent => {
            let tab = app.config.tab_size;
            app.active_buffer_mut().dedent(tab);
        }
        Chord::LineStart => app.active_buffer_mut().move_home(false),
        Chord::LineEnd => app.active_buffer_mut().move_end(false),
        Chord::PageUp | Chord::PageDown if app.popup_focus() == Some(PopupFocus::Help) => {
            let vis = popups::help::help_body_area(popups::help::help_rect(term_area(), true), true)
                .height as i32;
            let delta = if ch == Chord::PageUp { -vis } else { vis };
            apply_help_scroll(app, delta);
        }
        Chord::PageUp => editor_page(app, false, false),
        Chord::PageDown => editor_page(app, true, false),
        Chord::Redraw => app.redraw_all = true,
        Chord::NextTab => {
            app.close_menu();
            app.switch_tab(1);
        }
    }
    true
}

fn handle_reload_click(x: usize, y: usize, app: &mut App) {
    let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
    let term_area = Rect::new(0, 0, tw, th);
    let popup = popups::reload::reload_rect(term_area, &app.reload_message, app.idun);
    if x >= popup.x as usize
        && x < (popup.x + popup.width) as usize
        && y >= popup.y as usize
        && y < (popup.y + popup.height) as usize
    {
        let btn_y = popups::reload::button_row_y(popup) as usize;
        if y == btn_y {
            if let Some(idx) = app.reload_button_hover {
                let choice = match idx {
                    0 => ReloadChoice::Reload,
                    1 => ReloadChoice::Always,
                    _ => ReloadChoice::Keep,
                };
                app.close_reload(choice);
            }
        }
    } else {
        app.close_reload(ReloadChoice::Keep);
    }
}

fn handle_update_click(x: usize, y: usize, app: &mut App) {
    let popup = popups::update::update_rect(term_area(), app.idun);
    if !popup.contains((x as u16, y as u16).into()) {
        app.update_prompt = None;
        return;
    }
    if let Some(button) = app.update_prompt.as_ref().and_then(|p| p.button_hover) {
        app.update_prompt_choose(button);
    }
}

fn project_browser_right_click(x: u16, y: u16, app: &mut App) {
    use crate::ui::side_panel::{hit_test, panel_geom, PanelHit, PanelKind, Side};
    for (side, rect) in [
        (Side::Left, app.left_panel_area.get()),
        (Side::Right, app.right_panel_area.get()),
    ] {
        if app.kind_on(side) != Some(PanelKind::Project) {
            continue;
        }
        let index = match hit_test(panel_geom(rect, side, app.idun), x, y) {
            PanelHit::Row(row) => Some(app.project_nav.scroll + row),
            PanelHit::Header => None,
            _ => continue,
        };
        app.close_menu();
        app.open_project_menu(index);
    }
}

fn handle_project_item_click(x: usize, y: usize, app: &mut App) {
    use crate::ui::text_field::{caret_in_field, contains_field};
    let (x, y) = (x as u16, y as u16);
    let idun = app.idun;
    let Some(state) = app.project_item.as_mut() else {
        return;
    };
    let popup = popups::project_item::popup_rect(term_area(), state, idun);
    if !popup.contains((x, y).into()) {
        app.project_item = None;
        return;
    }
    let Some(op) = state.op else {
        if let Some(row) = popups::project_item::menu_row_at(popup, state, y) {
            app.choose_project_op(row);
        }
        return;
    };
    let field = popups::project_item::text_field(popup, op);
    if contains_field(field, x, y) {
        state.selected = popups::project_item::FOCUS_FIELD;
        state.caret = caret_in_field(&state.text, state.caret, field, x);
        return;
    }
    match popups::project_item::button_at(popup, op, x, y, idun) {
        Some(0) => app.submit_project_item(),
        Some(_) => app.project_item = None,
        None => {}
    }
}

fn handle_confirm_click(x: usize, y: usize, app: &mut App) {
    let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
    let term_area = Rect::new(0, 0, tw, th);
    let msg = app.confirm_message.clone();
    let popup = popups::confirm::confirm_rect(term_area, &msg, app.idun);
    if x >= popup.x as usize
        && x < (popup.x + popup.width) as usize
        && y >= popup.y as usize
        && y < (popup.y + popup.height) as usize
    {
        let btn_y = popups::confirm::confirm_button_row(popup) as usize;
        if y == btn_y {
            if let Some(hovered) = app.confirm_button_hover {
                let confirmed = hovered == 0;
                let is_quit = app.confirm_action.as_deref() == Some("quit");
                app.close_confirm(confirmed);
                if confirmed && is_quit {
                    app.should_quit = true;
                }
            }
        }
    } else {
        app.close_confirm(false);
    }
}

fn handle_file_browser_click(x: usize, y: usize, app: &mut App) {
    let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
    let term_area = Rect::new(0, 0, tw, th);
    let popup = popups::file_browser::file_browser_rect(term_area, app.idun);
    if x >= popup.x as usize
        && x < (popup.x + popup.width) as usize
        && y >= popup.y as usize
        && y < (popup.y + popup.height) as usize
    {
        let footer_y = popups::file_browser::footer_button_row(popup) as usize;
        let name_y = popups::file_browser::filename_row(popup) as usize;
        let list_area = popups::file_browser::list_area(popup, app.browser_origin_is_save);
        if y == footer_y {
            if let Some(idx) = app.browser_button_hover {
                app.browser_activate_footer(idx);
            }
        } else if app.browser_origin_is_save && y == name_y {
            app.browser_button_selected = popups::file_browser::FOCUS_FILENAME;
        } else if y >= list_area.0 && y < list_area.1 {
            let overflowing = popups::file_browser::list_overflow_bar(
                app.browser_entries.len(),
                app.browser_selected,
                popup,
                app.browser_origin_is_save,
            )
            .overflowing();
            if popups::file_browser::list_click_is_scrollbar(
                x,
                y,
                popup,
                app.browser_origin_is_save,
                overflowing,
            ) {
                apply_browser_scrollbar_at(app, y as u16);
                app.popup_scrollbar_drag = Some(PopupFocus::FileBrowser);
            } else {
                // List row click: select + activate (dir enters, file confirms).
                // Shares the row->index math with the hover preview so the clicked
                // row is always the highlighted one. Recent `[x]` is tested first
                // so a clear click never opens the file.
                let body_h = (list_area.1 - list_area.0).max(1);
                if let Some(idx) =
                    popups::file_browser::list_index_at(y, list_area, app.browser_selected)
                        .filter(|&i| i < app.browser_entries.len())
                {
                    if app.browser_mode == popups::file_browser::BrowserMode::Recent
                        && popups::file_browser::recent_row_click_is_clear(x, popup)
                    {
                        app.remove_recent_at(idx);
                    } else {
                        app.browser_select_index(idx);
                        app.browser_enter_selected();
                    }
                }
                app.editor_visible_lines.set(body_h);
            }
        }
    } else {
        app.close_file_browser(false);
    }
}

fn handle_file_dialog_click(x: usize, y: usize, app: &mut App) {
    let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
    let term_area = Rect::new(0, 0, tw, th);
    let popup = popups::file_dialog::file_dialog_rect(term_area, app.idun);
    if x >= popup.x as usize
        && x < (popup.x + popup.width) as usize
        && y >= popup.y as usize
        && y < (popup.y + popup.height) as usize
    {
        let btn_y = popups::file_dialog::file_dialog_button_row(popup) as usize;
        if y == btn_y {
            if let Some(hovered) = app.file_dialog_button_hover {
                // 0 = Save/Open, 1 = Browse…, 2 = Cancel
                app.close_file_dialog(hovered);
            }
        }
    } else {
        app.close_file_dialog(2); // Cancel
    }
}

fn handle_configure_click(x: usize, y: usize, app: &mut App) {
    let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
    let term_area = Rect::new(0, 0, tw, th);
    let popup = popups::configure::configure_rect(term_area, app.idun);
    let in_popup = (y as u16 >= popup.y && (y as u16) < popup.y + popup.height)
        && (x as u16 >= popup.x && (x as u16) < popup.x + popup.width);
    if in_popup {
        let row_ys = popups::configure::row_ys(popup);
        for (i, &ry) in row_ys.iter().enumerate() {
            if y as u16 == ry {
                if i == popups::configure::ROW_TAB_SIZE {
                    // Tab size: click "<" to decrease, ">" to increase.
                    let (dec_x, inc_x) = popups::configure::tab_size_arrow_xs(popup);
                    let delta = if x as u16 == dec_x {
                        -1
                    } else if x as u16 == inc_x {
                        1
                    } else {
                        0
                    };
                    if delta != 0 {
                        app.configure_adjust(i, delta);
                    }
                } else {
                    app.configure_toggle(i);
                }
                app.configure_selected = i;
            }
        }
        let fy = popups::configure::footer_row_y(popup);
        if y as u16 == fy {
            let labels = popups::configure::footer_labels();
            let ranges = crate::ui::button::ButtonRow::button_x_ranges(popup, &labels, app.idun);
            if let Some(idx) = hit_button_row(x as u16, &ranges) {
                if idx == 0 {
                    app.configure_toggle(app.configure_selected);
                } else {
                    app.close_configure();
                }
            }
        }
    } else {
        app.close_configure();
    }
}

fn handle_help_click(x: usize, y: usize, app: &mut App) {
    let (h_tw, h_th) = crossterm::terminal::size().unwrap_or((80, 24));
    let term_area = Rect::new(0, 0, h_tw, h_th);
    let popup = popups::help::help_rect(term_area, app.idun);
    if x >= popup.x as usize
        && x < (popup.x + popup.width) as usize
        && y >= popup.y as usize
        && y < (popup.y + popup.height) as usize
    {
        if popups::help::help_click_is_scrollbar(
            x,
            y,
            popup,
            app.help_tab,
            app.help_content_scroll.0,
            app.idun,
        ) {
            apply_help_scrollbar_at(app, y as u16);
            app.popup_scrollbar_drag = Some(PopupFocus::Help);
            return;
        }
        // Tab strip sits at inner row y = popup.y + 1.
        let tab_row = (popup.y + 1) as usize;
        if y == tab_row {
            let tabs = popups::help::help_tab_rects();
            for (_label, tab, x_start, x_end) in tabs {
                let sx = (popup.x + *x_start) as usize;
                let ex = (popup.x + *x_end) as usize;
                if x >= sx && x < ex {
                    app.help_tab = *tab;
                    app.help_content_scroll = (0, 0);
                    break;
                }
            }
        }
    } else {
        app.close_help();
    }
}

fn handle_mouse(mouse: MouseEvent, app: &mut App) {
    let (x, y) = (mouse.column, mouse.row);
    app.last_mouse_pos = Some((x, y));

    if matches!(mouse.kind, MouseEventKind::Down(_)) {
        app.format_status = None;
    }

    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            update_hover_states(x, y, app);
            let x = mouse.column as usize;
            let y = mouse.row as usize;

            let mut skip_editor = false;

            // === Dropdown menu clicks ===
            // Leftover open menus are ignored for input once a popup has focus.
            // A menu action that *opens* a popup still runs here because
            // popup_is_open is false until after handle_menu_action.
            if !app.popup_is_open() {
                if let Some(ref menu_name) = app.active_menu {
                    let dropdown = crate::ui::header::dropdown_rect(
                        term_area(),
                        menu_name,
                        app.idun,
                        active_is_basic(app),
                    );
                    let num_items =
                        crate::ui::header::menu_len(menu_name, app.idun, active_is_basic(app));
                    let in_dropdown = crate::ui::side_panel::point_in(dropdown, x as u16, y as u16);
                    if in_dropdown {
                        let item_row = y.saturating_sub(dropdown.y as usize).saturating_sub(1);
                        if item_row < num_items {
                            app.menu_selected = item_row;
                            handle_menu_action(app);
                            app.close_menu();
                            skip_editor = true;
                        } else {
                            app.close_menu();
                            skip_editor = true;
                        }
                    } else {
                        // click outside the open dropdown -> close it
                        app.close_menu();
                        // allow fallthrough for editor click etc.
                    }
                }
            }

            // Only the focused popup receives the click. A menu action that
            // just opened a popup must not be treated as an outside-dismiss.
            if !skip_editor {
                if let Some(focus) = app.popup_focus() {
                    match focus {
                        PopupFocus::Confirm => handle_confirm_click(x, y, app),
                        PopupFocus::Reload => handle_reload_click(x, y, app),
                        PopupFocus::Update => handle_update_click(x, y, app),
                        PopupFocus::ProjectItem => handle_project_item_click(x, y, app),
                        PopupFocus::ProjectFolder => {
                            app.project_picker_click(x, y, term_area());
                        }
                        PopupFocus::FileBrowser => handle_file_browser_click(x, y, app),
                        PopupFocus::FileDialog => handle_file_dialog_click(x, y, app),
                        PopupFocus::Configure => handle_configure_click(x, y, app),
                        PopupFocus::IdunColors => {}
                        PopupFocus::Themes => {
                            themes_popup_handle_click(app, (x, y), &mut skip_editor)
                        }
                        PopupFocus::Help => handle_help_click(x, y, app),
                        PopupFocus::WordCount => {
                            app.close_word_count();
                        }
                        PopupFocus::Spelling => handle_spelling_click(x, y, app),
                        PopupFocus::Dictionary => handle_dictionary_click(x, y, app),
                        PopupFocus::BasicTool => handle_basic_tool_click(x, y, app),
                    }
                    skip_editor = true;
                }
            }

            if !skip_editor && app.goto_state.is_some() {
                let area = app_term_area(app);
                let row = area.height.saturating_sub(2);
                let range = crate::ui::goto::go_button_range(area.width as usize);
                if y as u16 == row && range.contains(&x) {
                    app.goto_submit();
                    skip_editor = true;
                }
            }

            if !skip_editor {
                if let Some(hbar) = editor_hscrollbar_rect(app) {
                    if y as u16 == hbar.y {
                        if let Some(target) = hscrollbar_target_for_col(app, x as u16) {
                            let buf = app.active_buffer_mut();
                            buf.scroll_offset.1 = target;
                            buf.clamp_hscroll();
                            app.hscrollbar_drag_active = true;
                            app.scrollbar_drag_active = false;
                            app.mouse_drag_active = false;
                            skip_editor = true;
                        }
                    }
                }
            }

            if !skip_editor && panel_click(app, x as u16, y as u16) {
                skip_editor = true;
            }

            if !skip_editor {
                let header_rows = crate::ui::layout::HEADER_ROWS as usize;
                // Scrollbar lives in the rightmost column of the editor render
                // area. Handle click-to-jump / drag-to-scrub here, ahead of
                // header/editor handling, so a scrollbar press never places the
                // cursor or starts a text selection. (find-bar row is excluded
                // by `scrollbar_target_for_row`'s vis-bounded y range.)
                if is_editor_vscrollbar_col(app, x, y) {
                    if let Some(target) = scrollbar_target_for_row(app, y) {
                        let vis = app.editor_visible_lines.get().max(1);
                        let word_wrap = app.config.word_wrap;
                        let buf = app.active_buffer_mut();
                        buf.scroll_offset.0 = target;
                        if word_wrap {
                            buf.ensure_wrap_layout();
                            let total = buf
                                .cached_wrap()
                                .map(|layout| layout.total_screen_rows)
                                .unwrap_or(0);
                            buf.clamp_scroll_wrapped(total);
                        } else {
                            buf.clamp_scroll(vis);
                        }
                        app.scrollbar_drag_active = true;
                        app.hscrollbar_drag_active = false;
                        app.mouse_drag_active = false;
                    }
                } else if y < header_rows {
                    // Header rows (menu/tabs + separator rule): tabs, menus or [+]
                    handle_header_click(x, app);
                } else {
                    // Editor area starts below the header + separator.
                    let editor_start_y = header_rows;
                    if y >= editor_start_y {
                        let editor_y = y - editor_start_y;
                        let vis = app.editor_visible_lines.get().max(1);
                        if editor_y < vis {
                            let gutter = app.gutter_width();
                            if let Some(local) = editor_local_x(app, x).filter(|col| *col >= gutter)
                            {
                                let col_in_row = local - gutter;
                                let placed = with_active_wrap_layout(app, |buf, layout| {
                                    // Wrap on: editor_y is a screen row offset; add scroll.
                                    let screen_row = buf.scroll_offset.0 + editor_y;
                                    let target_byte = crate::wrap::byte_of_screen_row(
                                        layout, &buf.rope, 0, screen_row, col_in_row,
                                    );
                                    buf.cursor = target_byte.min(buf.rope.len_bytes());
                                    buf.clear_selection();
                                    // Screen-row ensure: in-view clicks are a no-op. The
                                    // unwrapped helper treats scroll_offset.0 as a logical
                                    // line and jumps the page under wrap.
                                    buf.ensure_cursor_visible_wrapped(layout, vis);
                                });
                                if placed.is_none() {
                                    let buf = app.active_buffer_mut();
                                    let hscroll = buf.scroll_offset.1;
                                    // visual_col must account for hscroll: screen col 0 in content == logical hscroll
                                    let visual_col = col_in_row + hscroll;
                                    let visual_line = buf.scroll_offset.0 + editor_y;
                                    buf.set_cursor_from_visual(visual_line, visual_col);
                                    // Do not force recenter here (ensure only if offscreen).
                                    buf.ensure_cursor_visible(vis);
                                }
                                // Begin a mouse-drag selection session; cleared on MouseUp
                                // or when a modal popup opens. Drives edge auto-scroll.
                                app.mouse_drag_active = true;
                            }
                        }
                        // clicks in find bar / padded / status area are ignored for cursor placement
                    }
                }
            }
        }
        // Mouse-wheel scrolling is coalesced and applied directly in run_app
        // (one net delta per burst → one redraw), so wheel events never reach
        // handle_mouse. These arms are intentionally absent there.
        MouseEventKind::Moved => {
            update_hover_states(x, y, app);
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            if let Some(side) = app.panel_resize_drag {
                app.resize_panel_to_pointer(side, x);
                return;
            }
            if let Some(side) = app.panel_scrollbar_drag {
                app.scroll_panel_to_row(side, y);
                return;
            }
            // Popup overflow-bar scrub is independent of the editor scrollbar
            // flag (that flag is cleared while a modal is open).
            match app.popup_scrollbar_drag {
                Some(PopupFocus::Help) => {
                    apply_help_scrollbar_at(app, y);
                    return;
                }
                Some(PopupFocus::FileBrowser) => {
                    apply_browser_scrollbar_at(app, y);
                    return;
                }
                Some(PopupFocus::Themes) => {
                    apply_themes_role_scrollbar_at(app, y);
                    return;
                }
                Some(PopupFocus::Dictionary) => {
                    apply_dictionary_scrollbar_at(app, y);
                    return;
                }
                _ => {}
            }
            // Two drag modes (mutually exclusive): scrollbar scrub vs text
            // selection. The flag is set on MouseDown; route accordingly.
            if app.hscrollbar_drag_active {
                if let Some(target) = hscrollbar_target_for_col(app, x) {
                    let buf = app.active_buffer_mut();
                    buf.scroll_offset.1 = target;
                    buf.clamp_hscroll();
                }
                return;
            }
            if app.scrollbar_drag_active {
                if let Some(target) = scrollbar_target_for_row(app, y as usize) {
                    let vis = app.editor_visible_lines.get().max(1);
                    let word_wrap = app.config.word_wrap;
                    let buf = app.active_buffer_mut();
                    buf.scroll_offset.0 = target;
                    if word_wrap {
                        buf.ensure_wrap_layout();
                        let total = buf
                            .cached_wrap()
                            .map(|layout| layout.total_screen_rows)
                            .unwrap_or(0);
                        buf.clamp_scroll_wrapped(total);
                    } else {
                        buf.clamp_scroll(vis);
                    }
                }
            } else if app.mouse_drag_active {
                // Extend selection from a fixed anchor (set on the first drag move),
                // so dragging works in BOTH directions. The click handler seeds the
                // anchor by clearing it; extend_selection_to then captures the cursor
                // as the anchor on first use. visual_col must include hscroll to match
                // the click handler's column mapping.
                extend_drag_to_mouse(app);
            }
        }
        // Middle-click on a file tab closes that tab (standard TUI behavior).
        // Reuses the header hit-test so the same tab geometry drives both the
        // left-click focus and the middle-click close. A modified tab still
        // routes through the unsaved-changes confirm dialog.
        MouseEventKind::Down(MouseButton::Middle) => {
            if !app.popup_is_open() {
                let width = app.header_width.get();
                let width = if width == 0 {
                    crossterm::terminal::size()
                        .map(|(w, _)| w as usize)
                        .unwrap_or(80)
                } else {
                    width
                };
                let names = app.tab_names();
                let layout = crate::ui::header::layout_tab_strip(&names, width, app.tab_scroll);
                if let crate::ui::header::HeaderHit::Tab(i) =
                    crate::ui::header::hit_test_header(x as usize, &layout)
                {
                    if i < app.buffers.len() {
                        app.close_tab(i);
                    }
                }
            }
        }
        MouseEventKind::Down(MouseButton::Right) => {
            if !app.popup_is_open() {
                project_browser_right_click(x, y, app);
            }
        }
        MouseEventKind::Up(MouseButton::Left) => {
            // End any in-progress drag selection session. Edge auto-scroll keys
            // off this flag, so it must be cleared as soon as the button releases.
            app.mouse_drag_active = false;
            app.scrollbar_drag_active = false;
            app.hscrollbar_drag_active = false;
            app.popup_scrollbar_drag = None;
            app.panel_scrollbar_drag = None;
            app.panel_resize_drag = None;
        }
        // Horizontal mouse-wheel (Shift+wheel on most terminals) scrolls the
        // view sideways. Vertical wheel is coalesced in run_app, but horizontal
        // events pass through here since wheel_lines ignores them. Swallow
        // while a popup owns focus so the editor underneath cannot pan.
        MouseEventKind::ScrollLeft | MouseEventKind::ScrollRight if app.popup_is_open() => {}
        MouseEventKind::ScrollLeft => {
            if wheel_target(app, x, y) == WheelTarget::TabStrip {
                app.scroll_tab_strip(-1);
            } else {
                app.active_buffer_mut().scroll_horizontal(-4);
            }
        }
        MouseEventKind::ScrollRight => {
            if wheel_target(app, x, y) == WheelTarget::TabStrip {
                app.scroll_tab_strip(1);
            } else {
                app.active_buffer_mut().scroll_horizontal(4);
            }
        }
        _ => {}
    }
}

fn editor_hscrollbar_rect(app: &App) -> Option<Rect> {
    if any_modal_open(app) || !app.editor_hscrollbar_visible.get() {
        return None;
    }
    let vis = app.editor_visible_lines.get().max(1);
    let content_w = app.editor_visible_width.get().max(1);
    let bar_y = crate::ui::layout::HEADER_ROWS + vis as u16;
    // Gutter + text + the 1-col vertical bar, so `┘` is clickable too.
    // Origin shifts the bar when a left panel is open.
    let width = (app.gutter_width() + content_w + 1) as u16;
    Some(Rect::new(app.editor_origin_x.get(), bar_y, width, 1))
}

fn hscrollbar_target_for_col(app: &App, x: u16) -> Option<usize> {
    let area = editor_hscrollbar_rect(app)?;
    let buf = app.active_buffer();
    let bar = crate::ui::scrollbar::OverflowBar {
        // +1 so max_position == max_hscroll (extra EOL caret column).
        total: buf.max_line_width.saturating_add(1),
        position: buf.scroll_offset.1,
        viewport: buf.visible_width.max(1),
    };
    bar.target_for_col(x, area)
}

/// Map a screen row `y` to a target top-line scroll offset for the editor
/// scrollbar (proportional click-to-jump / drag-to-scrub). Returns `None` when
/// a modal is open or `y` is outside the scrollbar's vertical extent (which
/// excludes the find-bar row when the find bar is open). The mapping skips the
/// rendered `↑`/`↓` end cells and mirrors the `max = line_count - vis` clamp
/// used by `Buffer::scroll` / `clamp_scroll`, keeping it in sync with the thumb
/// calibration in `ui::editor::render`.
fn scrollbar_target_for_row(app: &App, y: usize) -> Option<usize> {
    if any_modal_open(app) {
        return None;
    }
    let header = crate::ui::layout::HEADER_ROWS as usize;
    let vis = app.editor_visible_lines.get().max(1);
    let sb_top = header;
    let sb_bottom = header + vis; // exclusive
    if !(sb_top..sb_bottom).contains(&y) {
        return None;
    }
    let total = if app.config.word_wrap {
        let buf = app.active_buffer();
        buf.cached_wrap()
            .map(|layout| layout.total_screen_rows)
            .unwrap_or_else(|| {
                crate::wrap::total_screen_rows(&buf.rope, buf.visible_width, app.config.tab_size)
            })
    } else {
        app.active_buffer().line_count()
    };
    let max = total.saturating_sub(vis);
    if max == 0 {
        return Some(0); // content fits viewport — no scroll range
    }
    // Exclude the ↑/↓ end cells so the clickable track matches the rendered one.
    let track = vis.saturating_sub(2).max(1);
    let rel = y.saturating_sub(sb_top + 1).min(track); // skip top ↑ cell
    let frac = rel as f64 / track as f64;
    Some((frac * max as f64).round() as usize)
}

/// Map `app.last_mouse_pos` to a target byte and extend the active drag
/// selection to it. Shared by the `Drag` event path and the edge-auto-scroll
/// timeout path so both produce identical selection behavior.
fn extend_drag_to_mouse(app: &mut App) {
    let (x, y) = match app.last_mouse_pos {
        Some(p) => p,
        None => return,
    };
    let (x, y) = (x as usize, y as usize);
    let header_rows = crate::ui::layout::HEADER_ROWS as usize;
    if y < header_rows {
        return;
    }
    let editor_y = y - header_rows;
    let gutter = app.gutter_width();
    let local = drag_local_x(app, x);
    if local < gutter {
        return;
    }
    let col_in_row = local - gutter;
    let wrapped = with_active_wrap_layout(app, |buf, layout| {
        let screen_row = buf.scroll_offset.0 + editor_y;
        crate::wrap::byte_of_screen_row(layout, &buf.rope, 0, screen_row, col_in_row)
    });
    let buf = app.active_buffer_mut();
    let target_byte = wrapped.unwrap_or_else(|| {
        let hscroll = buf.scroll_offset.1;
        let visual_col = col_in_row + hscroll;
        let visual_line = buf.scroll_offset.0 + editor_y;
        buf.byte_at_visual(visual_line, visual_col)
    });
    buf.mouse_extend_to(target_byte);
}

/// If a drag is in progress and the mouse currently sits at the top/bottom or
/// left/right edge of the editor viewport, return the per-tick scroll delta
/// (rows, cols) that should be applied to keep scrolling past the edge.
/// Returns `None` when not at any edge.
fn drag_edge_delta(app: &App) -> Option<(isize, isize)> {
    let (x, y) = app.last_mouse_pos?;
    let (x, y) = (x as usize, y as usize);
    let header_rows = crate::ui::layout::HEADER_ROWS as usize;
    if y < header_rows {
        return None;
    }
    let editor_y = y - header_rows;
    let vis = app.editor_visible_lines.get().max(1);
    let gutter = app.gutter_width();
    let local = drag_local_x(app, x);

    let mut drow: isize = 0;
    let mut dcol: isize = 0;
    if editor_y == 0 {
        drow = -1;
    } else if editor_y >= vis.saturating_sub(1) {
        drow = 1;
    }
    if !app.config.word_wrap {
        let visible_width = app.editor_visible_width.get().max(1);
        if local <= gutter {
            dcol = -1;
        } else if local >= gutter + visible_width.saturating_sub(1) {
            dcol = 1;
        }
    }

    if drow == 0 && dcol == 0 {
        None
    } else {
        Some((drow, dcol))
    }
}

/// Resolve which footer-button index (if any) a mouse column hits, given the
/// `(start,end)` x-ranges produced by [`ButtonRow::button_x_ranges`]. Shared by
/// the Configure and Themes click/hover handlers so both agree with the renderer.
fn hit_button_row(x: u16, ranges: &[(u16, u16)]) -> Option<usize> {
    for (i, (s, e)) in ranges.iter().enumerate() {
        if x >= *s && x < *e {
            return Some(i);
        }
    }
    None
}

// ===================== Themes popup input handlers =====================
//
// These helpers keep main.rs's event match arms short while giving the Themes
// popup the same keyboard + mouse parity as the other popups (AGENTS Core
// Principle 2). State mutations go through `App` methods where possible.

fn themes_popup_handle_vert(app: &mut App, delta: i32) {
    // List mode only: Edit wheel calls `scroll_roles` directly; Edit arrows go
    // through `handle_edit_key`.
    let registry = crate::themes::ThemeRegistry::load();
    let n = registry.all().len();
    if n == 0 {
        return;
    }
    let new = ((app.themes_selected as i32 + delta) % n as i32 + n as i32) % n as i32;
    app.themes_selected = new as usize;
}

fn themes_popup_handle_enter(app: &mut App) {
    // List mode only: Edit Enter is handled by `handle_edit_key`.
    app.apply_theme_by_index(app.themes_selected);
}

fn themes_popup_handle_esc(app: &mut App) {
    use popups::themes::ThemesMode;
    if app.themes_mode == ThemesMode::Edit {
        // Cancel editor → back to list.
        app.themes_edit = None;
        app.themes_mode = ThemesMode::List;
        app.popup_scrollbar_drag = None;
    } else {
        app.close_themes();
    }
}

/// Begin editing. When `copy_name` is true we're making a new theme from the
/// currently selected source (built-in or custom) with a blank name — the
/// user must type one before saving. Editing a built-in also forces a copy.
fn themes_popup_start_edit(app: &mut App, copy_name: bool) {
    use popups::themes::{ThemeEditState, ThemesMode};
    let registry = crate::themes::ThemeRegistry::load();
    let source = registry.all().get(app.themes_selected).cloned().cloned();
    let Some(source) = source else { return };
    let is_built_in = registry.is_built_in(&source.name);
    // Editing a built-in always becomes a Save-As (copy), so we never mutate
    // the hardcoded themes.
    let force_copy = is_built_in || copy_name;
    let name_override = if force_copy {
        Some(String::new())
    } else {
        None
    };
    let edit = ThemeEditState::new(source, name_override);
    app.themes_edit = Some(edit);
    app.themes_mode = ThemesMode::Edit;
}

/// Attempt to save the in-progress theme. On success, apply it and return to
/// list mode; on failure, surface the error inline (stored on the edit state).
fn themes_popup_try_save(app: &mut App) {
    use popups::themes::ThemesMode;
    let Some(edit) = app.themes_edit.as_ref() else {
        return;
    };
    let name = edit.name.trim().to_string();
    if name.is_empty() {
        // Can't save without a name — just stay in editor. The footer already
        // advertises the requirement.
        return;
    }
    let mut theme = edit.theme.clone();
    theme.name = name.clone();
    // Mutate the registry in place: build it once, save through it, then drop.
    let mut registry = crate::themes::ThemeRegistry::load();
    match registry.save_custom(theme.clone()) {
        Ok(_path) => {
            // Apply live + persist as the active theme.
            app.theme = theme.clone();
            app.config.set_theme(&theme.name);
            app.themes_edit = None;
            app.themes_mode = ThemesMode::List;
            app.popup_scrollbar_drag = None;
            // Re-select the saved theme in the list.
            let idx = registry.all().iter().position(|t| t.name == theme.name);
            if let Some(i) = idx {
                app.themes_selected = i;
            }
        }
        Err(e) => {
            // Surface the error in the editor's name field (best-effort).
            if let Some(edit) = app.themes_edit.as_mut() {
                edit.color_err = Some(format!("save failed: {e}"));
            }
        }
    }
}

/// Request deletion of the selected theme. Built-ins refuse; customs are
/// removed immediately (a confirm popup could gate this, but for now we keep
/// the flow short — undo is via re-saving the .toml).
fn themes_popup_request_delete(app: &mut App) {
    let registry = crate::themes::ThemeRegistry::load();
    let name_opt = registry
        .all()
        .get(app.themes_selected)
        .map(|t| t.name.clone());
    let Some(name) = name_opt else { return };
    if registry.is_built_in(&name) {
        return; // can't delete built-ins
    }
    let mut registry = crate::themes::ThemeRegistry::load();
    let _ = registry.delete_custom(&name);
    // Clamp selection into the new range.
    let n = registry.all().len();
    if app.themes_selected >= n && n > 0 {
        app.themes_selected = n - 1;
    }
}

/// Mouse hover for the Themes popup (both modes).
fn themes_popup_handle_hover(app: &mut App, pos: (usize, usize), term: (u16, u16)) {
    use popups::themes::ThemesMode;
    let (x, y) = pos;
    let term_area = Rect::new(0, 0, term.0, term.1);
    let (popup, footer_y, footer_labels) = match app.themes_mode {
        ThemesMode::List => {
            let p = popups::themes::list_rect(term_area);
            (
                p,
                popups::themes::list_footer_y(p),
                popups::themes::list_footer_labels().to_vec(),
            )
        }
        ThemesMode::Edit => {
            let p = popups::themes::edit_rect(term_area);
            (
                p,
                popups::themes::footer_row_y(p),
                popups::themes::edit_footer_labels().to_vec(),
            )
        }
    };
    let in_popup = (y as u16) >= popup.y
        && (y as u16) < popup.y + popup.height
        && (x as u16) >= popup.x
        && (x as u16) < popup.x + popup.width;

    if !in_popup {
        app.themes_list_hover = None;
        app.themes_button_hover = None;
        return;
    }

    // Footer button hover.
    if y as u16 == footer_y {
        let ranges = crate::ui::button::ButtonRow::button_x_ranges(popup, &footer_labels, false);
        app.themes_button_hover = hit_button_row(x as u16, &ranges);
    } else {
        app.themes_button_hover = None;
    }

    // List-mode row hover.
    if app.themes_mode == ThemesMode::List {
        let registry = crate::themes::ThemeRegistry::load();
        let built_in_count = registry.built_ins().len();
        let total = registry.all().len();
        app.themes_list_hover =
            popups::themes::list_row_to_index(y as u16, popup, built_in_count, total);
    }
}

/// Mouse click for the Themes popup (both modes).
fn themes_popup_handle_click(app: &mut App, pos: (usize, usize), skip_editor: &mut bool) {
    use popups::themes::{EditFocus, ThemesMode};
    let (x, y) = pos;
    let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
    let term_area = Rect::new(0, 0, tw, th);
    let (popup, footer_y, footer_labels) = match app.themes_mode {
        ThemesMode::List => {
            let p = popups::themes::list_rect(term_area);
            (
                p,
                popups::themes::list_footer_y(p),
                popups::themes::list_footer_labels().to_vec(),
            )
        }
        ThemesMode::Edit => {
            let p = popups::themes::edit_rect(term_area);
            (
                p,
                popups::themes::footer_row_y(p),
                popups::themes::edit_footer_labels().to_vec(),
            )
        }
    };
    let in_popup = (y as u16) >= popup.y
        && (y as u16) < popup.y + popup.height
        && (x as u16) >= popup.x
        && (x as u16) < popup.x + popup.width;

    if !in_popup {
        // Click outside closes (list) or cancels (editor).
        themes_popup_handle_esc(app);
        *skip_editor = true;
        return;
    }
    *skip_editor = true;

    // Footer button click.
    if y as u16 == footer_y {
        let ranges = crate::ui::button::ButtonRow::button_x_ranges(popup, &footer_labels, false);
        if let Some(idx) = hit_button_row(x as u16, &ranges) {
            match app.themes_mode {
                ThemesMode::List => match idx {
                    0 => app.apply_theme_by_index(app.themes_selected),
                    1 => themes_popup_start_edit(app, false),
                    2 => themes_popup_start_edit(app, true),
                    3 => themes_popup_request_delete(app),
                    _ => app.close_themes(),
                },
                ThemesMode::Edit => match idx {
                    0 => themes_popup_try_save(app),
                    _ => themes_popup_handle_esc(app),
                },
            }
            return;
        }
    }

    // List-mode: row click applies the theme.
    if app.themes_mode == ThemesMode::List {
        let registry = crate::themes::ThemeRegistry::load();
        let built_in_count = registry.built_ins().len();
        let total = registry.all().len();
        if let Some(idx) = popups::themes::list_row_to_index(y as u16, popup, built_in_count, total)
        {
            app.themes_selected = idx;
            app.apply_theme_by_index(app.themes_selected);
        }
        return;
    }

    if y as u16 == popups::themes::name_row_y(popup) {
        if let Some(edit) = app.themes_edit.as_mut() {
            edit.focus = EditFocus::Name;
        }
        return;
    }
    if y as u16 == popups::themes::hex_row_y(popup) {
        if let Some(edit) = app.themes_edit.as_mut() {
            edit.focus = EditFocus::Hex;
        }
        return;
    }

    let overflowing = app
        .themes_edit
        .as_ref()
        .map(|e| popups::themes::roles_overflow_bar(e.role_scroll).overflowing())
        .unwrap_or(false);
    if app.themes_mode == ThemesMode::Edit
        && popups::themes::roles_click_is_scrollbar(x, y, popup, overflowing)
    {
        apply_themes_role_scrollbar_at(app, y as u16);
        app.popup_scrollbar_drag = Some(PopupFocus::Themes);
        return;
    }

    let roles = popups::themes::roles_list_area(popup, overflowing);
    if (y as u16) >= roles.y
        && (y as u16) < roles.y.saturating_add(roles.height)
        && (x as u16) >= roles.x
        && (x as u16) < roles.x.saturating_add(roles.width)
    {
        let rel = (y as u16).saturating_sub(roles.y);
        if let Some(edit) = app.themes_edit.as_mut() {
            let idx = (edit.role_scroll as usize).saturating_add(rel as usize);
            if (rel as usize) < popups::themes::ROLE_VISIBLE as usize
                && idx < popups::themes::ROLE_FIELDS.len()
            {
                edit.role_selected = idx;
                use popups::themes::color_buf_for;
                use popups::themes::field_value;
                edit.color_buf = color_buf_for(&field_value(&edit.theme, edit.role_selected));
                edit.color_err = None;
                edit.focus = EditFocus::Role;
            }
        }
        return;
    }

    let pal = popups::themes::palette_area(popup);
    if let Some(i) = crate::ui::color_picker::hit_swatch(pal, x as u16, y as u16) {
        if let Some(edit) = app.themes_edit.as_mut() {
            edit.apply_swatch_at(i);
            edit.focus = EditFocus::Palette;
        }
        return;
    }

    for ch in 0u8..3 {
        if y as u16 != popups::themes::slider_row_y(popup, ch) {
            continue;
        }
        let bar = popups::themes::slider_bar_area(popup, ch);
        let (channel, focus) = match ch {
            0 => (crate::ui::color_picker::Channel::R, EditFocus::SliderR),
            1 => (crate::ui::color_picker::Channel::G, EditFocus::SliderG),
            _ => (crate::ui::color_picker::Channel::B, EditFocus::SliderB),
        };
        if let Some(edit) = app.themes_edit.as_mut() {
            edit.focus = focus;
            let col = x as u16;
            if col >= bar.x && col < bar.x.saturating_add(bar.width) {
                let v = crate::ui::color_picker::slider_value_at_x(
                    col.saturating_sub(bar.x),
                    crate::ui::color_picker::SLIDER_BAR_W,
                );
                edit.set_channel_value(channel, v);
            }
        }
        return;
    }
}

/// Ctrl shortcuts that may run while a centered popup has focus.
enum PopupCtrl {
    Quit,
    BrowserToggleHidden,
    ProjectToggleHidden,
}

fn popup_ctrl_action(code: KeyCode, app: &App) -> Option<PopupCtrl> {
    match code {
        KeyCode::Char('q') => Some(PopupCtrl::Quit),
        KeyCode::Char('h') if app.popup_focus() == Some(PopupFocus::FileBrowser) => {
            Some(PopupCtrl::BrowserToggleHidden)
        }
        KeyCode::Char('h') if app.popup_focus() == Some(PopupFocus::ProjectFolder) => {
            Some(PopupCtrl::ProjectToggleHidden)
        }
        _ => None,
    }
}

fn handle_reload_key(code: KeyCode, app: &mut App) {
    let left = if app.idun {
        matches!(code, KeyCode::Left | KeyCode::BackTab | KeyCode::Up)
    } else {
        matches!(code, KeyCode::Left | KeyCode::BackTab)
    };
    let right = if app.idun {
        matches!(code, KeyCode::Right | KeyCode::Tab | KeyCode::Down)
    } else {
        matches!(code, KeyCode::Right | KeyCode::Tab)
    };
    match code {
        _ if left => {
            app.reload_selected = if app.reload_selected == 0 {
                2
            } else {
                app.reload_selected - 1
            };
        }
        _ if right => {
            app.reload_selected = (app.reload_selected + 1) % 3;
        }
        KeyCode::Char('y' | 'Y' | 'r' | 'R') => {
            app.close_reload(ReloadChoice::Reload);
        }
        KeyCode::Char('a' | 'A') => {
            app.close_reload(ReloadChoice::Always);
        }
        KeyCode::Char('n' | 'N' | 'k' | 'K') | KeyCode::Esc => {
            app.close_reload(ReloadChoice::Keep);
        }
        KeyCode::Enter => {
            let choice = match app.reload_selected {
                0 => ReloadChoice::Reload,
                1 => ReloadChoice::Always,
                _ => ReloadChoice::Keep,
            };
            app.close_reload(choice);
        }
        _ => {}
    }
}

fn handle_update_key(code: KeyCode, app: &mut App) {
    let Some(prompt) = app.update_prompt.as_mut() else {
        return;
    };
    let count = prompt.button_labels().len();
    match code {
        KeyCode::Left | KeyCode::Up | KeyCode::BackTab => {
            prompt.selected = (prompt.selected + count - 1) % count;
        }
        KeyCode::Right | KeyCode::Down | KeyCode::Tab => {
            prompt.selected = (prompt.selected + 1) % count;
        }
        KeyCode::Enter => {
            let button = prompt.selected;
            app.update_prompt_choose(button);
        }
        KeyCode::Esc => app.update_prompt = None,
        _ => {}
    }
}

fn idun_project_item_cursor(
    state: &popups::project_item::ProjectItemState,
    area: Rect,
) -> (u16, u16) {
    use crate::ui::popups::project_item::{button_labels, button_row_y, popup_rect, text_field};
    let popup = popup_rect(area, state, true);
    let Some(op) = state.op else {
        return (popup.x + 1, popup.y + 2 + state.selected as u16);
    };
    match state.selected.checked_sub(1) {
        Some(button) => idun_button_mark(popup, &button_labels(op), button, button_row_y(popup)),
        None => {
            let field = text_field(popup, op);
            let col = crate::ui::text_field::caret_column(&state.text, state.caret, field.width);
            (field.x + col, field.y)
        }
    }
}

fn handle_project_item_key(code: KeyCode, app: &mut App) {
    use crate::ui::popups::project_item::FOCUS_FIELD;
    let Some(state) = app.project_item.as_mut() else {
        return;
    };
    if state.op.is_none() {
        match code {
            KeyCode::Up | KeyCode::BackTab | KeyCode::Char('k') => state.step(-1),
            KeyCode::Down | KeyCode::Tab | KeyCode::Char('j') => state.step(1),
            KeyCode::Enter => {
                let row = state.selected;
                app.choose_project_op(row);
            }
            KeyCode::Esc => app.project_item = None,
            _ => {}
        }
        return;
    }
    let on_field = state.selected == FOCUS_FIELD;
    match code {
        KeyCode::Esc => app.project_item = None,
        KeyCode::Enter if state.selected == 2 => app.project_item = None,
        KeyCode::Enter => app.submit_project_item(),
        KeyCode::Tab | KeyCode::Down => state.step(1),
        KeyCode::BackTab | KeyCode::Up => state.step(-1),
        KeyCode::Left if on_field => state.move_caret(-1),
        KeyCode::Right if on_field => state.move_caret(1),
        KeyCode::Left | KeyCode::Right => state.selected = 3 - state.selected,
        KeyCode::Home if on_field => state.caret = 0,
        KeyCode::End if on_field => state.caret = state.text.chars().count(),
        KeyCode::Backspace if on_field => state.backspace(),
        KeyCode::Delete if on_field => state.delete_forward(),
        KeyCode::Char(ch) if on_field => state.insert(ch.encode_utf8(&mut [0; 4])),
        _ => {}
    }
}

fn active_is_basic(app: &App) -> bool {
    app.active_buffer().language == crate::buffer::Language::Basic
}

fn idun_basic_tool_cursor(app: &App, area: ratatui::layout::Rect) -> (u16, u16) {
    use crate::ui::popups::basic_tool::BasicToolFocus;
    let state = app.basic_tool.as_ref().expect("basic tool open");
    let popup = popups::basic_tool::basic_tool_rect(area, state.kind, true);
    match state.focus {
        BasicToolFocus::Primary | BasicToolFocus::Cancel => idun_button_mark(
            popup,
            &popups::basic_tool::button_labels(state.kind),
            usize::from(state.focus == BasicToolFocus::Cancel),
            popups::basic_tool::button_row_y(popup, state.kind),
        ),
        BasicToolFocus::Strip => (
            popups::basic_tool::strip_mark_x(popup, state.strip_rem),
            popups::basic_tool::strip_row_y(popup),
        ),
        BasicToolFocus::File => {
            let field = popups::basic_tool::file_field(popup);
            let col =
                crate::ui::text_field::caret_column(&state.file, state.file_caret, field.width);
            (field.x.saturating_add(col), field.y)
        }
        BasicToolFocus::Step => {
            let field = popups::basic_tool::step_field(popup, state.kind);
            let col =
                crate::ui::text_field::caret_column(&state.step, state.step_caret, field.width);
            (field.x.saturating_add(col), field.y)
        }
    }
}

fn handle_basic_tool_key(code: KeyCode, app: &mut App) -> bool {
    use crate::ui::popups::basic_tool::BasicToolFocus;
    let Some(state) = app.basic_tool.as_ref() else {
        return true;
    };
    let focus = state.focus;
    let on_field = matches!(focus, BasicToolFocus::File | BasicToolFocus::Step);
    if app.active_menu.is_some() {
        if !on_field {
            return false;
        }
        match code {
            KeyCode::Char(ch) if ch.is_ascii_digit() => {
                if let Some(state) = app.basic_tool.as_mut() {
                    state.type_char(ch);
                }
                true
            }
            KeyCode::Backspace => {
                if let Some(state) = app.basic_tool.as_mut() {
                    state.backspace();
                }
                true
            }
            _ => false,
        }
    } else {
        basic_tool_key(code, app, focus);
        true
    }
}

fn basic_tool_key(
    code: KeyCode,
    app: &mut App,
    focus: crate::ui::popups::basic_tool::BasicToolFocus,
) {
    use crate::ui::popups::basic_tool::BasicToolFocus;
    let on_button = matches!(focus, BasicToolFocus::Primary | BasicToolFocus::Cancel);
    let on_field = matches!(focus, BasicToolFocus::File | BasicToolFocus::Step);
    if app.idun && on_button {
        let delta = match code {
            KeyCode::Left | KeyCode::Up => Some(-1),
            KeyCode::Right | KeyCode::Down => Some(1),
            _ => None,
        };
        if let Some(delta) = delta {
            if let Some(state) = app.basic_tool.as_mut() {
                state.nudge_button(delta);
            }
            return;
        }
    }
    match code {
        KeyCode::Esc => app.close_basic_tool(),
        KeyCode::Tab => {
            if let Some(state) = app.basic_tool.as_mut() {
                state.cycle(true);
            }
        }
        KeyCode::BackTab => {
            if let Some(state) = app.basic_tool.as_mut() {
                state.cycle(false);
            }
        }
        KeyCode::Enter => {
            if focus == BasicToolFocus::Cancel {
                app.close_basic_tool();
            } else {
                app.basic_tool_submit();
            }
        }
        KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') if focus == BasicToolFocus::Strip => {
            if let Some(state) = app.basic_tool.as_mut() {
                state.toggle_strip();
            }
        }
        KeyCode::Left if on_field => {
            if let Some(state) = app.basic_tool.as_mut() {
                state.move_caret(-1);
            }
        }
        KeyCode::Right if on_field => {
            if let Some(state) = app.basic_tool.as_mut() {
                state.move_caret(1);
            }
        }
        KeyCode::Home if on_field => {
            if let Some(state) = app.basic_tool.as_mut() {
                state.caret_home();
            }
        }
        KeyCode::End if on_field => {
            if let Some(state) = app.basic_tool.as_mut() {
                state.caret_end();
            }
        }
        KeyCode::Backspace if on_field => {
            if let Some(state) = app.basic_tool.as_mut() {
                state.backspace();
            }
        }
        KeyCode::Delete if on_field => {
            if let Some(state) = app.basic_tool.as_mut() {
                state.delete_forward();
            }
        }
        KeyCode::Char(ch) => {
            if let Some(state) = app.basic_tool.as_mut() {
                state.type_char(ch);
            }
        }
        _ => {}
    }
}

fn handle_basic_tool_click(x: usize, y: usize, app: &mut App) {
    use crate::ui::popups::basic_tool::{BasicToolFocus, FieldHit};
    let Some(kind) = app.basic_tool.as_ref().map(|state| state.kind) else {
        return;
    };
    let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
    let term = Rect::new(0, 0, tw, th);
    let popup = popups::basic_tool::basic_tool_rect(term, kind, app.idun);
    let x = x as u16;
    let y = y as u16;
    let inside = x >= popup.x
        && x < popup.x.saturating_add(popup.width)
        && y >= popup.y
        && y < popup.y.saturating_add(popup.height);
    if !inside {
        app.close_basic_tool();
        return;
    }
    match popups::basic_tool::button_at(popup, kind, x, y, app.idun) {
        Some(0) => {
            if let Some(state) = app.basic_tool.as_mut() {
                state.focus = BasicToolFocus::Primary;
            }
            app.basic_tool_submit();
            return;
        }
        Some(_) => {
            app.close_basic_tool();
            return;
        }
        None => {}
    }
    let hit = app
        .basic_tool
        .as_ref()
        .and_then(|state| popups::basic_tool::field_hit(popup, state, x, y));
    if let Some(state) = app.basic_tool.as_mut() {
        match hit {
            Some(FieldHit::File(caret)) => {
                state.focus = BasicToolFocus::File;
                state.file_caret = caret;
            }
            Some(FieldHit::Step(caret)) => {
                state.focus = BasicToolFocus::Step;
                state.step_caret = caret;
            }
            Some(FieldHit::Yes) => {
                state.focus = BasicToolFocus::Strip;
                state.strip_rem = true;
            }
            Some(FieldHit::No) => {
                state.focus = BasicToolFocus::Strip;
                state.strip_rem = false;
            }
            None => {}
        }
    }
}

/// Returns true when the caller should leave `run_app` immediately (quit confirmed).
fn handle_confirm_key(code: KeyCode, app: &mut App) -> bool {
    match code {
        KeyCode::Left | KeyCode::Up if app.idun => {
            app.confirm_selected = 0;
            false
        }
        KeyCode::Right | KeyCode::Down if app.idun => {
            app.confirm_selected = 1;
            false
        }
        KeyCode::Left => {
            app.confirm_selected = 0;
            false
        }
        KeyCode::Right => {
            app.confirm_selected = 1;
            false
        }
        KeyCode::Char('y' | 'Y') => {
            let is_quit = app.confirm_action.as_deref() == Some("quit");
            app.close_confirm(true);
            if is_quit {
                app.should_quit = true;
                return true;
            }
            false
        }
        KeyCode::Char('n' | 'N') => {
            app.close_confirm(false);
            false
        }
        KeyCode::Enter => {
            let confirmed = app.confirm_selected == 0; // 0 = Confirm
            let is_quit = app.confirm_action.as_deref() == Some("quit");
            app.close_confirm(confirmed);
            if confirmed && is_quit {
                app.should_quit = true;
            }
            false
        }
        KeyCode::Esc => {
            app.close_confirm(false);
            false
        }
        _ => false,
    }
}

fn handle_file_browser_key(code: KeyCode, app: &mut App) {
    // Focus model: `browser_button_selected` holds a footer index (0..=3),
    // FOCUS_LIST (list), or FOCUS_FILENAME (Save As Name field).
    // Open Tab: list -> 0 -> 1 -> 2 -> 3 -> list
    // Save As Tab: list -> Name -> 0 -> 1 -> 2 -> 3 -> list
    //
    // NOTE: Ctrl+H (toggle hidden) is handled up in the CONTROL block —
    // adding it here would be dead code.
    use popups::file_browser::{FOCUS_FILENAME, FOCUS_LIST};

    let name_focused = app.browser_origin_is_save && app.browser_button_selected == FOCUS_FILENAME;
    if name_focused {
        match code {
            KeyCode::Char(ch) if !ch.is_control() => app.browser_filename_push(ch),
            KeyCode::Backspace => app.browser_filename_backspace(),
            KeyCode::Enter => app.browser_use_current_folder(),
            KeyCode::Tab => app.browser_button_selected = 0,
            KeyCode::Esc => app.close_file_browser(false),
            KeyCode::Up => app.browser_button_selected = FOCUS_LIST,
            KeyCode::Down => app.browser_button_selected = 0,
            _ => {}
        }
        return;
    }

    match code {
        KeyCode::Up | KeyCode::Char('k') => {
            app.browser_move_cursor(-1);
            app.browser_button_selected = FOCUS_LIST;
        }
        KeyCode::Down | KeyCode::Char('j') => {
            app.browser_move_cursor(1);
            app.browser_button_selected = FOCUS_LIST;
        }
        KeyCode::Char('g') => {
            app.browser_jump(false);
        }
        KeyCode::Char('G') => {
            app.browser_jump(true);
        }
        KeyCode::PageUp => {
            let vh = app.editor_visible_lines.get().max(4);
            app.browser_page(true, vh);
        }
        KeyCode::PageDown => {
            let vh = app.editor_visible_lines.get().max(4);
            app.browser_page(false, vh);
        }
        KeyCode::Tab => {
            app.browser_button_selected = if app.browser_origin_is_save {
                match app.browser_button_selected {
                    FOCUS_LIST => FOCUS_FILENAME,
                    FOCUS_FILENAME => 0,
                    n if n < 3 => n + 1,
                    _ => FOCUS_LIST,
                }
            } else {
                match app.browser_button_selected {
                    FOCUS_LIST => 0,
                    n if n < 3 => n + 1,
                    _ => FOCUS_LIST,
                }
            };
        }
        KeyCode::Enter => match app.browser_button_selected {
            0..=3 => app.browser_activate_footer(app.browser_button_selected),
            FOCUS_FILENAME => app.browser_use_current_folder(),
            _ => app.browser_enter_selected(),
        },
        // `l`/Right activate the focused thing (list entry or button).
        KeyCode::Char('l') | KeyCode::Right => match app.browser_button_selected {
            0..=3 => app.browser_activate_footer(app.browser_button_selected),
            FOCUS_FILENAME => {}
            _ => app.browser_enter_selected(),
        },
        KeyCode::Delete => {
            if app.browser_mode == popups::file_browser::BrowserMode::Recent
                && app.browser_button_selected == FOCUS_LIST
            {
                app.remove_recent_at(app.browser_selected);
            }
        }
        KeyCode::Backspace => {
            if app.browser_mode == popups::file_browser::BrowserMode::Recent
                && app.browser_button_selected == FOCUS_LIST
            {
                app.remove_recent_at(app.browser_selected);
            } else {
                app.browser_go_up();
            }
        }
        // `h`/Left/- go up one directory. (Plain `h` only —
        // Ctrl+H is handled up in the CONTROL block.)
        KeyCode::Char('-') | KeyCode::Left | KeyCode::Char('h') => {
            app.browser_go_up();
        }
        KeyCode::Esc | KeyCode::Char('q') => {
            app.close_file_browser(false);
        }
        // Swallow every other key so unbound chars (e.g. 'x', 'f') don't
        // leak into the underlying file dialog's path field.
        _ => {}
    }
}

fn handle_file_dialog_key(code: KeyCode, app: &mut App) {
    let left = if app.idun {
        matches!(code, KeyCode::Left | KeyCode::BackTab | KeyCode::Up)
    } else {
        matches!(code, KeyCode::Left | KeyCode::BackTab)
    };
    let right = if app.idun {
        matches!(code, KeyCode::Right | KeyCode::Tab | KeyCode::Down)
    } else {
        matches!(code, KeyCode::Right | KeyCode::Tab)
    };
    match code {
        _ if left => {
            // Cycle 0 -> 2 -> 1 -> 0 (right-to-left visual order).
            app.file_dialog_selected = match app.file_dialog_selected {
                0 => 2,
                2 => 1,
                _ => 0,
            };
        }
        _ if right => {
            // Cycle 0 -> 1 -> 2 -> 0.
            app.file_dialog_selected = match app.file_dialog_selected {
                0 => 1,
                1 => 2,
                _ => 0,
            };
        }
        KeyCode::Char(ch) => {
            app.file_dialog_input_char(ch);
        }
        KeyCode::Backspace => {
            app.file_dialog_backspace();
        }
        KeyCode::Enter => {
            // 0 = Save/Open, 1 = Browse…, 2 = Cancel
            app.close_file_dialog(app.file_dialog_selected);
        }
        KeyCode::Esc => {
            app.close_file_dialog(2); // Cancel
        }
        _ => {}
    }
}

fn handle_help_key(code: KeyCode, app: &mut App) {
    match code {
        KeyCode::Esc | KeyCode::F(1) => {
            app.close_help();
        }
        KeyCode::Tab => {
            app.help_tab = app.help_tab.next();
            app.help_content_scroll = (0, 0);
        }
        KeyCode::Char('1') => {
            app.help_tab = popups::help::HelpTab::Shortcuts;
            app.help_content_scroll = (0, 0);
        }
        KeyCode::Char('2') => {
            app.help_tab = popups::help::HelpTab::Languages;
            app.help_content_scroll = (0, 0);
        }
        KeyCode::Char('3') => {
            app.help_tab = popups::help::HelpTab::About;
            app.help_content_scroll = (0, 0);
        }
        KeyCode::Up | KeyCode::Char('k') => apply_help_scroll(app, -1),
        KeyCode::Down | KeyCode::Char('j') => apply_help_scroll(app, 1),
        KeyCode::PageUp => {
            let vis = popups::help::help_body_area(
                popups::help::help_rect(term_area(), app.idun),
                app.idun,
            )
            .height;
            apply_help_scroll(app, -(vis as i32).max(1));
        }
        KeyCode::PageDown => {
            let vis = popups::help::help_body_area(
                popups::help::help_rect(term_area(), app.idun),
                app.idun,
            )
            .height;
            apply_help_scroll(app, (vis as i32).max(1));
        }
        _ => {}
    }
}

fn handle_configure_key(code: KeyCode, app: &mut App) {
    match code {
        KeyCode::Esc => {
            app.close_configure();
        }
        KeyCode::Char('j') | KeyCode::Down => {
            let n = App::configure_row_count();
            app.configure_selected = (app.configure_selected + 1) % n;
        }
        KeyCode::Char('k') | KeyCode::Up => {
            let n = App::configure_row_count();
            app.configure_selected = if app.configure_selected == 0 {
                n - 1
            } else {
                app.configure_selected - 1
            };
        }
        KeyCode::Left => {
            app.configure_adjust(app.configure_selected, -1);
        }
        KeyCode::Right => {
            app.configure_adjust(app.configure_selected, 1);
        }
        KeyCode::Enter => {
            app.configure_toggle(app.configure_selected);
        }
        _ => {}
    }
}

fn handle_themes_key(code: KeyCode, app: &mut App) {
    use popups::themes::{ThemesEditCmd, ThemesMode};
    if app.themes_mode == ThemesMode::Edit {
        let cmd = if let Some(edit) = app.themes_edit.as_mut() {
            popups::themes::handle_edit_key(edit, code)
        } else {
            return;
        };
        match cmd {
            ThemesEditCmd::Save => themes_popup_try_save(app),
            ThemesEditCmd::Cancel => themes_popup_handle_esc(app),
            ThemesEditCmd::None => {}
        }
        return;
    }
    match code {
        KeyCode::Esc => {
            themes_popup_handle_esc(app);
        }
        KeyCode::Char('j') | KeyCode::Down => {
            themes_popup_handle_vert(app, 1);
        }
        KeyCode::Char('k') | KeyCode::Up => {
            themes_popup_handle_vert(app, -1);
        }
        KeyCode::Enter => {
            themes_popup_handle_enter(app);
        }
        KeyCode::Char('e') => {
            themes_popup_start_edit(app, /*copy_name=*/ false);
        }
        KeyCode::Char('n') => {
            themes_popup_start_edit(app, /*copy_name=*/ true);
        }
        KeyCode::Char('d') => {
            themes_popup_request_delete(app);
        }
        KeyCode::Char('s') => {
            themes_popup_try_save(app);
        }
        _ => {}
    }
}

fn handle_word_count_key(code: KeyCode, app: &mut App) {
    if matches!(code, KeyCode::Esc) {
        app.close_word_count();
    }
}

fn handle_spelling_key(code: KeyCode, app: &mut App) {
    use popups::spelling::SpellingFocus;
    let (list_len, on_list) = {
        let Some(state) = app.spelling.as_ref() else {
            return;
        };
        let list_len = state.suggestions.len();
        (list_len, state.focus == SpellingFocus::List && list_len > 0)
    };
    match code {
        KeyCode::Esc => app.close_spelling(),
        KeyCode::Tab | KeyCode::BackTab => {
            if let Some(state) = app.spelling.as_mut() {
                state.focus = if state.focus == SpellingFocus::List && list_len > 0 {
                    SpellingFocus::Buttons
                } else if list_len > 0 {
                    SpellingFocus::List
                } else {
                    SpellingFocus::Buttons
                };
                state.row_hover = None;
                state.button_hover = None;
            }
        }
        KeyCode::Up | KeyCode::Char('k') => {
            if let Some(state) = app.spelling.as_mut() {
                if on_list {
                    state.selected = if state.selected == 0 {
                        list_len - 1
                    } else {
                        state.selected - 1
                    };
                } else {
                    state.button = if state.button == 0 {
                        2
                    } else {
                        state.button - 1
                    };
                    state.focus = SpellingFocus::Buttons;
                }
            }
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if let Some(state) = app.spelling.as_mut() {
                if on_list {
                    state.selected = (state.selected + 1) % list_len;
                } else {
                    state.button = (state.button + 1) % 3;
                    state.focus = SpellingFocus::Buttons;
                }
            }
        }
        KeyCode::Left => {
            if let Some(state) = app.spelling.as_mut() {
                if !on_list {
                    state.button = if state.button == 0 {
                        2
                    } else {
                        state.button - 1
                    };
                    state.focus = SpellingFocus::Buttons;
                }
            }
        }
        KeyCode::Right => {
            if let Some(state) = app.spelling.as_mut() {
                if !on_list {
                    state.button = (state.button + 1) % 3;
                    state.focus = SpellingFocus::Buttons;
                }
            }
        }
        KeyCode::Enter => {
            if on_list {
                let index = app
                    .spelling
                    .as_ref()
                    .map(|state| state.selected)
                    .unwrap_or(0);
                app.accept_spelling(index);
            } else {
                let button = app.spelling.as_ref().map(|state| state.button).unwrap_or(2);
                spelling_activate_button(button, app);
            }
        }
        KeyCode::Char('a') => app.spelling_add_word(),
        KeyCode::Char('i') => app.spelling_ignore(),
        _ => {}
    }
}

fn spelling_activate_button(button: usize, app: &mut App) {
    match button {
        0 => app.spelling_add_word(),
        1 => app.spelling_ignore(),
        _ => app.close_spelling(),
    }
}

fn handle_spelling_click(x: usize, y: usize, app: &mut App) {
    let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
    let term_area = Rect::new(0, 0, tw, th);
    let suggestions = app
        .spelling
        .as_ref()
        .map(|state| state.suggestions.clone())
        .unwrap_or_default();
    match popups::spelling::hit_test(term_area, &suggestions, x as u16, y as u16, app.idun) {
        popups::spelling::SpellingHit::Suggestion(index) => app.accept_spelling(index),
        popups::spelling::SpellingHit::Button(index) => spelling_activate_button(index, app),
        popups::spelling::SpellingHit::Outside => app.close_spelling(),
        popups::spelling::SpellingHit::Inside => {}
    }
}

fn dictionary_viewport(app: &App) -> usize {
    popups::dictionary::list_viewport(popups::dictionary::dictionary_rect(term_area(), app.idun))
}

fn apply_dictionary_scrollbar_at(app: &mut App, y: u16) {
    let popup = popups::dictionary::dictionary_rect(term_area(), app.idun);
    let sb = popups::dictionary::scrollbar_rect(popup);
    let (count, scroll) = app
        .dictionary
        .as_ref()
        .map(|state| (state.words.len(), state.scroll))
        .unwrap_or((0, 0));
    let bar = popups::dictionary::list_overflow(count, scroll, popup);
    if let Some(pos) = bar.target_for_row(y, sb) {
        app.dictionary_set_scroll(pos, popups::dictionary::list_viewport(popup));
    }
}

fn dictionary_hover(app: &mut App, area: Rect, x: u16, y: u16) {
    let editing = app
        .dictionary
        .as_ref()
        .is_some_and(|state| state.editor.is_some());
    if editing {
        if let popups::dictionary::EditorHit::Button(index) =
            popups::dictionary::editor_hit(area, x, y, app.idun)
        {
            if let Some(editor) = app
                .dictionary
                .as_mut()
                .and_then(|state| state.editor.as_mut())
            {
                editor.button_hover = Some(index);
                editor.button = index;
                editor.focus = popups::dictionary::EditorFocus::Buttons;
            }
        }
        return;
    }
    let (words, scroll) = app
        .dictionary
        .as_ref()
        .map(|state| (state.words.clone(), state.scroll))
        .unwrap_or_default();
    match popups::dictionary::hit_test(area, &words, scroll, x, y, app.idun) {
        popups::dictionary::DictionaryHit::Row(index)
        | popups::dictionary::DictionaryHit::Clear(index) => {
            if let Some(state) = app.dictionary.as_mut() {
                state.row_hover = Some(index);
                state.selected = index;
                state.focus = popups::dictionary::DictionaryFocus::List;
            }
        }
        popups::dictionary::DictionaryHit::Button(index) => {
            if let Some(state) = app.dictionary.as_mut() {
                state.button_hover = Some(index);
                state.button = index;
                state.focus = popups::dictionary::DictionaryFocus::Buttons;
            }
        }
        popups::dictionary::DictionaryHit::Scrollbar
        | popups::dictionary::DictionaryHit::Inside
        | popups::dictionary::DictionaryHit::Outside => {}
    }
}

fn handle_dictionary_key(code: KeyCode, app: &mut App) {
    let editing = app
        .dictionary
        .as_ref()
        .is_some_and(|state| state.editor.is_some());
    if editing {
        handle_dictionary_editor_key(code, app);
    } else {
        handle_dictionary_list_key(code, app);
    }
}

fn handle_dictionary_list_key(code: KeyCode, app: &mut App) {
    use popups::dictionary::DictionaryFocus;
    let on_list = app
        .dictionary
        .as_ref()
        .is_some_and(|state| state.focus == DictionaryFocus::List && !state.words.is_empty());
    let viewport = dictionary_viewport(app);
    match code {
        KeyCode::Esc => app.close_dictionary(),
        KeyCode::Tab | KeyCode::BackTab => app.dictionary_toggle_focus(),
        KeyCode::Up | KeyCode::Char('k') => {
            if on_list {
                app.dictionary_move(-1, viewport);
            } else {
                app.dictionary_cycle_button(-1);
            }
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if on_list {
                app.dictionary_move(1, viewport);
            } else {
                app.dictionary_cycle_button(1);
            }
        }
        KeyCode::Left => app.dictionary_cycle_button(-1),
        KeyCode::Right => app.dictionary_cycle_button(1),
        KeyCode::Enter => app.dictionary_activate_focused(),
        KeyCode::Char('a') => app.dictionary_begin_add(),
        KeyCode::Char('e') => app.dictionary_begin_edit(),
        KeyCode::Delete | KeyCode::Backspace => {
            app.dictionary_remove_selected(dictionary_viewport(app))
        }
        _ => {}
    }
}

fn handle_dictionary_editor_key(code: KeyCode, app: &mut App) {
    use popups::dictionary::EditorFocus;
    let on_field = app.dictionary.as_ref().is_some_and(|state| {
        state
            .editor
            .as_ref()
            .is_some_and(|editor| editor.focus == EditorFocus::Field)
    });
    match code {
        KeyCode::Esc => app.dictionary_cancel_editor(),
        KeyCode::Enter => {
            let cancel = app.dictionary.as_ref().is_some_and(|state| {
                state.editor.as_ref().is_some_and(|editor| {
                    editor.focus == EditorFocus::Buttons && editor.button == 1
                })
            });
            if cancel {
                app.dictionary_cancel_editor();
            } else {
                app.dictionary_commit_editor(dictionary_viewport(app));
            }
        }
        KeyCode::Tab | KeyCode::BackTab => {
            if let Some(editor) = app
                .dictionary
                .as_mut()
                .and_then(|state| state.editor.as_mut())
            {
                editor.focus = if editor.focus == EditorFocus::Field {
                    EditorFocus::Buttons
                } else {
                    EditorFocus::Field
                };
                editor.button_hover = None;
            }
        }
        KeyCode::Left => {
            if on_field {
                if let Some(editor) = app
                    .dictionary
                    .as_mut()
                    .and_then(|state| state.editor.as_mut())
                {
                    editor.move_caret(-1);
                }
            } else if let Some(editor) = app
                .dictionary
                .as_mut()
                .and_then(|state| state.editor.as_mut())
            {
                editor.button = if editor.button == 0 { 1 } else { 0 };
                editor.button_hover = None;
            }
        }
        KeyCode::Right => {
            if on_field {
                if let Some(editor) = app
                    .dictionary
                    .as_mut()
                    .and_then(|state| state.editor.as_mut())
                {
                    editor.move_caret(1);
                }
            } else if let Some(editor) = app
                .dictionary
                .as_mut()
                .and_then(|state| state.editor.as_mut())
            {
                editor.button = if editor.button == 0 { 1 } else { 0 };
                editor.button_hover = None;
            }
        }
        KeyCode::Home => {
            if let Some(editor) = app
                .dictionary
                .as_mut()
                .and_then(|state| state.editor.as_mut())
            {
                editor.caret_home();
            }
        }
        KeyCode::End => {
            if let Some(editor) = app
                .dictionary
                .as_mut()
                .and_then(|state| state.editor.as_mut())
            {
                editor.caret_end();
            }
        }
        KeyCode::Backspace => {
            if let Some(editor) = app
                .dictionary
                .as_mut()
                .and_then(|state| state.editor.as_mut())
            {
                editor.backspace();
            }
        }
        KeyCode::Delete => {
            if let Some(editor) = app
                .dictionary
                .as_mut()
                .and_then(|state| state.editor.as_mut())
            {
                editor.delete_forward();
            }
        }
        KeyCode::Char(ch) => {
            if let Some(editor) = app
                .dictionary
                .as_mut()
                .and_then(|state| state.editor.as_mut())
            {
                editor.insert_char(ch);
            }
        }
        KeyCode::Up | KeyCode::Down if !on_field => {
            if let Some(editor) = app
                .dictionary
                .as_mut()
                .and_then(|state| state.editor.as_mut())
            {
                editor.button = if editor.button == 0 { 1 } else { 0 };
                editor.focus = EditorFocus::Buttons;
                editor.button_hover = None;
            }
        }
        _ => {}
    }
}

fn handle_dictionary_click(x: usize, y: usize, app: &mut App) {
    let term_area = term_area();
    let editing = app
        .dictionary
        .as_ref()
        .and_then(|state| state.editor.clone());
    if let Some(editor) = editing {
        match popups::dictionary::editor_hit(term_area, x as u16, y as u16, app.idun) {
            popups::dictionary::EditorHit::Field => {
                let field = popups::dictionary::editor_field_rect(popups::dictionary::editor_rect(
                    term_area, app.idun,
                ));
                let caret = popups::dictionary::caret_from_click(
                    &editor.draft,
                    editor.caret,
                    field,
                    x as u16,
                );
                if let Some(editor) = app
                    .dictionary
                    .as_mut()
                    .and_then(|state| state.editor.as_mut())
                {
                    editor.caret = caret;
                    editor.focus = popups::dictionary::EditorFocus::Field;
                    editor.button_hover = None;
                }
            }
            popups::dictionary::EditorHit::Button(0) => {
                app.dictionary_commit_editor(dictionary_viewport(app))
            }
            popups::dictionary::EditorHit::Button(_) => app.dictionary_cancel_editor(),
            popups::dictionary::EditorHit::Outside => app.dictionary_cancel_editor(),
            popups::dictionary::EditorHit::Inside => {}
        }
        return;
    }
    let (words, scroll) = app
        .dictionary
        .as_ref()
        .map(|state| (state.words.clone(), state.scroll))
        .unwrap_or_default();
    match popups::dictionary::hit_test(term_area, &words, scroll, x as u16, y as u16, app.idun) {
        popups::dictionary::DictionaryHit::Row(index) => {
            if let Some(state) = app.dictionary.as_mut() {
                state.selected = index;
                state.focus = popups::dictionary::DictionaryFocus::List;
            }
        }
        popups::dictionary::DictionaryHit::Clear(index) => {
            app.dictionary_remove_at(index, dictionary_viewport(app))
        }
        popups::dictionary::DictionaryHit::Button(index) => app.dictionary_activate_button(index),
        popups::dictionary::DictionaryHit::Scrollbar => {
            apply_dictionary_scrollbar_at(app, y as u16);
            app.popup_scrollbar_drag = Some(PopupFocus::Dictionary);
        }
        popups::dictionary::DictionaryHit::Outside => app.close_dictionary(),
        popups::dictionary::DictionaryHit::Inside => {}
    }
}

/// True when `(x, y)` is the editor vertical scrollbar column. Header row
/// last cells (`[+]`, `[>]`) must not be treated as the scrollbar. The bar
/// is the last column of the editor rect, not the terminal, once a right
/// panel is open.
fn is_editor_vscrollbar_col(app: &App, x: usize, y: usize) -> bool {
    if y < crate::ui::layout::HEADER_ROWS as usize {
        return false;
    }
    let origin = app.editor_origin_x.get() as usize;
    if x < origin {
        return false;
    }
    let gutter = app.gutter_width();
    let content = app.editor_visible_width.get().max(1);
    x - origin == gutter + content
}

/// Editor-local column, or `None` when `x` is over a side panel.
///
/// With no right panel, columns past the bar still count as editor columns
/// so a stale viewport width cannot drop a click.
fn editor_local_x(app: &App, x: usize) -> Option<usize> {
    let origin = app.editor_origin_x.get() as usize;
    if x < origin {
        return None;
    }
    let local = x - origin;
    if app.right_panel.is_some() {
        let span = app.gutter_width() + app.editor_visible_width.get().max(1) + 1;
        if local >= span {
            return None;
        }
    }
    Some(local)
}

/// Screen `x` shifted into the editor, clamped to the text edge when a right
/// panel is open so a drag into that panel extends the selection instead of
/// reading the list's columns as text.
fn drag_local_x(app: &App, x: usize) -> usize {
    let origin = app.editor_origin_x.get() as usize;
    let shifted = x.saturating_sub(origin);
    if app.right_panel.is_some() {
        let max = app.gutter_width() + app.editor_visible_width.get().max(1);
        shifted.min(max)
    } else {
        shifted
    }
}

fn desktop_ctrl_g(app: &mut App) -> bool {
    if app.idun {
        return false;
    }
    app.toggle_goto();
    true
}

fn editor_ctrl_a(app: &mut App) {
    if app.goto_state.is_some() {
        return;
    }
    if app.is_find_active() {
        app.replace_all();
    } else {
        app.active_buffer_mut().select_all();
    }
}

fn handle_goto_key(app: &mut App, code: KeyCode) -> bool {
    if app.goto_state.is_none() {
        return false;
    }
    match code {
        KeyCode::Char(ch) if ch.is_ascii_digit() => {
            app.goto_insert_digit(ch);
            true
        }
        KeyCode::Backspace => {
            app.goto_backspace();
            true
        }
        KeyCode::Enter if app.active_menu.is_none() => {
            app.goto_submit();
            true
        }
        KeyCode::Esc => {
            app.close_goto();
            true
        }
        _ => false,
    }
}

fn bottom_bar_rows(app: &App) -> u16 {
    if app.is_find_active() {
        if app.idun {
            2
        } else {
            1
        }
    } else if app.goto_state.is_some() {
        1
    } else {
        0
    }
}

/// True when any modal/popup is open and the editor (and its drag selection)
/// should be suspended.
fn any_modal_open(app: &App) -> bool {
    app.show_help
        || app.show_word_count
        || app.show_configure
        || app.show_idun_colors
        || app.show_themes
        || app.show_file_dialog
        || app.show_file_browser
        || app.show_confirm
        || app.show_reload
        || app.spelling.is_some()
        || app.dictionary.is_some()
        || app.basic_tool.is_some()
        || app.update_prompt.is_some()
        || app.project_item.is_some()
        || app.active_menu.is_some()
        || app.find_state.is_some()
        || app.goto_state.is_some()
}

fn handle_header_click(x: usize, app: &mut App) {
    let width = app.header_width.get();
    let width = if width == 0 {
        crossterm::terminal::size()
            .map(|(w, _)| w as usize)
            .unwrap_or(80)
    } else {
        width
    };
    app.clamp_tab_strip(width);
    let names = app.tab_names();
    let layout = crate::ui::header::layout_tab_strip(&names, width, app.tab_scroll);
    match crate::ui::header::hit_test_header(x, &layout) {
        crate::ui::header::HeaderHit::Menu(name) => app.open_menu(name),
        crate::ui::header::HeaderHit::Tab(i) => {
            if i < app.buffers.len() {
                app.active = i;
                app.ensure_active_tab_visible();
            }
            app.close_menu();
        }
        crate::ui::header::HeaderHit::Plus => {
            app.new_tab();
            app.close_menu();
        }
        crate::ui::header::HeaderHit::ScrollLeft => {
            if layout.can_scroll_left {
                app.scroll_tab_strip(-1);
            }
            app.close_menu();
        }
        crate::ui::header::HeaderHit::ScrollRight => {
            if layout.can_scroll_right {
                app.scroll_tab_strip(1);
            }
            app.close_menu();
        }
        crate::ui::header::HeaderHit::Miss => {
            if app.active_menu.is_some() {
                app.close_menu();
            }
        }
    }
}

fn handle_menu_action(app: &mut App) {
    let menu = match app.active_menu.clone() {
        Some(m) => m,
        None => return,
    };
    let items = crate::ui::header::menu_items(&menu, app.idun, active_is_basic(app));
    let Some(label) = items.get(app.menu_selected) else {
        return;
    };
    // `dispatch_label` keeps a trailing ellipsis (`Themes...`). The stem is
    // the label with that ellipsis removed, so Help cannot land on Themes
    // when the Settings menu drops the theme editor.
    match crate::ui::header::dispatch_label(label).trim_end_matches('.') {
        "New" => app.new_tab(),
        "Open" => app.show_file_dialog(false),
        "Open Project Folder" => app.show_project_picker(),
        "Project Browser" => app.toggle_project_browser(),
        "Save" => {
            let _ = app.save_current();
        }
        "Save As" => app.show_file_dialog(true),
        "Close Tab" => app.close_current_tab(),
        "Next Tab" => app.switch_tab(1),
        "Quit" => app.request_quit(),
        "Undo" => app.undo(),
        "Redo" => app.redo(),
        "Cut" => app.cut(),
        "Copy" => {
            app.copy_selection_or_line();
        }
        "Paste" => app.paste(),
        "Select All" => app.active_buffer_mut().select_all(),
        "Go to Line" => app.open_goto(),
        "Find & Replace" => {
            app.goto_state = None;
            app.goto_go_hover = false;
            if app.find_state.is_none() {
                app.toggle_find();
            }
            if let Some(fs) = &mut app.find_state {
                fs.focus = FindFocus::Query;
            }
        }
        "Word Count" => app.compute_and_show_word_count(),
        "Format Document" => {
            app.format_current_document();
        }
        "Toggle Word Wrap" => app.toggle_word_wrap(),
        "Toggle Syntax Highlighting" => app.toggle_syntax_highlighting(),
        "Toggle Comment" => app.toggle_line_comment(),
        "Toggle Spellcheck" => app.toggle_spellcheck(),
        "Spelling" => app.open_spelling(),
        "Dictionary" => app.open_dictionary(),
        "Function List" => app.toggle_symbol_list(crate::ui::side_panel::PanelKind::Functions),
        "Variables List" => app.toggle_symbol_list(crate::ui::side_panel::PanelKind::Variables),
        "Renumber Lines" => {
            app.open_basic_tool(crate::ui::popups::basic_tool::BasicToolKind::Renumber)
        }
        "Compile to PRG" => {
            app.open_basic_tool(crate::ui::popups::basic_tool::BasicToolKind::Compile)
        }
        "Configure" => app.open_configure(),
        "Colors" => app.open_idun_colors(),
        "Themes" => app.open_themes(),
        "Check for Updates" => app.check_for_updates(),
        "Help" => app.open_help(),
        _ => {}
    }
}

fn panel_key_reaches_global(key: &crossterm::event::KeyEvent, app: &App) -> bool {
    if key.modifiers.contains(KeyModifiers::ALT)
        || matches!(key.code, KeyCode::F(1) | KeyCode::F(7))
    {
        return true;
    }
    app.idun
        && key.modifiers == KeyModifiers::CONTROL
        && matches!(
            key.code,
            KeyCode::Char('g') | KeyCode::Char('q') | KeyCode::Char('l')
        )
}

/// Alt+Left / Alt+Right focus the open list on that side.
/// The chord is consumed either way, so a missing list does not move the caret.
/// Shift or Control keeps the key for selection and for the Ctrl dispatcher.
fn handle_panel_focus_chord(key: &crossterm::event::KeyEvent, app: &mut App) -> bool {
    use crate::ui::side_panel::Side;
    let alt_only = key.modifiers.contains(KeyModifiers::ALT)
        && !key.modifiers.contains(KeyModifiers::CONTROL)
        && !key.modifiers.contains(KeyModifiers::SHIFT);
    if !alt_only {
        return false;
    }
    let side = match key.code {
        KeyCode::Left => Side::Left,
        KeyCode::Right => Side::Right,
        _ => return false,
    };
    if app.focus_side(side) {
        app.close_menu();
    }
    true
}

/// Keys while a symbol list is focused.
/// `true` when the list consumed the key. On Idun, a typed character that is
/// not a list command closes the list and returns `false` so the editor arm
/// inserts it.
fn handle_panel_key(key: &crossterm::event::KeyEvent, app: &mut App) -> bool {
    use crate::ui::side_panel::Side;
    let Some(side) = app.panel_focus else {
        return false;
    };
    if app.idun
        && matches!(
            key.code,
            KeyCode::Left | KeyCode::Right | KeyCode::Char('[') | KeyCode::Char(']')
        )
    {
        return true;
    }
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => {
            app.nudge_focused_list(-1);
            true
        }
        KeyCode::Down | KeyCode::Char('j') => {
            app.nudge_focused_list(1);
            true
        }
        KeyCode::Enter => {
            app.activate_focused_list();
            if app.idun && app.panel_focus.is_none() {
                app.close_side(side);
            }
            true
        }
        KeyCode::Esc => {
            if app.idun {
                app.select_latched = false;
                app.close_side(side);
            } else {
                app.panel_focus = None;
            }
            true
        }
        KeyCode::Char('x') => {
            app.close_side(side);
            true
        }
        KeyCode::Char('[') => {
            app.resize_focused_panel(-1);
            true
        }
        KeyCode::Char(']') => {
            app.resize_focused_panel(1);
            true
        }
        KeyCode::Left => {
            app.move_panel(side, Side::Left);
            true
        }
        KeyCode::Right => {
            app.move_panel(side, Side::Right);
            true
        }
        KeyCode::Char('r' | 'n' | 'c' | 'm' | 'd') | KeyCode::Delete
            if app.kind_on(side) == Some(crate::ui::side_panel::PanelKind::Project) =>
        {
            use crate::ui::popups::project_item::ProjectOp;
            match key.code {
                KeyCode::Char('r') => app.reload_project_tree(),
                KeyCode::Char('n') => app.start_project_op(ProjectOp::NewFolder),
                KeyCode::Char('c') => app.start_project_op(ProjectOp::Copy),
                KeyCode::Char('m') => app.start_project_op(ProjectOp::Move),
                _ => app.start_project_op(ProjectOp::Delete),
            }
            true
        }
        KeyCode::Char(_)
            if app.idun
                && !key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::ALT) =>
        {
            app.close_side(side);
            false
        }
        _ => true,
    }
}

fn panel_click(app: &mut App, x: u16, y: u16) -> bool {
    use crate::ui::side_panel::{hit_test, panel_geom, point_in, PanelHit, Side};
    for side in [Side::Left, Side::Right] {
        let rect = match side {
            Side::Left => app.left_panel_area.get(),
            Side::Right => app.right_panel_area.get(),
        };
        if !point_in(rect, x, y) {
            continue;
        }
        let geom = panel_geom(rect, side, app.idun);
        match hit_test(geom, x, y) {
            PanelHit::Move => app.move_panel(side, side.other()),
            PanelHit::Close => app.close_side(side),
            PanelHit::Resize => {
                app.panel_resize_drag = Some(side);
                app.panel_scrollbar_drag = None;
                app.mouse_drag_active = false;
                app.scrollbar_drag_active = false;
                app.hscrollbar_drag_active = false;
            }
            PanelHit::Header => {
                app.focus_side(side);
            }
            PanelHit::Row(row) => app.activate_visible_row(side, row),
            PanelHit::Scrollbar => {
                app.panel_scrollbar_drag = Some(side);
                app.mouse_drag_active = false;
                app.scrollbar_drag_active = false;
                app.hscrollbar_drag_active = false;
                app.scroll_panel_to_row(side, y);
            }
            PanelHit::Miss => {}
        }
        return true;
    }
    false
}

fn render_side_panel(
    f: &mut Frame,
    app: &mut App,
    rect: Rect,
    side: crate::ui::side_panel::Side,
    kind: crate::ui::side_panel::PanelKind,
) {
    if kind == crate::ui::side_panel::PanelKind::Project {
        let viewport = crate::ui::side_panel::panel_geom(rect, side, app.idun)
            .list
            .height as usize;
        let rows = app.project_flat_rows();
        let len = rows.len();
        if len == 0 {
            app.project_nav.selected = 0;
        } else if app.project_nav.selected >= len {
            app.project_nav.selected = len - 1;
        }
        crate::ui::side_panel::settle(&mut app.project_nav, len, viewport);
        let title = app
            .project_root
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "/".to_string());
        let nav = app.project_nav;
        let message = app.list_message(kind);
        let theme = app.current_theme().clone();
        crate::ui::project_panel::render_project(
            f,
            rect,
            crate::ui::project_panel::ProjectView {
                side,
                title: &title,
                rows: &rows,
                nav,
                message,
                focused: app.panel_focus == Some(side),
            },
            &theme,
        );
        return;
    }
    let viewport = crate::ui::side_panel::panel_geom(rect, side, app.idun)
        .list
        .height as usize;
    app.sync_open_list(kind, viewport);
    let rows = app.list_rows(kind);
    let nav = match kind {
        crate::ui::side_panel::PanelKind::Functions => app.function_nav,
        crate::ui::side_panel::PanelKind::Variables => app.variable_nav,
        crate::ui::side_panel::PanelKind::Project => app.project_nav,
    };
    let message = app.list_message(kind);
    let theme = app.current_theme().clone();
    crate::ui::side_panel::render(
        f,
        rect,
        crate::ui::side_panel::PanelView {
            side,
            kind,
            rows: &rows,
            nav,
            message,
            focused: app.panel_focus == Some(side),
        },
        &theme,
    );
}

fn idun_popup_open(app: &App) -> bool {
    app.popup_focus().is_some() || app.show_help || app.show_confirm || app.show_reload
}

fn idun_open_panel(
    app: &App,
) -> Option<(
    crate::ui::side_panel::Side,
    crate::ui::side_panel::PanelKind,
)> {
    use crate::ui::side_panel::Side;
    if let Some(side) = app.panel_focus {
        if let Some(kind) = app.kind_on(side) {
            return Some((side, kind));
        }
    }
    if let Some(kind) = app.left_panel {
        return Some((Side::Left, kind));
    }
    app.right_panel.map(|kind| (Side::Right, kind))
}

fn ui(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.frame_width.set(area.width);
    app.frame_height.set(area.height);
    if app.idun && !idun_popup_open(app) {
        if let Some((side, kind)) = idun_open_panel(app) {
            app.panel_focus = Some(side);
            let full = area;
            match side {
                crate::ui::side_panel::Side::Left => {
                    app.left_panel_area.set(full);
                    app.right_panel_area.set(Rect::default());
                }
                crate::ui::side_panel::Side::Right => {
                    app.right_panel_area.set(full);
                    app.left_panel_area.set(Rect::default());
                }
            }
            render_side_panel(f, app, full, side, kind);
            return;
        }
    }
    let chunks = crate::ui::layout::main_layout(area);

    let fitted = crate::ui::side_panel::fit_panels(
        app.left_panel,
        app.right_panel,
        chunks[1].width,
        crate::ui::side_panel::PanelWidths::minimum(),
    );
    if fitted.left != app.left_panel || fitted.right != app.right_panel {
        if let Some(notice) = fitted.notice {
            app.format_status = Some(notice.to_string());
        }
        app.left_panel = fitted.left;
        app.right_panel = fitted.right;
        let focus_closed = match app.panel_focus {
            Some(crate::ui::side_panel::Side::Left) => app.left_panel.is_none(),
            Some(crate::ui::side_panel::Side::Right) => app.right_panel.is_none(),
            None => false,
        };
        if focus_closed {
            app.panel_focus = None;
        }
    }
    let (left_cols, right_cols) = crate::ui::side_panel::painted_widths(
        app.left_panel,
        app.right_panel,
        app.panel_widths,
        chunks[1].width,
    );
    let find_rows = bottom_bar_rows(app);
    let sides =
        crate::ui::side_panel::split_editor_band(chunks[1], left_cols, right_cols, find_rows);

    // Find is already excluded from `sides.editor`. Text width then drops the
    // gutter and the vertical bar. Panel columns are not part of that rect.
    let vis_h = (sides.editor.height as usize).max(1);
    let content_w = (sides.editor.width as usize)
        .saturating_sub(app.gutter_width() + 1)
        .max(1);
    // `vis_h` here is the full editor content+vbar height (find bar already
    // subtracted). Reserve one row for the h-bar when wrap is off and the
    // longest line exceeds the text width, then sync viewport to the shrunk
    // height so wrap math / cache / paint agree.
    let wrap = app.config.word_wrap;
    let max_w = {
        let b = app.active_buffer_mut();
        b.refresh_max_line_width();
        b.max_line_width
    };
    let show_hbar = crate::ui::scrollbar::needs_horizontal_scrollbar(wrap, max_w, content_w, vis_h);
    app.editor_hscrollbar_visible.set(show_hbar);
    let vis_h = if show_hbar {
        vis_h.saturating_sub(1).max(1)
    } else {
        vis_h
    };
    app.editor_origin_x.set(sides.editor.x);
    app.left_panel_area.set(sides.left.unwrap_or_default());
    app.right_panel_area.set(sides.right.unwrap_or_default());
    app.apply_editor_viewport(vis_h, content_w);

    app.clamp_tab_strip(chunks[0].width as usize);
    crate::ui::header::render(f, chunks[0], app);

    if let (Some(rect), Some(kind)) = (sides.left, app.left_panel) {
        render_side_panel(f, app, rect, crate::ui::side_panel::Side::Left, kind);
    }
    crate::ui::editor::render(f, sides.editor, app);
    if let (Some(rect), Some(kind)) = (sides.right, app.right_panel) {
        render_side_panel(f, app, rect, crate::ui::side_panel::Side::Right, kind);
    }
    if let Some(find_area) = sides.find {
        if let Some(fs) = &app.find_state {
            crate::ui::find::render_bar(f, find_area, fs, app.current_theme(), app.idun);
        } else if let Some(gs) = &app.goto_state {
            crate::ui::goto::render_bar(
                f,
                find_area,
                gs,
                app.current_theme(),
                app.idun,
                app.goto_go_hover,
            );
        }
    }
    crate::ui::status::render(f, chunks[2], app);

    if app.show_help {
        popups::help::render(
            f,
            area,
            app.current_theme(),
            app.help_tab,
            app.help_content_scroll,
            app.idun,
        );
    }
    if app.show_word_count {
        popups::word_count::render(
            f,
            area,
            app.current_theme(),
            &app.info_popup_title,
            &app.word_count_text,
            app.idun,
        );
    }

    if app.show_configure {
        popups::configure::render(f, area, app.current_theme(), app);
    }

    if app.show_idun_colors {
        popups::idun_colors::render(f, area, app);
    }

    if app.spelling.is_some() {
        popups::spelling::render(f, area, app.current_theme(), app);
    }

    if app.dictionary.is_some() {
        popups::dictionary::render(f, area, app.current_theme(), app);
    }

    if app.show_themes {
        popups::themes::render(f, area, app.current_theme(), app);
    }

    if app.basic_tool.is_some() {
        let theme = app.current_theme().clone();
        let hover = app.basic_tool_button_hover;
        let idun = app.idun;
        if let Some(state) = app.basic_tool.as_ref() {
            popups::basic_tool::render(f, area, &theme, state, hover, idun);
        }
    }

    if app.show_file_dialog {
        popups::file_dialog::render(
            f,
            area,
            app.current_theme(),
            app.file_dialog_is_save,
            &app.file_path_input,
            &app.file_dialog_message,
            app,
        );
    }

    // Browser renders on top of the file dialog when open.
    if app.show_file_browser {
        popups::file_browser::render(f, area, app.current_theme(), app);
    }

    if let Some(state) = app.project_picker.as_ref() {
        let theme = app.current_theme().clone();
        popups::project_folder::render(f, area, &theme, state, app.idun);
    }

    if let Some(ref menu) = app.active_menu {
        crate::ui::header::render_dropdown(
            f,
            menu,
            area,
            app.current_theme(),
            app.menu_selected,
            app.idun,
            active_is_basic(app),
        );
    }

    if let Some(state) = &app.project_item {
        popups::project_item::render(f, area, app.current_theme(), state, app.idun);
    }

    if let Some(prompt) = &app.update_prompt {
        popups::update::render(f, area, app.current_theme(), prompt, app.idun);
    }

    if app.show_reload {
        popups::reload::render(f, area, app.current_theme(), app);
    }

    // Quit confirm always paints last so it stacks above every other popup.
    if app.show_confirm {
        popups::confirm::render_confirm(f, area, app.current_theme(), &app.confirm_message, app);
    }
}

#[cfg(test)]
mod cursor_blink_tests {
    use super::*;
    use crossterm::event::{
        Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
        MouseEventKind,
    };
    use std::time::{Duration, Instant};

    fn moved(column: u16, row: u16) -> Event {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Moved,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    }

    fn left_down(column: u16, row: u16) -> Event {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    }

    fn key_char(c: char) -> Event {
        Event::Key(KeyEvent {
            code: KeyCode::Char(c),
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: crossterm::event::KeyEventState::NONE,
        })
    }

    #[test]
    fn timeout_redraws_for_edge_and_spell_only() {
        let idle = plan_timeout(TimeoutWake {
            blink_due: false,
            dragging_edge: false,
            spell_due: false,
            disk_due: false,
        });
        assert_eq!(
            idle,
            WakePlan {
                check_disk: false,
                toggle_cursor: false,
                redraw: false,
            }
        );
        let disk = plan_timeout(TimeoutWake {
            blink_due: false,
            dragging_edge: false,
            spell_due: false,
            disk_due: true,
        });
        assert!(disk.check_disk);
        assert!(!disk.redraw);
        assert!(!disk.toggle_cursor);
        let blink = plan_timeout(TimeoutWake {
            blink_due: true,
            dragging_edge: false,
            spell_due: false,
            disk_due: false,
        });
        assert!(blink.toggle_cursor);
        assert!(!blink.redraw);
        let edge = plan_timeout(TimeoutWake {
            blink_due: true,
            dragging_edge: true,
            spell_due: false,
            disk_due: true,
        });
        assert!(edge.redraw && edge.check_disk && edge.toggle_cursor);
        let spell = plan_timeout(TimeoutWake {
            blink_due: false,
            dragging_edge: false,
            spell_due: true,
            disk_due: false,
        });
        assert!(spell.redraw);
        assert!(!spell.check_disk);
    }

    #[test]
    fn blink_timeout_is_remaining_interval() {
        let last = Instant::now() - Duration::from_millis(100);
        let t = next_blink_timeout(last, Duration::from_millis(533), true);
        assert!(t <= Duration::from_millis(433));
        assert!(t > Duration::from_millis(300));
    }

    #[test]
    fn blink_timeout_is_zero_when_due() {
        let last = Instant::now() - Duration::from_millis(800);
        assert_eq!(
            next_blink_timeout(last, Duration::from_millis(533), true),
            Duration::ZERO
        );
        assert!(blink_is_due(last, Duration::from_millis(533), true));
    }

    #[test]
    fn blink_timeout_is_long_when_cursor_hidden() {
        let t = next_blink_timeout(Instant::now(), Duration::from_millis(533), false);
        assert!(t >= Duration::from_secs(60));
        assert!(!blink_is_due(
            Instant::now(),
            Duration::from_millis(533),
            false
        ));
    }

    fn empty_hover() -> HoverVisual {
        HoverVisual::default()
    }

    #[test]
    fn idle_mouse_moves_do_not_need_redraw() {
        let events = vec![moved(10, 10), moved(11, 10), moved(12, 11)];
        assert!(!batch_needs_redraw(
            &events,
            0,
            empty_hover(),
            empty_hover()
        ));
    }

    #[test]
    fn mouse_move_needs_redraw_when_hover_changes() {
        let before = HoverVisual {
            configure_button_hover: None,
            ..HoverVisual::default()
        };
        let after = HoverVisual {
            configure_button_hover: Some(1),
            ..HoverVisual::default()
        };
        assert!(batch_needs_redraw(&[moved(4, 20)], 0, before, after));
    }

    #[test]
    fn mouse_move_needs_redraw_when_menu_selection_changes() {
        let before = HoverVisual {
            menu_selected: 0,
            ..HoverVisual::default()
        };
        let after = HoverVisual {
            menu_selected: 2,
            ..HoverVisual::default()
        };
        assert!(batch_needs_redraw(&[moved(4, 20)], 0, before, after));
    }

    #[test]
    fn click_or_key_or_wheel_always_needs_redraw() {
        assert!(batch_needs_redraw(
            &[left_down(8, 8)],
            0,
            empty_hover(),
            empty_hover()
        ));
        assert!(batch_needs_redraw(
            &[key_char('a')],
            0,
            empty_hover(),
            empty_hover()
        ));
        assert!(batch_needs_redraw(&[], 3, empty_hover(), empty_hover()));
    }

    #[test]
    fn resize_needs_redraw() {
        assert!(batch_needs_redraw(
            &[Event::Resize(80, 24)],
            0,
            empty_hover(),
            empty_hover()
        ));
    }
}

#[cfg(test)]
mod plus_button_hit_test_tests {
    use super::*;

    /// The `[+]` new-tab button's hit region must track the packed tab-strip
    /// layout. n=1..=3 still fit on width 80; n=4 overflows and `[+]` sits
    /// after `[>]` rather than past the last packed tab.
    #[test]
    fn plus_button_stays_aligned_as_tabs_accumulate() {
        for n in 1..=4usize {
            // App::new starts with one placeholder buffer; add tabs to reach N.
            let mut app = App::new(&[], false);
            while app.buffers.len() < n {
                app.new_tab();
            }
            assert_eq!(app.buffers.len(), n, "setup: expected {n} buffers");

            app.clamp_tab_strip(80);
            let names = app.tab_names();
            let layout = crate::ui::header::layout_tab_strip(&names, 80, app.tab_scroll);
            let click_x = layout.plus_x + 1;

            let before = app.buffers.len();
            handle_header_click(click_x, &mut app);
            assert_eq!(
                app.buffers.len(),
                before + 1,
                "with {n} tab(s), a click at column {click_x} (middle of [+]) must create a new tab"
            );
        }
    }

    #[test]
    fn plus_stays_clickable_when_tabs_overflow() {
        let mut app = App::new(&[], false);
        while app.buffers.len() < 8 {
            app.new_tab();
        }
        app.clamp_tab_strip(80);
        let names = app.tab_names();
        let layout = crate::ui::header::layout_tab_strip(&names, 80, app.tab_scroll);
        let before = app.buffers.len();
        handle_header_click(layout.plus_x + 1, &mut app);
        assert_eq!(app.buffers.len(), before + 1);
    }

    #[test]
    fn plus_last_cell_stays_clickable_when_tabs_overflow() {
        let mut app = App::new(&[], false);
        while app.buffers.len() < 8 {
            app.new_tab();
        }
        app.clamp_tab_strip(80);
        let names = app.tab_names();
        let layout = crate::ui::header::layout_tab_strip(&names, 80, app.tab_scroll);
        let before = app.buffers.len();
        handle_header_click(layout.plus_x + crate::ui::header::PLUS_COLS - 1, &mut app);
        assert_eq!(app.buffers.len(), before + 1);
    }

    #[test]
    fn header_last_col_is_not_the_editor_scrollbar() {
        let app = App::new(&[], false);
        // 80 columns, line numbers on: text is 73 wide and the bar is column 79.
        app.editor_visible_width.set(73);
        assert!(!is_editor_vscrollbar_col(&app, 79, 0));
        assert!(is_editor_vscrollbar_col(&app, 79, 1));
    }

    #[test]
    fn click_right_arrow_advances_tab_scroll() {
        let mut app = App::new(&[], false);
        while app.buffers.len() < 8 {
            app.new_tab();
        }
        app.active = 0;
        app.clamp_tab_strip(80);
        app.tab_scroll = 0;
        app.clamp_tab_strip(80);
        let names = app.tab_names();
        let layout = crate::ui::header::layout_tab_strip(&names, 80, app.tab_scroll);
        let start = app.tab_scroll;
        handle_header_click(layout.right_arrow_x.expect("overflow"), &mut app);
        assert!(app.tab_scroll > start);
    }

    #[test]
    fn click_visible_tab_activates_it() {
        let mut app = App::new(&[], false);
        app.new_tab();
        app.clamp_tab_strip(80);
        let names = app.tab_names();
        let layout = crate::ui::header::layout_tab_strip(&names, 80, app.tab_scroll);
        let tab1 = layout.tabs.iter().find(|t| t.index == 1).unwrap();
        handle_header_click(tab1.x + 1, &mut app);
        assert_eq!(app.active, 1);
    }

    #[test]
    fn middle_click_on_non_active_tab_closes_it_and_shifts_active() {
        let mut app = App::new(&[], false);
        app.new_tab();
        app.new_tab();
        assert_eq!(app.buffers.len(), 3);
        // active is 2; middle-click tab index 1 (which sits before the active one).
        app.clamp_tab_strip(80);
        let names = app.tab_names();
        let layout = crate::ui::header::layout_tab_strip(&names, 80, app.tab_scroll);
        let tab1 = layout.tabs.iter().find(|t| t.index == 1).unwrap();
        let before = app.buffers.len();
        handle_mouse(
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Middle),
                column: (tab1.x + 1) as u16,
                row: crate::ui::layout::HEADER_ROWS,
                modifiers: KeyModifiers::NONE,
            },
            &mut app,
        );
        assert_eq!(app.buffers.len(), before - 1);
        assert_eq!(app.active, 1);
    }

    #[test]
    fn middle_click_does_not_activate_the_tab() {
        let mut app = App::new(&[], false);
        app.new_tab();
        app.new_tab();
        assert_eq!(app.buffers.len(), 3);
        // Force active to the first tab so the clicked tab is definitely not
        // active (a left-click would have switched to it).
        app.active = 0;
        app.clamp_tab_strip(80);
        let names = app.tab_names();
        let layout = crate::ui::header::layout_tab_strip(&names, 80, app.tab_scroll);
        let last = layout.tabs.iter().max_by_key(|t| t.index).unwrap();
        let active_before = app.active;
        handle_mouse(
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Middle),
                column: (last.x + 1) as u16,
                row: crate::ui::layout::HEADER_ROWS,
                modifiers: KeyModifiers::NONE,
            },
            &mut app,
        );
        // Middle-click only closes; it must not switch the active tab to the
        // clicked one (unlike a left-click).
        assert_eq!(app.active, active_before);
        assert_eq!(app.buffers.len(), 2);
    }
}

#[cfg(test)]
mod popup_focus_key_tests {
    use super::*;
    use crate::app::PopupFocus;
    use crossterm::event::KeyCode;

    #[test]
    fn ctrl_q_allowed_when_configure_is_open() {
        let mut app = App::new(&[], false);
        app.open_configure();
        assert!(matches!(
            popup_ctrl_action(KeyCode::Char('q'), &app),
            Some(PopupCtrl::Quit)
        ));
        assert!(popup_ctrl_action(KeyCode::Char('o'), &app).is_none());
        assert!(popup_ctrl_action(KeyCode::Char('f'), &app).is_none());
        assert!(popup_ctrl_action(KeyCode::Char('n'), &app).is_none());
        assert!(popup_ctrl_action(KeyCode::Char('w'), &app).is_none());
    }

    #[test]
    fn ctrl_h_allowed_only_in_file_browser() {
        let mut app = App::new(&[], false);
        app.open_configure();
        assert!(popup_ctrl_action(KeyCode::Char('h'), &app).is_none());
        app.close_configure();
        app.show_file_dialog(false);
        app.open_file_browser();
        assert!(matches!(
            popup_ctrl_action(KeyCode::Char('h'), &app),
            Some(PopupCtrl::BrowserToggleHidden)
        ));
        assert_eq!(app.popup_focus(), Some(PopupFocus::FileBrowser));
    }

    fn confirm_quit_app() -> App {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("unsaved");
        app.request_quit();
        assert!(app.show_confirm);
        assert_eq!(app.confirm_action.as_deref(), Some("quit"));
        app
    }

    #[test]
    fn handle_confirm_enter_on_quit_sets_should_quit_and_returns_false() {
        let mut app = confirm_quit_app();
        assert_eq!(app.confirm_selected, 0);
        let leave_run_app = handle_confirm_key(KeyCode::Enter, &mut app);
        assert!(app.should_quit);
        assert!(!leave_run_app);
    }

    #[test]
    fn handle_confirm_y_on_quit_sets_should_quit_and_returns_true() {
        let mut app = confirm_quit_app();
        let leave_run_app = handle_confirm_key(KeyCode::Char('y'), &mut app);
        assert!(app.should_quit);
        assert!(leave_run_app);
    }

    #[test]
    fn handle_confirm_n_on_quit_cancels() {
        let mut app = confirm_quit_app();
        let leave_run_app = handle_confirm_key(KeyCode::Char('n'), &mut app);
        assert!(!app.should_quit);
        assert!(!app.show_confirm);
        assert!(!leave_run_app);
    }

    #[test]
    fn handle_help_f1_and_esc_close_help() {
        let mut app = App::new(&[], false);
        app.open_help();
        assert!(app.show_help);
        handle_help_key(KeyCode::F(1), &mut app);
        assert!(!app.show_help);

        app.open_help();
        assert!(app.show_help);
        handle_help_key(KeyCode::Esc, &mut app);
        assert!(!app.show_help);
    }

    #[test]
    fn handle_help_tab_resets_scroll() {
        let mut app = App::new(&[], false);
        app.open_help();
        app.help_content_scroll.0 = 40;
        handle_help_key(KeyCode::Tab, &mut app);
        assert_eq!(app.help_content_scroll.0, 0);
        assert_eq!(app.help_tab, popups::help::HelpTab::Languages);
    }

    #[test]
    fn handle_help_down_increases_scroll_on_shortcuts() {
        let mut app = App::new(&[], false);
        app.open_help();
        handle_help_key(KeyCode::Down, &mut app);
        assert!(app.help_content_scroll.0 >= 1);
    }

    #[test]
    fn handle_file_browser_scrollbar_click_selects_without_entering() {
        use crate::ui::popups::file_browser::BrowserEntry;
        use std::path::PathBuf;

        let mut app = App::new(&[], false);
        app.show_file_dialog(false);
        app.open_file_browser();
        let cwd = app.browser_cwd.clone();
        app.browser_entries = (0..80)
            .map(|i| BrowserEntry {
                name: format!("f{i}"),
                is_dir: false,
                path: PathBuf::from(format!("/tmp/f{i}")),
            })
            .collect();
        app.browser_selected = 0;
        let popup = popups::file_browser::file_browser_rect(term_area(), app.idun);
        let sb = popups::file_browser::list_scrollbar_rect(popup, false);
        assert!(popups::file_browser::list_overflow_bar(
            app.browser_entries.len(),
            0,
            popup,
            false
        )
        .overflowing());
        handle_file_browser_click(sb.x as usize, sb.y as usize + 4, &mut app);
        assert_eq!(
            app.browser_cwd, cwd,
            "scrollbar click must not enter a file"
        );
        assert!(
            app.show_file_browser,
            "scrollbar click must not close the browser"
        );
        assert_eq!(app.popup_scrollbar_drag, Some(PopupFocus::FileBrowser));
    }

    #[test]
    fn browser_scrollbar_position_maps_consistently() {
        use crate::ui::popups::file_browser::BrowserEntry;
        use std::path::PathBuf;

        let mut app = App::new(&[], false);
        app.show_file_dialog(false);
        app.open_file_browser();
        // 100 files, viewport ~15 rows
        app.browser_entries = (0..100)
            .map(|i| BrowserEntry {
                name: format!("f{i}"),
                is_dir: false,
                path: PathBuf::from(format!("/tmp/f{i}")),
            })
            .collect();
        app.browser_selected = 0;
        let popup = popups::file_browser::file_browser_rect(term_area(), app.idun);
        let sb = popups::file_browser::list_scrollbar_rect(popup, false);
        let total = app.browser_entries.len();

        // Test that dragging to the top of the scrollbar selects an early file
        handle_file_browser_click(sb.x as usize, sb.y as usize + 1, &mut app);
        let top_sel = app.browser_selected;
        assert!(
            top_sel < total / 4,
            "top of scrollbar should select early file"
        );

        // Test that dragging to the middle of the scrollbar selects a middle file
        let mid_y = sb.y + sb.height / 2;
        handle_file_browser_click(sb.x as usize, mid_y as usize, &mut app);
        let mid_sel = app.browser_selected;
        assert!(
            mid_sel > total / 4 && mid_sel < (total * 3) / 4,
            "middle of scrollbar should select middle file"
        );

        // Test that dragging to the bottom of the scrollbar selects a late file
        let bottom_y = sb.y + sb.height - 2;
        handle_file_browser_click(sb.x as usize, bottom_y as usize, &mut app);
        let bottom_sel = app.browser_selected;
        assert!(
            bottom_sel > (total * 3) / 4,
            "bottom of scrollbar should select late file"
        );

        // Verify the mapping is monotonic (top < middle < bottom)
        assert!(
            top_sel < mid_sel && mid_sel < bottom_sel,
            "scrollbar mapping should be monotonic: top ({}) < middle ({}) < bottom ({})",
            top_sel,
            mid_sel,
            bottom_sel
        );
    }

    #[test]
    fn handle_help_tab_click_resets_scroll() {
        let mut app = App::new(&[], false);
        app.open_help();
        app.help_content_scroll.0 = 40;
        let popup = popups::help::help_rect(term_area(), app.idun);
        // "2 Languages" is popup-local x 17..28 on the tab row (popup.y + 1).
        handle_help_click((popup.x + 18) as usize, (popup.y + 1) as usize, &mut app);
        assert_eq!(app.help_tab, popups::help::HelpTab::Languages);
        assert_eq!(app.help_content_scroll.0, 0);
    }

    #[test]
    fn handle_file_dialog_tab_cycles_footer_buttons() {
        let mut app = App::new(&[], false);
        app.show_file_dialog(false);
        assert_eq!(app.file_dialog_selected, 0);

        handle_file_dialog_key(KeyCode::Tab, &mut app);
        assert_eq!(app.file_dialog_selected, 1);
        handle_file_dialog_key(KeyCode::Tab, &mut app);
        assert_eq!(app.file_dialog_selected, 2);
        handle_file_dialog_key(KeyCode::Tab, &mut app);
        assert_eq!(app.file_dialog_selected, 0);

        handle_file_dialog_key(KeyCode::BackTab, &mut app);
        assert_eq!(app.file_dialog_selected, 2);
        handle_file_dialog_key(KeyCode::Left, &mut app);
        assert_eq!(app.file_dialog_selected, 1);
        handle_file_dialog_key(KeyCode::Right, &mut app);
        assert_eq!(app.file_dialog_selected, 2);
    }

    #[test]
    fn handle_file_browser_tab_from_list_focuses_first_button() {
        let mut app = App::new(&[], false);
        app.show_file_dialog(false);
        app.open_file_browser();
        app.browser_button_selected = popups::file_browser::FOCUS_LIST;
        handle_file_browser_key(KeyCode::Tab, &mut app);
        assert_eq!(app.browser_button_selected, 0);
    }

    #[test]
    fn handle_file_browser_tab_from_list_in_save_focuses_name_field() {
        let mut app = App::new(&[], false);
        app.show_file_dialog(true);
        app.open_file_browser();
        app.browser_button_selected = popups::file_browser::FOCUS_LIST;
        handle_file_browser_key(KeyCode::Tab, &mut app);
        assert_eq!(
            app.browser_button_selected,
            popups::file_browser::FOCUS_FILENAME
        );
        // Clear the pre-filled filename and type a new one
        app.browser_filename.clear();
        handle_file_browser_key(KeyCode::Char('n'), &mut app);
        handle_file_browser_key(KeyCode::Char('o'), &mut app);
        handle_file_browser_key(KeyCode::Char('t'), &mut app);
        handle_file_browser_key(KeyCode::Char('e'), &mut app);
        assert_eq!(app.browser_filename, "note");
    }

    fn recent_temp_file(tag: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "rust-edit-recent-key-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::write(&p, tag).unwrap();
        p
    }

    #[test]
    fn handle_file_browser_delete_removes_selected_recent() {
        let mut app = App::new(&[], false);
        app.show_file_dialog(false);
        app.open_file_browser();
        app.browser_mode = popups::file_browser::BrowserMode::Recent;
        app.browser_button_selected = popups::file_browser::FOCUS_LIST;
        let a = recent_temp_file("del-a");
        let b = recent_temp_file("del-b");
        app.config.recent_files = vec![
            a.to_string_lossy().into_owned(),
            b.to_string_lossy().into_owned(),
        ];
        app.refresh_recent();
        app.browser_selected = 0;
        handle_file_browser_key(KeyCode::Delete, &mut app);
        assert_eq!(
            app.config.recent_files,
            vec![b.to_string_lossy().into_owned()]
        );
        assert!(app.show_file_browser);
    }

    #[test]
    fn handle_file_browser_backspace_removes_recent_when_list_focused() {
        let mut app = App::new(&[], false);
        app.show_file_dialog(false);
        app.open_file_browser();
        app.browser_mode = popups::file_browser::BrowserMode::Recent;
        app.browser_button_selected = popups::file_browser::FOCUS_LIST;
        let a = recent_temp_file("bs-a");
        app.config.recent_files = vec![a.to_string_lossy().into_owned()];
        app.refresh_recent();
        handle_file_browser_key(KeyCode::Backspace, &mut app);
        assert!(app.config.recent_files.is_empty());
    }

    #[test]
    fn handle_file_browser_backspace_still_goes_up_in_dir_mode() {
        let mut app = App::new(&[], false);
        app.show_file_dialog(false);
        app.open_file_browser();
        app.browser_mode = popups::file_browser::BrowserMode::Dir;
        app.browser_cwd = std::path::PathBuf::from("/tmp/outdir");
        handle_file_browser_key(KeyCode::Backspace, &mut app);
        assert_eq!(app.browser_cwd, std::path::PathBuf::from("/tmp"));
    }

    #[test]
    fn handle_file_browser_delete_ignored_when_footer_focused() {
        let mut app = App::new(&[], false);
        app.show_file_dialog(false);
        app.open_file_browser();
        app.browser_mode = popups::file_browser::BrowserMode::Recent;
        app.browser_button_selected = 1; // mode toggle
        let a = recent_temp_file("footer-del");
        app.config.recent_files = vec![a.to_string_lossy().into_owned()];
        app.refresh_recent();
        handle_file_browser_key(KeyCode::Delete, &mut app);
        assert_eq!(app.config.recent_files.len(), 1);
    }

    #[test]
    fn handle_file_browser_click_on_recent_x_removes_without_opening() {
        let mut app = App::new(&[], false);
        app.show_file_dialog(false);
        app.open_file_browser();
        app.browser_mode = popups::file_browser::BrowserMode::Recent;
        let a = recent_temp_file("click-a");
        let b = recent_temp_file("click-b");
        app.config.recent_files = vec![
            a.to_string_lossy().into_owned(),
            b.to_string_lossy().into_owned(),
        ];
        app.refresh_recent();

        let popup = popups::file_browser::file_browser_rect(term_area(), app.idun);
        let (x0, _) = popups::file_browser::recent_clear_x_range(popup);
        let (list_y, _) = popups::file_browser::list_area(popup, false);
        handle_file_browser_click(x0 as usize, list_y, &mut app);
        assert_eq!(
            app.config.recent_files,
            vec![b.to_string_lossy().into_owned()]
        );
        assert!(app.show_file_browser, "clear must not confirm/open");
        assert!(app.show_file_dialog);
    }

    #[test]
    fn handle_themes_key_edit_mode_types_list_shortcuts_into_name() {
        use popups::themes::{EditFocus, ThemesMode};

        let mut app = App::new(&[], false);
        app.open_themes();
        assert_eq!(app.themes_mode, ThemesMode::List);

        // List-mode `e` still enters Edit.
        handle_themes_key(KeyCode::Char('e'), &mut app);
        assert_eq!(app.themes_mode, ThemesMode::Edit);
        let edit = app.themes_edit.as_ref().expect("edit state after list e");
        assert_eq!(edit.focus, EditFocus::Name);
        let start_name = edit.name.clone();

        handle_themes_key(KeyCode::Char('e'), &mut app);
        handle_themes_key(KeyCode::Char('n'), &mut app);
        handle_themes_key(KeyCode::Char('d'), &mut app);

        assert_eq!(
            app.themes_mode,
            ThemesMode::Edit,
            "e/n/d must not restart/new/delete while editing"
        );
        let edit = app.themes_edit.as_ref().expect("edit state after typing");
        assert_eq!(edit.focus, EditFocus::Name);
        assert_eq!(edit.name, format!("{start_name}end"));
    }

    #[test]
    fn handle_themes_edit_scrollbar_click_scrolls_without_changing_role() {
        use popups::themes::ThemesMode;

        let mut app = App::new(&[], false);
        app.open_themes();
        handle_themes_key(KeyCode::Char('e'), &mut app);
        assert_eq!(app.themes_mode, ThemesMode::Edit);
        let selected_before = app.themes_edit.as_ref().expect("edit state").role_selected;
        let popup = popups::themes::edit_rect(term_area());
        let sb = popups::themes::roles_scrollbar_rect(popup);
        let bar = popups::themes::roles_overflow_bar(0);
        assert!(bar.overflowing());
        let mut skip = false;
        themes_popup_handle_click(&mut app, (sb.x as usize, sb.y as usize + 4), &mut skip);
        assert!(skip, "themes click swallows editor input");
        let edit = app.themes_edit.as_ref().expect("edit still open");
        assert_eq!(
            edit.role_selected, selected_before,
            "scrollbar click must not change the selected role"
        );
        assert_eq!(app.popup_scrollbar_drag, Some(PopupFocus::Themes));
        assert!(
            edit.role_scroll > 0,
            "mid-track click should advance role_scroll, got {}",
            edit.role_scroll
        );
    }

    #[test]
    fn handle_themes_edit_role_label_click_still_selects() {
        let mut app = App::new(&[], false);
        app.open_themes();
        handle_themes_key(KeyCode::Char('e'), &mut app);
        let popup = popups::themes::edit_rect(term_area());
        let list = popups::themes::roles_list_area(popup, true);
        let mut skip = false;
        // Second visible row → role index 1 (header_fg) at scroll 0.
        themes_popup_handle_click(&mut app, (list.x as usize, list.y as usize + 1), &mut skip);
        let edit = app.themes_edit.as_ref().expect("edit still open");
        assert_eq!(edit.role_selected, 1);
        assert_eq!(edit.focus, popups::themes::EditFocus::Role);
        assert_eq!(app.popup_scrollbar_drag, None);
    }

    #[test]
    fn leaving_themes_edit_clears_popup_scrollbar_drag() {
        use popups::themes::ThemesMode;

        let mut app = App::new(&[], false);
        app.open_themes();
        handle_themes_key(KeyCode::Char('e'), &mut app);
        let popup = popups::themes::edit_rect(term_area());
        let sb = popups::themes::roles_scrollbar_rect(popup);
        let mut skip = false;
        themes_popup_handle_click(&mut app, (sb.x as usize, sb.y as usize), &mut skip);
        assert_eq!(app.popup_scrollbar_drag, Some(PopupFocus::Themes));

        handle_themes_key(KeyCode::Esc, &mut app);
        assert_eq!(app.themes_mode, ThemesMode::List);
        assert_eq!(
            app.popup_scrollbar_drag, None,
            "canceling Edit must drop the role-list scrub"
        );

        handle_themes_key(KeyCode::Char('e'), &mut app);
        themes_popup_handle_click(&mut app, (sb.x as usize, sb.y as usize), &mut skip);
        assert_eq!(app.popup_scrollbar_drag, Some(PopupFocus::Themes));
        app.close_themes();
        assert_eq!(
            app.popup_scrollbar_drag, None,
            "closing Themes must drop the role-list scrub"
        );
    }

    fn reload_prompt_app() -> (App, std::path::PathBuf) {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "rust-edit-reload-key-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::write(&p, "one\n").unwrap();
        let mut app = App::new(&[], false);
        app.config.auto_reload_all = false;
        app.open_file_in_tab(&p).unwrap();
        std::fs::write(&p, "two!\n").unwrap();
        app.check_external_changes();
        assert!(app.show_reload);
        (app, p)
    }

    #[test]
    fn handle_reload_y_reloads_and_esc_keeps() {
        let (mut app, path) = reload_prompt_app();
        assert_eq!(app.popup_focus(), Some(PopupFocus::Reload));
        handle_reload_key(KeyCode::Char('y'), &mut app);
        assert!(!app.show_reload);
        assert_eq!(app.active_buffer().text(), "two!\n");
        let _ = std::fs::remove_file(&path);

        let (mut app, path) = reload_prompt_app();
        handle_reload_key(KeyCode::Esc, &mut app);
        assert!(!app.show_reload);
        assert_eq!(app.active_buffer().text(), "one\n");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn confirm_still_wins_over_reload() {
        let (mut app, path) = reload_prompt_app();
        app.show_confirm_dialog("Quit with unsaved changes?", "quit");
        assert_eq!(app.popup_focus(), Some(PopupFocus::Confirm));
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod wheel_target_tests {
    use super::*;

    #[test]
    fn wheel_target_is_focused_popup_not_editor() {
        let mut app = App::new(&[], false);
        assert_eq!(wheel_target(&app, 0, 10), WheelTarget::Editor);
        app.open_themes();
        assert_eq!(wheel_target(&app, 0, 10), WheelTarget::Themes);
        app.close_themes();
        app.open_configure();
        assert_eq!(wheel_target(&app, 0, 10), WheelTarget::Swallow);
        app.close_configure();
        app.open_help();
        assert_eq!(wheel_target(&app, 0, 10), WheelTarget::Help);
        app.close_help();
        app.show_file_dialog(false);
        app.open_file_browser();
        assert_eq!(wheel_target(&app, 0, 10), WheelTarget::FileBrowser);
        app.show_confirm = true;
        assert_eq!(wheel_target(&app, 0, 10), WheelTarget::Swallow);
    }

    #[test]
    fn wheel_over_overflowing_tab_strip_is_tab_strip() {
        let mut app = App::new(&[], false);
        while app.buffers.len() < 8 {
            app.new_tab();
        }
        app.clamp_tab_strip(80);
        let names = app.tab_names();
        let layout = crate::ui::header::layout_tab_strip(&names, 80, app.tab_scroll);
        assert!(layout.overflowing);
        assert_eq!(wheel_target(&app, 40, 0), WheelTarget::TabStrip);
        assert_eq!(wheel_target(&app, 40, 10), WheelTarget::Editor);
    }

    #[test]
    fn header_click_snaps_a_wheeled_symbol_list_back_to_the_caret() {
        use crate::symbols::{Symbol, SymbolKind};
        use crate::ui::side_panel::PanelKind;
        let mut app = App::new(&[], false);
        app.symbol_override = Some(
            (0..30)
                .map(|line| Symbol {
                    name: format!("fn{line}"),
                    kind: SymbolKind::Function,
                    line,
                    byte: 0,
                })
                .collect(),
        );
        let source = (0..30)
            .map(|i| format!("fn fn{i}() {{}}\n"))
            .collect::<String>();
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&source, None);
        app.header_width.set(120);
        app.toggle_symbol_list(PanelKind::Functions);
        let area = ratatui::layout::Rect::new(0, 2, 36, 11);
        app.left_panel_area.set(area);
        app.panel_focus = None;
        app.scroll_panel(crate::ui::side_panel::Side::Left, 12);
        app.sync_open_list(PanelKind::Functions, 10);
        assert_eq!(app.function_nav.scroll, 12);

        assert!(panel_click(&mut app, 1, area.y));
        assert_eq!(app.panel_focus, Some(crate::ui::side_panel::Side::Left));
        assert_eq!(app.function_nav.selected, 0);
        assert_eq!(app.function_nav.scroll, 0);
        assert!(!app.function_nav.free_scroll);
    }

    #[test]
    fn wheel_over_a_side_panel_does_not_scroll_the_editor() {
        let app = App::new(&[], false);
        app.left_panel_area
            .set(ratatui::layout::Rect::new(0, 1, 24, 10));
        assert_eq!(
            wheel_target(&app, 2, 4),
            WheelTarget::SidePanel(crate::ui::side_panel::Side::Left)
        );
        assert_eq!(wheel_target(&app, 30, 4), WheelTarget::Editor);
    }
}

#[cfg(test)]
mod popup_mouse_focus_tests {
    use super::*;
    use crate::app::PopupFocus;
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

    fn left_down(column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn update_hover_clears_buried_popup_fields() {
        let mut app = App::new(&[], false);
        app.open_configure();
        app.configure_row_hover = Some(0);
        app.configure_button_hover = Some(1);
        app.show_confirm = true;
        app.confirm_button_hover = Some(0);

        update_hover_states(0, 0, &mut app);

        assert_eq!(app.popup_focus(), Some(PopupFocus::Confirm));
        assert_eq!(app.configure_row_hover, None);
        assert_eq!(app.configure_button_hover, None);
    }

    #[test]
    fn word_count_click_consumes_and_does_not_move_editor_cursor() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("hello world");
        let cursor_before = app.active_buffer().cursor;
        app.editor_visible_lines.set(40);
        app.compute_and_show_word_count();
        assert_eq!(app.popup_focus(), Some(PopupFocus::WordCount));

        handle_mouse(left_down(8, crate::ui::layout::HEADER_ROWS), &mut app);

        assert!(!app.show_word_count);
        assert_eq!(app.active_buffer().cursor, cursor_before);
        assert!(!app.mouse_drag_active);
    }

    #[test]
    fn update_hover_sets_reload_button_and_clears_buried_configure() {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "rust-edit-reload-hover-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::write(&p, "one\n").unwrap();
        let mut app = App::new(&[], false);
        app.config.auto_reload_all = false;
        app.open_file_in_tab(&p).unwrap();
        std::fs::write(&p, "two!\n").unwrap();
        app.check_external_changes();
        app.open_configure(); // should no-op while reload owns focus
        app.configure_row_hover = Some(0);
        assert_eq!(app.popup_focus(), Some(PopupFocus::Reload));

        let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
        let term_area = Rect::new(0, 0, tw, th);
        let popup = popups::reload::reload_rect(term_area, &app.reload_message, app.idun);
        let labels = popups::reload::button_labels();
        let ranges = crate::ui::button::ButtonRow::button_x_ranges(popup, &labels, app.idun);
        let (x0, _) = ranges[0];
        let y = popups::reload::button_row_y(popup);
        update_hover_states(x0, y, &mut app);
        assert_eq!(app.reload_button_hover, Some(0));
        assert_eq!(app.configure_row_hover, None);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn update_hover_highlights_project_picker_footer_button() {
        let mut app = App::new(&[], false);
        app.show_project_picker();
        assert_eq!(app.popup_focus(), Some(PopupFocus::ProjectFolder));

        let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
        let area = Rect::new(0, 0, tw, th);
        let popup = popups::file_browser::file_browser_rect(area, app.idun);
        let labels =
            popups::project_folder::footer_labels(popups::project_folder::PickerMode::Recent);
        let ranges = crate::ui::button::ButtonRow::button_x_ranges(popup, labels, app.idun);
        let y = popups::file_browser::footer_button_row(popup);
        let (x_cancel, _) = ranges[2];
        update_hover_states(x_cancel, y, &mut app);
        assert_eq!(app.project_picker.as_ref().unwrap().button, 2);
    }

    #[test]
    fn update_hover_highlights_project_picker_rows_and_focuses_list() {
        let root = std::env::temp_dir().join(format!(
            "rust-edit-projhover-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = App::new(&[], false);
        app.config.recent_projects = vec![root.display().to_string()];
        app.show_project_picker();
        app.project_picker.as_mut().unwrap().button = 0;

        let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
        let area = Rect::new(0, 0, tw, th);
        let popup = popups::file_browser::file_browser_rect(area, app.idun);
        let (start, _) = popups::file_browser::list_area(popup, false);
        update_hover_states(popup.x + 1, start as u16, &mut app);
        {
            let state = app.project_picker.as_ref().unwrap();
            assert_eq!(state.row_hover, Some(0));
            assert_eq!(state.button, popups::project_folder::FOCUS_LIST);
        }
        // A cursor off to the side of the popup must not drag the row highlight.
        update_hover_states(popup.x + popup.width + 1, start as u16, &mut app);
        assert_eq!(app.project_picker.as_ref().unwrap().row_hover, None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn leftover_menu_item_click_ignored_when_popup_focused() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("unsaved");
        app.active_menu = Some("File".into());
        app.menu_selected = 0;
        app.request_quit();
        assert_eq!(app.popup_focus(), Some(PopupFocus::Confirm));
        assert_eq!(app.buffers.len(), 1);

        // File > New is item 0 at (menu_x=0, y just below the header).
        handle_mouse(left_down(1, crate::ui::layout::HEADER_ROWS + 1), &mut app);

        // Dropdown handling was skipped, so File > New did not run and the
        // leftover menu was not closed by handle_menu_action.
        assert_eq!(app.buffers.len(), 1);
        assert_eq!(app.active_menu.as_deref(), Some("File"));
    }

    #[test]
    fn tools_menu_find_opens_query_and_index_2_is_word_count() {
        let mut app = App::new(&[], false);
        app.active_menu = Some("Tools".into());
        app.menu_selected = 0;
        handle_menu_action(&mut app);
        assert!(app.find_state.is_some());
        assert_eq!(
            app.find_state.as_ref().unwrap().focus,
            crate::ui::find::FindFocus::Query
        );

        let mut app = App::new(&[], false);
        app.active_menu = Some("Tools".into());
        app.menu_selected = 2;
        handle_menu_action(&mut app);
        assert!(app.show_word_count);
        assert!(app.find_state.is_none());
    }

    #[test]
    fn tools_menu_go_to_line_is_index_1() {
        let mut app = App::new(&[], false);
        app.toggle_find();
        app.active_menu = Some("Tools".into());
        app.menu_selected = 1;
        handle_menu_action(&mut app);
        assert!(app.find_state.is_none());
        assert!(app.goto_state.is_some());

        app.goto_insert_digit('4');
        app.goto_state.as_mut().unwrap().rejected = true;
        app.active_menu = Some("Tools".into());
        app.menu_selected = 1;
        handle_menu_action(&mut app);
        assert_eq!(app.goto_state.as_ref().unwrap().input, "4");
        assert!(!app.goto_state.as_ref().unwrap().rejected);
    }

    #[test]
    fn click_go_submits_and_an_editor_click_still_moves_the_caret() {
        let mut app = App::new(&[], false);
        app.frame_width.set(80);
        app.frame_height.set(24);
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str("a\nb\nc\nd\ne", None);
        app.apply_editor_viewport(20, 70);
        app.editor_origin_x.set(0);
        app.open_goto();
        app.goto_insert_digit('5');
        let row = app_term_area(&app).height.saturating_sub(2);
        handle_mouse(left_down(24, row), &mut app);
        assert!(app.goto_state.is_none());
        assert_eq!(
            app.active_buffer().cursor,
            app.active_buffer().rope.line_to_byte(4)
        );

        app.open_goto();
        app.active_buffer_mut().cursor = app.active_buffer().rope.len_bytes();
        handle_mouse(left_down(6, crate::ui::layout::HEADER_ROWS), &mut app);
        assert_eq!(app.active_buffer().cursor, 0);
        assert!(app.goto_state.is_some());
    }

    #[test]
    fn goto_button_hover_follows_the_pointer() {
        let mut app = App::new(&[], false);
        app.frame_width.set(80);
        app.frame_height.set(24);
        app.open_goto();
        let row = app_term_area(&app).height.saturating_sub(2);
        update_hover_states(24, row, &mut app);
        assert!(app.goto_go_hover);
        update_hover_states(0, row, &mut app);
        assert!(!app.goto_go_hover);

        let mut idun = App::new(&[], true);
        idun.frame_width.set(80);
        idun.frame_height.set(24);
        idun.open_goto();
        update_hover_states(24, row, &mut idun);
        assert!(!idun.goto_go_hover);
    }

    #[test]
    fn tools_menu_spelling_is_index_8_and_dictionary_is_9() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().language = crate::buffer::Language::Plain;
        app.active_buffer_mut().insert("zzzxnotaword");
        app.config.set_spellcheck(true);
        app.apply_editor_viewport(24, 80);
        app.active_menu = Some("Tools".into());
        app.menu_selected = 8;
        handle_menu_action(&mut app);
        assert!(app.spelling.is_some(), "{:?}", app.format_status);
        assert!(app.dictionary.is_none());

        let mut app = App::new(&[], false);
        app.active_menu = Some("Tools".into());
        app.menu_selected = 9;
        handle_menu_action(&mut app);
        assert!(app.dictionary.is_some());
        assert_eq!(app.popup_focus(), Some(PopupFocus::Dictionary));
    }

    /// A project holding `src/main.rs` and `notes.txt`, drawn once at 80×24 so
    /// the panel has its place on screen.
    fn drawn_project(name: &str) -> (App, std::path::PathBuf) {
        let root =
            std::env::temp_dir().join(format!("rust-edit-panel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/main.rs"), "main").unwrap();
        std::fs::write(root.join("notes.txt"), "notes").unwrap();
        let mut app = App::with_config(&[], false, Default::default(), None);
        app.open_project_at(&root).unwrap();
        draw_app(&mut app);
        (app, std::fs::canonicalize(root).unwrap())
    }

    fn draw_app(app: &mut App) {
        let backend = ratatui::backend::TestBackend::new(80, 24);
        Terminal::new(backend)
            .unwrap()
            .draw(|f| ui(f, app))
            .unwrap();
    }

    fn panel_key(code: KeyCode, app: &mut App) {
        handle_panel_key(
            &crossterm::event::KeyEvent::new(code, KeyModifiers::NONE),
            app,
        );
    }

    fn submit_path(path: &str, app: &mut App) {
        let form = app.project_item.as_mut().unwrap();
        form.text.clear();
        form.caret = 0;
        form.insert(path);
        handle_project_item_key(KeyCode::Enter, app);
    }

    fn selected_name(app: &App) -> String {
        app.project_flat_rows()[app.project_nav.selected]
            .name
            .clone()
    }

    #[test]
    fn project_browser_keys_create_copy_and_move() {
        let (mut app, root) = drawn_project("keys");
        assert_eq!(selected_name(&app), "src");

        panel_key(KeyCode::Char('n'), &mut app);
        assert_eq!(app.project_item.as_ref().unwrap().text, "src/");
        for ch in "ui".chars() {
            handle_project_item_key(KeyCode::Char(ch), &mut app);
        }
        handle_project_item_key(KeyCode::Enter, &mut app);
        assert!(app.project_item.is_none());
        assert!(root.join("src/ui").is_dir());
        assert_eq!(selected_name(&app), "ui");

        panel_key(KeyCode::Char('c'), &mut app);
        assert!(app.project_item.is_none(), "a folder cannot be copied");

        app.project_nav.selected = app.project_flat_rows().len() - 1;
        assert_eq!(selected_name(&app), "notes.txt");
        panel_key(KeyCode::Char('c'), &mut app);
        handle_project_item_key(KeyCode::Enter, &mut app);
        let form = app.project_item.as_ref().expect("the name is taken");
        assert!(form.notice.contains("already taken"));
        submit_path("src/ui", &mut app);
        assert_eq!(
            std::fs::read_to_string(root.join("src/ui/notes.txt")).unwrap(),
            "notes"
        );
        assert!(root.join("notes.txt").exists());
        assert_eq!(app.project_flat_rows()[app.project_nav.selected].depth, 2);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_open_file_follows_a_move_of_its_folder() {
        let (mut app, root) = drawn_project("follow");
        app.open_file_in_tab(&root.join("src/main.rs")).unwrap();
        app.active_buffer_mut().insert("// ");
        app.panel_focus = Some(crate::ui::side_panel::Side::Left);
        panel_key(KeyCode::Char('m'), &mut app);
        submit_path("lib", &mut app);
        assert!(!root.join("src").exists());
        let buffer = app.active_buffer();
        assert_eq!(buffer.path, Some(root.join("lib/main.rs")));
        assert!(buffer.is_modified);

        panel_key(KeyCode::Char('m'), &mut app);
        submit_path("notes.txt/x", &mut app);
        assert!(app.project_item.is_some());
        handle_project_item_key(KeyCode::Esc, &mut app);

        app.activate_project_index(0);
        app.project_nav.selected = 1;
        panel_key(KeyCode::Char('m'), &mut app);
        submit_path("lib/app.py", &mut app);
        let buffer = app.active_buffer();
        assert_eq!(buffer.path, Some(root.join("lib/app.py")));
        assert_eq!(buffer.language, crate::buffer::Language::Python);
        assert!(!app.check_external_changes());
        app.save_current().unwrap();
        assert!(!root.join("lib/main.rs").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_open_file_follows_a_renamed_link() {
        let (mut app, root) = drawn_project("link");
        std::os::unix::fs::symlink(root.join("src"), root.join("link")).unwrap();
        app.reload_project_tree();
        app.open_file_in_tab(&root.join("link/main.rs")).unwrap();
        app.panel_focus = Some(crate::ui::side_panel::Side::Left);
        app.project_nav.selected = 0;
        assert_eq!(selected_name(&app), "link");
        panel_key(KeyCode::Char('m'), &mut app);
        submit_path("link2", &mut app);
        assert_eq!(app.active_buffer().path, Some(root.join("link2/main.rs")));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn deleting_from_the_project_browser_asks_and_starts_on_cancel() {
        let (mut app, root) = drawn_project("delete");
        panel_key(KeyCode::Char('d'), &mut app);
        assert!(app.confirm_message.contains("everything inside it"));
        handle_confirm_key(KeyCode::Enter, &mut app);
        assert!(root.join("src/main.rs").exists());

        panel_key(KeyCode::Delete, &mut app);
        handle_confirm_key(KeyCode::Char('y'), &mut app);
        assert!(!root.join("src").exists());
        assert!(root.join("notes.txt").exists());
        assert_eq!(selected_name(&app), "notes.txt");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_right_click_reaches_every_project_action() {
        let (mut app, root) = drawn_project("mouse");
        let right_down = |x, y| MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Right),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        };
        let area = app.left_panel_area.get();
        let list =
            crate::ui::side_panel::panel_geom(area, crate::ui::side_panel::Side::Left, false).list;

        handle_mouse(right_down(list.x + 3, list.y + 1), &mut app);
        let menu = app.project_item.as_ref().unwrap();
        assert_eq!(menu.item.as_ref().unwrap().name, "notes.txt");
        let popup = popups::project_item::popup_rect(term_area(), menu, false);
        handle_mouse(left_down(popup.x + 4, popup.y + 4), &mut app);
        let form = app.project_item.as_ref().unwrap();
        assert_eq!(form.op, Some(popups::project_item::ProjectOp::Move));
        let popup = popups::project_item::popup_rect(term_area(), form, false);
        let labels = popups::project_item::button_labels(form.op.unwrap());
        let ranges = crate::ui::button::ButtonRow::button_x_ranges(popup, &labels, false);
        app.project_item.as_mut().unwrap().insert(".old");
        let y = popups::project_item::button_row_y(popup);
        handle_mouse(left_down(ranges[0].0 + 1, y), &mut app);
        assert!(root.join("notes.txt.old").exists());

        // Below the last row there is no item, only the project folder.
        handle_mouse(right_down(list.x + 3, list.y + 9), &mut app);
        let menu = app.project_item.as_ref().unwrap();
        assert!(menu.item.is_none());
        handle_project_item_key(KeyCode::Enter, &mut app);
        submit_path("docs", &mut app);
        assert!(root.join("docs").is_dir());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn update_prompt_answers_to_keys_and_clicks() {
        let open = || {
            let mut app = App::with_config(&[], false, Default::default(), None);
            app.update_prompt = Some(popups::update::UpdatePrompt::new(update::Release {
                version: "9.0.0".into(),
                bundle: String::new(),
            }));
            app
        };
        let mut app = open();
        handle_update_key(KeyCode::BackTab, &mut app);
        handle_update_key(KeyCode::Enter, &mut app);
        assert!(app.update_prompt.is_none());
        assert_eq!(app.config.skipped_version, "9.0.0");

        let mut app = open();
        handle_update_key(KeyCode::Esc, &mut app);
        assert!(app.update_prompt.is_none());
        assert_eq!(app.config.skipped_version, "");

        let mut app = open();
        let popup = popups::update::update_rect(term_area(), false);
        let labels = app.update_prompt.as_ref().unwrap().button_labels();
        let later = crate::ui::button::ButtonRow::button_x_ranges(popup, labels, false)[1];
        let y = popups::update::button_row_y(popup);
        handle_mouse(left_down(popup.x + 1, y), &mut app);
        assert!(app.update_prompt.is_some());
        handle_mouse(left_down(later.0, y), &mut app);
        assert!(app.update_prompt.is_none());
        assert_eq!(app.config.skipped_version, "");
    }

    #[test]
    fn configure_and_tools_toggle_syntax_highlighting() {
        let mut app = App::new(&[], false);
        app.config.syntax_highlighting = true;
        app.configure_adjust(crate::ui::popups::configure::ROW_SYNTAX, 0);
        assert!(!app.config.syntax_highlighting);
        app.configure_toggle(crate::ui::popups::configure::ROW_SYNTAX);
        assert!(app.config.syntax_highlighting);

        app.buffers[0].rope = ropey::Rope::from_str("fn main() {}\n");
        app.buffers[0].language = crate::buffer::Language::Rust;
        app.apply_editor_viewport(10, 40);
        assert!(app.highlight_cache.line_spans(0).is_some());

        app.active_menu = Some("Tools".into());
        app.menu_selected = 5;
        handle_menu_action(&mut app);
        assert!(!app.config.syntax_highlighting);
        assert!(app.highlight_cache.line_spans(0).is_none());

        app.open_configure();
        let term = ratatui::layout::Rect::new(0, 0, 80, 24);
        let popup = popups::configure::configure_rect(term, false);
        let y = popups::configure::row_ys(popup)[popups::configure::ROW_SYNTAX];
        handle_mouse(left_down(popup.x + 4, y), &mut app);
        assert!(app.config.syntax_highlighting);
    }

    fn sample_symbols() -> Vec<crate::symbols::Symbol> {
        use crate::symbols::{Symbol, SymbolKind};
        vec![
            Symbol {
                name: "main".into(),
                kind: SymbolKind::Function,
                line: 0,
                byte: 3,
            },
            Symbol {
                name: "count".into(),
                kind: SymbolKind::Variable,
                line: 1,
                byte: 14,
            },
        ]
    }

    #[test]
    fn idun_panel_covers_the_terminal_and_esc_closes_it() {
        use crate::ui::side_panel::PanelKind;
        let mut app = App::new(&[], true);
        app.symbol_override = Some(sample_symbols());
        app.toggle_symbol_list(PanelKind::Functions);
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        let esc = crossterm::event::KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
        handle_panel_key(&esc, &mut app);
        assert!(app.left_panel.is_none());
        assert!(app.panel_focus.is_none());
    }

    #[test]
    fn idun_list_ignores_move_and_resize_keys() {
        use crate::ui::side_panel::{PanelKind, Side, PANEL_COLS};
        let mut app = App::new(&[], true);
        app.symbol_override = Some(sample_symbols());
        app.toggle_symbol_list(PanelKind::Functions);
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        assert_eq!(app.panel_focus, Some(Side::Left));
        let width = app.panel_widths.get(PanelKind::Functions);
        assert_eq!(width, PANEL_COLS);
        for code in [
            KeyCode::Left,
            KeyCode::Right,
            KeyCode::Char('['),
            KeyCode::Char(']'),
        ] {
            let key = crossterm::event::KeyEvent::new(code, KeyModifiers::NONE);
            assert!(handle_panel_key(&key, &mut app));
            assert_eq!(app.left_panel, Some(PanelKind::Functions));
            assert!(app.right_panel.is_none());
            assert_eq!(app.panel_focus, Some(Side::Left));
            assert_eq!(app.panel_widths.get(PanelKind::Functions), width);
            assert_eq!(app.active_buffer().text(), "");
        }
    }

    #[test]
    fn idun_enter_closes_the_symbol_list() {
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], true);
        *app.active_buffer_mut() =
            crate::buffer::Buffer::from_str("fn main() {}\nlet count = 1;\n", None);
        app.symbol_override = Some(sample_symbols());
        app.toggle_symbol_list(PanelKind::Functions);
        assert_eq!(app.panel_focus, Some(Side::Left));
        let enter = crossterm::event::KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        handle_panel_key(&enter, &mut app);
        assert_eq!(app.active_buffer().cursor, 3);
        assert!(app.left_panel.is_none());
        assert!(app.panel_focus.is_none());
    }

    #[test]
    fn idun_typed_character_closes_the_list_and_inserts() {
        use crate::ui::side_panel::PanelKind;
        let mut app = App::new(&[], true);
        app.symbol_override = Some(sample_symbols());
        app.toggle_symbol_list(PanelKind::Functions);
        let down = crossterm::event::KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE);
        assert!(handle_panel_key(&down, &mut app));
        assert!(app.left_panel.is_some());
        assert_eq!(app.active_buffer().text(), "");

        let typed = crossterm::event::KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE);
        let consumed = app.panel_focus.is_some()
            && app.active_menu.is_none()
            && !panel_key_reaches_global(&typed, &app)
            && handle_panel_key(&typed, &mut app);
        assert!(!consumed);
        assert!(app.left_panel.is_none());
        assert!(app.panel_focus.is_none());
        if let KeyCode::Char(ch) = typed.code {
            if app.idun {
                app.select_latched = false;
            }
            app.active_buffer_mut().insert_char(ch);
        }
        assert_eq!(app.active_buffer().text(), "a");
    }

    #[test]
    fn idun_panel_enter_on_a_folder_keeps_the_list_open() {
        use crate::ui::side_panel::{PanelKind, Side};
        let root = std::env::temp_dir().join(format!(
            "rust-edit-idun-folder-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        let mut app = App::new(&[], true);
        app.header_width.set(80);
        app.open_project_at(&root).unwrap();
        assert_eq!(app.left_panel, Some(PanelKind::Project));
        let src = app
            .project_flat_rows()
            .iter()
            .position(|row| row.name == "src")
            .unwrap();
        app.project_nav.selected = src;
        let enter = crossterm::event::KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        handle_panel_key(&enter, &mut app);
        assert_eq!(app.left_panel, Some(PanelKind::Project));
        assert_eq!(app.panel_focus, Some(Side::Left));
        assert!(app
            .project_flat_rows()
            .iter()
            .any(|row| row.name == "main.rs"));

        let file = app
            .project_flat_rows()
            .iter()
            .position(|row| row.name == "main.rs")
            .unwrap();
        app.project_nav.selected = file;
        handle_panel_key(&enter, &mut app);
        assert!(app.left_panel.is_none());
        assert!(app.panel_focus.is_none());
        assert!(app.active_buffer().text().contains("fn main"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn idun_opening_a_symbol_list_closes_the_other_side() {
        use crate::ui::side_panel::PanelKind;
        let mut app = App::new(&[], true);
        app.symbol_override = Some(sample_symbols());
        app.header_width.set(120);
        app.toggle_symbol_list(PanelKind::Functions);
        app.toggle_symbol_list(PanelKind::Variables);
        assert!(app.left_panel.is_none());
        assert_eq!(app.right_panel, Some(PanelKind::Variables));
    }

    #[test]
    fn a_rust_file_lists_main_from_the_scanner() {
        use crate::ui::side_panel::PanelKind;
        let mut app = App::new(&[], false);
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(
            "fn main() {}\n",
            Some(std::path::PathBuf::from("main.rs")),
        );
        app.toggle_symbol_list(PanelKind::Functions);
        let rows = app.list_rows(PanelKind::Functions);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "main");
        assert_eq!(rows[0].line_no, 1);
    }

    #[test]
    fn function_list_opens_on_the_left_and_variables_take_the_right() {
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(sample_symbols());
        app.active_menu = Some("Tools".into());
        app.menu_selected = 10;
        handle_menu_action(&mut app);
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        assert_eq!(app.panel_focus, Some(Side::Left));
        assert!(app.right_panel.is_none());

        app.active_menu = Some("Tools".into());
        app.menu_selected = 11;
        handle_menu_action(&mut app);
        assert_eq!(app.right_panel, Some(PanelKind::Variables));
        assert_eq!(app.panel_focus, Some(Side::Right));
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
    }

    #[test]
    fn plain_file_does_not_open_a_symbol_list() {
        let mut app = App::new(&[], false);
        app.active_menu = Some("Tools".into());
        app.menu_selected = 10;
        handle_menu_action(&mut app);
        assert!(app.left_panel.is_none());
        assert_eq!(
            app.format_status.as_deref(),
            Some("No symbols for this file")
        );
    }

    #[test]
    fn enter_jumps_to_the_name_and_esc_leaves_the_list_open() {
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], false);
        *app.active_buffer_mut() =
            crate::buffer::Buffer::from_str("fn main() {}\nlet count = 1;\n", None);
        app.symbol_override = Some(sample_symbols());
        app.active_menu = Some("Tools".into());
        app.menu_selected = 10;
        handle_menu_action(&mut app);
        let key = crossterm::event::KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        handle_panel_key(&key, &mut app);
        assert_eq!(app.active_buffer().cursor, 3);
        assert_eq!(app.panel_focus, None);
        assert_eq!(app.left_panel, Some(PanelKind::Functions));

        app.active_menu = Some("Tools".into());
        app.menu_selected = 10;
        handle_menu_action(&mut app);
        assert_eq!(app.panel_focus, Some(Side::Left));
        let key = crossterm::event::KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
        handle_panel_key(&key, &mut app);
        assert_eq!(app.panel_focus, None);
        assert_eq!(app.left_panel, Some(PanelKind::Functions));

        app.panel_focus = Some(Side::Left);
        let key = crossterm::event::KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE);
        handle_panel_key(&key, &mut app);
        assert!(app.left_panel.is_none());
    }

    #[test]
    fn bracket_keys_resize_the_focused_panel_only() {
        use crate::ui::side_panel::{PanelKind, Side, PANEL_COLS};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(sample_symbols());
        app.header_width.set(100);
        app.toggle_symbol_list(PanelKind::Functions);
        let wider = crossterm::event::KeyEvent::new(KeyCode::Char(']'), KeyModifiers::NONE);
        handle_panel_key(&wider, &mut app);
        assert_eq!(app.panel_widths.get(PanelKind::Functions), PANEL_COLS + 1);
        let narrower = crossterm::event::KeyEvent::new(KeyCode::Char('['), KeyModifiers::NONE);
        handle_panel_key(&narrower, &mut app);
        assert_eq!(app.panel_widths.get(PanelKind::Functions), PANEL_COLS);
        app.panel_focus = None;
        handle_panel_key(&wider, &mut app);
        assert_eq!(app.panel_widths.get(PanelKind::Functions), PANEL_COLS);
        app.panel_focus = Some(Side::Left);
        let close = crossterm::event::KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE);
        handle_panel_key(&close, &mut app);
        assert!(app.left_panel.is_none());
    }

    #[test]
    fn right_arrow_swaps_the_two_lists() {
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(sample_symbols());
        app.toggle_symbol_list(PanelKind::Functions);
        app.toggle_symbol_list(PanelKind::Variables);
        assert_eq!(app.panel_focus, Some(Side::Right));
        app.panel_focus = Some(Side::Left);
        let key = crossterm::event::KeyEvent::new(KeyCode::Right, KeyModifiers::NONE);
        handle_panel_key(&key, &mut app);
        assert_eq!(app.right_panel, Some(PanelKind::Functions));
        assert_eq!(app.left_panel, Some(PanelKind::Variables));
        assert_eq!(app.panel_focus, Some(Side::Right));
    }

    #[test]
    fn a_narrow_window_refuses_the_second_list() {
        use crate::ui::side_panel::PanelKind;
        let mut app = App::new(&[], false);
        app.symbol_override = Some(sample_symbols());
        app.header_width.set(60);
        app.toggle_symbol_list(PanelKind::Functions);
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        app.toggle_symbol_list(PanelKind::Variables);
        assert!(app.right_panel.is_none());
        assert_eq!(
            app.format_status.as_deref(),
            Some("Window is too narrow for both lists")
        );
    }

    fn alt_arrow(code: KeyCode) -> crossterm::event::KeyEvent {
        crossterm::event::KeyEvent::new(code, KeyModifiers::ALT)
    }

    #[test]
    fn alt_left_refocuses_the_open_list_after_esc() {
        use crate::symbols::{Symbol, SymbolKind};
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(vec![
            Symbol {
                name: "main".into(),
                kind: SymbolKind::Function,
                line: 0,
                byte: 3,
            },
            Symbol {
                name: "helper".into(),
                kind: SymbolKind::Function,
                line: 2,
                byte: 17,
            },
        ]);
        *app.active_buffer_mut() =
            crate::buffer::Buffer::from_str("fn main() {}\n\nfn helper() {}\n", None);
        app.active_buffer_mut().cursor = 17;
        app.toggle_symbol_list(PanelKind::Functions);
        assert_eq!(app.function_nav.selected, 1);
        let esc = crossterm::event::KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
        handle_panel_key(&esc, &mut app);
        assert_eq!(app.panel_focus, None);
        app.function_nav.selected = 0;

        assert!(handle_panel_focus_chord(
            &alt_arrow(KeyCode::Left),
            &mut app
        ));
        assert_eq!(app.panel_focus, Some(Side::Left));
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        assert_eq!(app.function_nav.selected, 1);
        assert_eq!(app.active_buffer().cursor, 17);

        app.function_nav.selected = 0;
        assert!(handle_panel_focus_chord(
            &alt_arrow(KeyCode::Left),
            &mut app
        ));
        assert_eq!(app.panel_focus, Some(Side::Left));
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        assert_eq!(app.function_nav.selected, 0);
    }

    #[test]
    fn alt_right_does_nothing_when_that_side_is_empty() {
        use crate::ui::side_panel::PanelKind;
        let mut app = App::new(&[], false);
        app.symbol_override = Some(sample_symbols());
        app.active_buffer_mut().insert("abc");
        let cursor = app.active_buffer().cursor;
        app.toggle_symbol_list(PanelKind::Functions);
        app.panel_focus = None;

        assert!(handle_panel_focus_chord(
            &alt_arrow(KeyCode::Right),
            &mut app
        ));
        assert_eq!(app.panel_focus, None);
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        assert!(app.right_panel.is_none());
        assert_eq!(app.active_buffer().cursor, cursor);
    }

    #[test]
    fn alt_arrows_move_focus_between_open_lists() {
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(sample_symbols());
        app.toggle_symbol_list(PanelKind::Functions);
        app.toggle_symbol_list(PanelKind::Variables);
        assert_eq!(app.panel_focus, Some(Side::Right));

        assert!(handle_panel_focus_chord(
            &alt_arrow(KeyCode::Left),
            &mut app
        ));
        assert_eq!(app.panel_focus, Some(Side::Left));
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        assert_eq!(app.right_panel, Some(PanelKind::Variables));

        assert!(handle_panel_focus_chord(
            &alt_arrow(KeyCode::Right),
            &mut app
        ));
        assert_eq!(app.panel_focus, Some(Side::Right));
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        assert_eq!(app.right_panel, Some(PanelKind::Variables));
    }

    #[test]
    fn alt_left_with_no_list_leaves_focus_unset() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("abc");
        let cursor = app.active_buffer().cursor;
        app.active_menu = Some("File".into());
        app.menu_selected = 2;

        assert!(handle_panel_focus_chord(
            &alt_arrow(KeyCode::Left),
            &mut app
        ));
        assert!(app.panel_focus.is_none());
        assert!(app.left_panel.is_none());
        assert_eq!(app.active_buffer().cursor, cursor);
        assert_eq!(app.active_menu.as_deref(), Some("File"));
        assert_eq!(app.menu_selected, 2);

        let shifted =
            crossterm::event::KeyEvent::new(KeyCode::Left, KeyModifiers::ALT | KeyModifiers::SHIFT);
        assert!(!handle_panel_focus_chord(&shifted, &mut app));
        let controlled = crossterm::event::KeyEvent::new(
            KeyCode::Left,
            KeyModifiers::ALT | KeyModifiers::CONTROL,
        );
        assert!(!handle_panel_focus_chord(&controlled, &mut app));
    }

    #[test]
    fn alt_left_closes_the_menu_when_it_focuses_a_list() {
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(sample_symbols());
        app.toggle_symbol_list(PanelKind::Functions);
        let esc = crossterm::event::KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
        handle_panel_key(&esc, &mut app);
        app.active_menu = Some("Tools".into());
        app.menu_selected = 4;

        assert!(handle_panel_focus_chord(
            &alt_arrow(KeyCode::Left),
            &mut app
        ));
        assert_eq!(app.panel_focus, Some(Side::Left));
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        assert!(app.active_menu.is_none());
        assert_eq!(app.menu_selected, 0);
    }

    #[test]
    fn alt_left_focuses_the_list_while_find_stays_open() {
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(sample_symbols());
        app.toggle_symbol_list(PanelKind::Functions);
        let esc = crossterm::event::KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
        handle_panel_key(&esc, &mut app);
        app.toggle_find();
        assert!(app.is_find_active());

        assert!(handle_panel_focus_chord(
            &alt_arrow(KeyCode::Left),
            &mut app
        ));
        assert_eq!(app.panel_focus, Some(Side::Left));
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        assert!(app.is_find_active());
    }

    /// System clipboard is shared. Edit-menu tests that copy must not run at once.
    fn clipboard_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|err| err.into_inner())
    }

    #[test]
    fn file_menu_lists_project_items_between_open_and_save() {
        let items = crate::ui::header::file_menu_items(false);
        assert_eq!(
            items,
            &[
                "New (Ctrl+N)",
                "Open (Ctrl+O)",
                "Open Project Folder",
                "Project Browser",
                "Save (Ctrl+S)",
                "Save As (Ctrl+Alt+S)",
                "Close Tab (Ctrl+W)",
                "Quit (Ctrl+Q)",
            ]
        );
    }

    #[test]
    fn file_menu_project_browser_toggles_a_chosen_folder() {
        use crate::ui::side_panel::{PanelKind, Side};
        let root = std::env::temp_dir().join(format!(
            "rust-edit-menu-proj-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = App::new(&[], false);
        app.header_width.set(80);
        app.open_project_at(&root).unwrap();
        app.close_side(Side::Left);
        app.active_menu = Some("File".into());
        app.menu_selected = 3;
        handle_menu_action(&mut app);
        assert_eq!(app.left_panel, Some(PanelKind::Project));
        handle_panel_key(
            &crossterm::event::KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            &mut app,
        );
        app.active_menu = Some("File".into());
        app.menu_selected = 3;
        handle_menu_action(&mut app);
        assert_eq!(app.panel_focus, Some(Side::Left));
        app.active_menu = Some("File".into());
        app.menu_selected = 3;
        handle_menu_action(&mut app);
        assert!(app.left_panel.is_none());
        assert!(app.project_root.is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn file_menu_open_project_folder_opens_the_picker() {
        let mut app = App::new(&[], false);
        app.active_menu = Some("File".into());
        app.menu_selected = 2;
        handle_menu_action(&mut app);
        assert!(app.project_picker.is_some());
        app.project_picker = None;
        app.active_menu = Some("File".into());
        app.menu_selected = 4;
        handle_menu_action(&mut app);
        assert!(app.show_file_dialog);
        assert!(app.file_dialog_is_save);
        assert!(app.project_picker.is_none());
    }

    #[test]
    fn project_panel_x_hides_and_r_reloads() {
        use crate::ui::side_panel::{PanelKind, Side};
        let root = std::env::temp_dir().join(format!(
            "rust-edit-menu-reload-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = App::new(&[], false);
        app.header_width.set(80);
        app.open_project_at(&root).unwrap();
        std::fs::write(root.join("new.rs"), "").unwrap();
        handle_panel_key(
            &crossterm::event::KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE),
            &mut app,
        );
        assert!(app
            .project_flat_rows()
            .iter()
            .any(|row| row.name == "new.rs"));
        handle_panel_key(
            &crossterm::event::KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE),
            &mut app,
        );
        assert!(app.left_panel.is_none());
        assert_eq!(app.left_panel, None);
        assert!(app.project_root.is_some());
        assert_eq!(app.panel_focus, None);
        let _ = app.kind_on(Side::Left);
        assert_ne!(app.left_panel, Some(PanelKind::Project));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn edit_menu_undo_then_redo_restores_typed_text() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("ab");
        app.active_menu = Some("Edit".into());
        app.menu_selected = 0;
        handle_menu_action(&mut app);
        assert_eq!(app.active_buffer().text(), "");
        app.active_menu = Some("Edit".into());
        app.menu_selected = 1;
        handle_menu_action(&mut app);
        assert_eq!(app.active_buffer().text(), "ab");
    }

    #[test]
    fn edit_menu_cut_selection_then_paste_restores_it() {
        let _guard = clipboard_lock();
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("abcdef");
        app.active_buffer_mut().selection = Some(2..4);
        app.active_menu = Some("Edit".into());
        app.menu_selected = 2;
        handle_menu_action(&mut app);
        assert_eq!(app.active_buffer().text(), "abef");
        assert_eq!(app.active_buffer().cursor, 2);
        app.active_menu = Some("Edit".into());
        app.menu_selected = 4;
        handle_menu_action(&mut app);
        assert_eq!(app.active_buffer().text(), "abcdef");
    }

    #[test]
    fn edit_menu_select_all_copy_paste_duplicates() {
        let _guard = clipboard_lock();
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("hi");
        app.active_menu = Some("Edit".into());
        app.menu_selected = 5;
        handle_menu_action(&mut app);
        assert_eq!(app.active_buffer().selection, Some(0..2));
        assert_eq!(app.active_buffer().selection_anchor, Some(0));
        assert_eq!(app.active_buffer().cursor, 2);
        app.menu_selected = 3;
        handle_menu_action(&mut app);
        // select_all already left the caret at the end. End clears the
        // selection so paste inserts instead of replacing the span.
        app.active_buffer_mut().move_end(false);
        app.menu_selected = 4;
        handle_menu_action(&mut app);
        assert_eq!(app.active_buffer().text(), "hihi");
    }

    #[test]
    fn edit_menu_cut_without_selection_copies_the_line() {
        let _guard = clipboard_lock();
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("ab\n");
        // insert lands on the empty line after the newline. The line Ropey
        // returns with that newline is the previous one.
        app.active_buffer_mut().cursor = 0;
        app.active_menu = Some("Edit".into());
        app.menu_selected = 2;
        handle_menu_action(&mut app);
        assert_eq!(app.active_buffer().text(), "ab\n");
        app.menu_selected = 4;
        handle_menu_action(&mut app);
        assert_eq!(app.active_buffer().text(), "ab\nab\n");
    }

    #[test]
    fn dictionary_editor_keys_type_and_escape_returns_to_the_list() {
        let dir = std::env::temp_dir().join(format!(
            "rust-edit-dict-keys-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new(&[], false);
        app.dictionary_path_override = Some(dir.join("dictionary.txt"));
        app.open_dictionary();
        app.dictionary_begin_add();
        handle_dictionary_key(KeyCode::Char('a'), &mut app);
        handle_dictionary_key(KeyCode::Char('e'), &mut app);
        handle_dictionary_key(KeyCode::Left, &mut app);
        handle_dictionary_key(KeyCode::Delete, &mut app);
        let draft = app
            .dictionary
            .as_ref()
            .unwrap()
            .editor
            .as_ref()
            .unwrap()
            .draft
            .clone();
        assert_eq!(draft, "a");
        handle_dictionary_key(KeyCode::Esc, &mut app);
        assert!(app.dictionary.as_ref().unwrap().editor.is_none());
        assert!(app.dictionary.is_some());

        app.dictionary_begin_add();
        for ch in "zzzxnotaword".chars() {
            handle_dictionary_key(KeyCode::Char(ch), &mut app);
        }
        handle_dictionary_key(KeyCode::Enter, &mut app);
        assert!(app.dictionary.as_ref().unwrap().editor.is_none());
        assert_eq!(
            app.dictionary.as_ref().unwrap().words,
            vec!["zzzxnotaword".to_string()]
        );
        assert_eq!(
            app.format_status.as_deref(),
            Some("Added \"zzzxnotaword\" to your dictionary")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn configure_tab_size_mouse_arrows_step_up_and_down() {
        let mut app = App::new(&[], false);
        app.open_configure();
        // Pin in-memory only: App::new(, false) loads the user's XDG config, which may
        // not be the crate default of 4. Clicks persist via set_tab_size; restore
        // the original value when the test finishes.
        let saved_tab = app.config.tab_size;
        app.config.tab_size = 4;
        assert_eq!(app.config.tab_size, 4);

        // Default 80x24 terminal (crossterm::terminal::size() falls back to this
        // in tests), matching handle_configure_click's own lookup.
        let term_area = Rect::new(0, 0, 80, 24);
        let popup = popups::configure::configure_rect(term_area, app.idun);
        let (dec_x, inc_x) = popups::configure::tab_size_arrow_xs(popup);
        let row_y = popups::configure::row_ys(popup)[popups::configure::ROW_TAB_SIZE];

        // Click ">" -> increase.
        handle_mouse(left_down(inc_x, row_y), &mut app);
        assert_eq!(app.config.tab_size, 5);

        // Click "<" -> decrease.
        handle_mouse(left_down(dec_x, row_y), &mut app);
        assert_eq!(app.config.tab_size, 4);

        // Click the number (between the arrows) -> no change.
        handle_mouse(left_down((dec_x + inc_x) / 2, row_y), &mut app);
        assert_eq!(app.config.tab_size, 4);

        // Clamp low: click "<" until it bottoms out at 1.
        for _ in 0..10 {
            handle_mouse(left_down(dec_x, row_y), &mut app);
        }
        assert_eq!(app.config.tab_size, 1);

        // Clamp high: click ">" until it tops out at 8.
        for _ in 0..10 {
            handle_mouse(left_down(inc_x, row_y), &mut app);
        }
        assert_eq!(app.config.tab_size, 8);

        app.config.set_tab_size(saved_tab);
    }
}

#[cfg(test)]
mod editor_mouse_click_scroll_tests {
    use super::*;
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    use ratatui::backend::TestBackend;

    fn left_down(column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn editor_cell(buf: &ratatui::buffer::Buffer, x: u16, y: u16) -> String {
        buf[(x, y)].symbol().to_string()
    }

    fn wrapping_app() -> App {
        let text = (0..80)
            .map(|_| "x".repeat(40))
            .collect::<Vec<_>>()
            .join("\n");
        let mut app = App::new(&[], false);
        app.config.word_wrap = true;
        app.config.tab_size = 4;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&text, None);
        app.editor_visible_lines.set(20);
        app.editor_visible_width.set(20);
        let b = app.active_buffer_mut();
        b.visible_lines = 20;
        b.visible_width = 20;
        b.word_wrap = true;
        b.tab_size = 4;
        b.scroll_offset = (40, 0);
        app
    }

    #[test]
    fn wrap_click_in_viewport_does_not_move_scroll() {
        let mut app = wrapping_app();
        let scroll_before = app.active_buffer().scroll_offset.0;
        // Content col 0 is terminal x = GUTTER_WIDTH. Editor y 10 → screen row 50.
        let y = crate::ui::layout::HEADER_ROWS + 10;
        handle_mouse(
            left_down(crate::buffer::Buffer::GUTTER_WIDTH as u16, y),
            &mut app,
        );
        assert_eq!(
            app.active_buffer().scroll_offset.0,
            scroll_before,
            "click inside a wrapped viewport must not jump the page"
        );
        let layout = crate::wrap::compute_layout(
            &app.active_buffer().rope,
            0,
            app.active_buffer().line_count(),
            20,
            4,
        );
        let cursor_row = crate::wrap::screen_row_of_byte(
            &layout,
            &app.active_buffer().rope,
            0,
            app.active_buffer().cursor,
        );
        assert_eq!(cursor_row, 50, "caret must land on the clicked screen row");
    }

    #[test]
    fn unwrap_click_in_viewport_does_not_move_scroll() {
        let text = (0..200)
            .map(|i| format!("line{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut app = App::new(&[], false);
        app.config.word_wrap = false;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&text, None);
        app.editor_visible_lines.set(20);
        let b = app.active_buffer_mut();
        b.visible_lines = 20;
        b.word_wrap = false;
        b.scroll_offset = (40, 0);
        let y = crate::ui::layout::HEADER_ROWS + 10;
        handle_mouse(
            left_down(crate::buffer::Buffer::GUTTER_WIDTH as u16, y),
            &mut app,
        );
        assert_eq!(app.active_buffer().scroll_offset.0, 40);
        assert_eq!(app.active_buffer().cursor_position().0, 50);
    }

    #[test]
    fn hardware_cursor_hidden_when_view_row_past_viewport() {
        let mut app = App::new(&[], false);
        app.config.word_wrap = false;
        app.editor_visible_lines.set(20);
        let b = app.active_buffer_mut();
        b.visible_lines = 20;
        b.word_wrap = false;
        // Empty/untitled buffer: cursor in view → Some.
        assert!(compute_cursor_position(&app).is_some());
        // Cursor below the viewport: view_row 25 >= vis 20 → None (not status bar).
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(
            &(0..30)
                .map(|i| format!("L{i}"))
                .collect::<Vec<_>>()
                .join("\n"),
            None,
        );
        app.active_buffer_mut().cursor = app.active_buffer().rope.line_to_byte(25);
        app.active_buffer_mut().scroll_offset = (0, 0);
        app.editor_visible_lines.set(20);
        assert_eq!(
            compute_cursor_position(&app),
            None,
            "caret below the editor must hide, not paint on the status bar"
        );
    }

    #[test]
    fn hardware_cursor_hidden_when_wrap_view_row_past_viewport() {
        let mut app = wrapping_app();
        app.active_buffer_mut().scroll_offset = (0, 0);
        let layout = crate::wrap::compute_layout(
            &app.active_buffer().rope,
            0,
            app.active_buffer().line_count(),
            20,
            4,
        );
        // Screen row 25 with vis 20 → view_row 25 >= vis → None.
        let target = crate::wrap::byte_of_screen_row(&layout, &app.active_buffer().rope, 0, 25, 0);
        app.active_buffer_mut().cursor = target;
        assert_eq!(
            compute_cursor_position(&app),
            None,
            "wrapped caret below the editor must hide, not paint on the status bar"
        );
    }

    #[test]
    fn hardware_cursor_y_is_inside_editor_for_last_visible_row() {
        let mut app = App::new(&[], false);
        app.config.word_wrap = false;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(
            &(0..30)
                .map(|i| format!("L{i}"))
                .collect::<Vec<_>>()
                .join("\n"),
            None,
        );
        app.editor_visible_lines.set(20);
        let b = app.active_buffer_mut();
        b.scroll_offset = (10, 0);
        b.cursor = b.rope.line_to_byte(29); // last visible row: view_row = 19
        let (_x, y) = compute_cursor_position(&app).expect("last visible row is on-screen");
        let last_editor_y = crate::ui::layout::HEADER_ROWS + 19;
        assert_eq!(y, last_editor_y);
        // Status bar is HEADER_ROWS + vis; cursor must be strictly above it.
        assert!(y < crate::ui::layout::HEADER_ROWS + 20);
    }

    fn long_line_app() -> App {
        let mut app = App::new(&[], false);
        app.config.word_wrap = false;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&"x".repeat(80), None);
        app.editor_visible_lines.set(20);
        // Viewport must be narrower than the 80-char line (overflow) but wide
        // enough that the click at column 20 lands on the track
        // (`GUTTER_WIDTH + visible_width`).
        app.editor_visible_width.set(40);
        app.editor_hscrollbar_visible.set(true);
        let b = app.active_buffer_mut();
        b.visible_lines = 20;
        b.visible_width = 40;
        b.word_wrap = false;
        b.refresh_max_line_width();
        b.scroll_offset = (0, 0);
        app
    }

    #[test]
    fn hscrollbar_click_pans_and_does_not_move_cursor() {
        let mut app = long_line_app();
        let cursor_before = app.active_buffer().cursor;
        // Bar row is HEADER + vis. Tests set vis=20 as *content* height.
        let y = crate::ui::layout::HEADER_ROWS + 20;
        handle_mouse(left_down(20, y), &mut app);
        assert!(app.hscrollbar_drag_active);
        assert!(!app.mouse_drag_active);
        assert_eq!(app.active_buffer().cursor, cursor_before);
        assert!(app.active_buffer().scroll_offset.1 > 0);
    }

    #[test]
    fn hscrollbar_hidden_under_wrap() {
        let mut app = long_line_app();
        app.config.word_wrap = true;
        app.editor_hscrollbar_visible.set(false);
        let y = crate::ui::layout::HEADER_ROWS + 20;
        handle_mouse(left_down(20, y), &mut app);
        assert!(!app.hscrollbar_drag_active);
        assert_eq!(app.active_buffer().scroll_offset.1, 0);
    }

    #[test]
    fn hardware_cursor_x_stays_in_text_area_at_eol_when_hscroll_clamped() {
        let mut app = App::new(&[], false);
        app.config.word_wrap = false;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&"x".repeat(80), None);
        app.editor_visible_lines.set(20);
        app.editor_visible_width.set(10);
        let b = app.active_buffer_mut();
        b.visible_lines = 20;
        b.visible_width = 10;
        b.word_wrap = false;
        b.refresh_max_line_width();
        b.cursor = b.rope.len_bytes();
        b.ensure_cursor_horizontally_visible();
        b.clamp_hscroll();
        let (screen_x, _y) =
            compute_cursor_position(&app).expect("EOL caret should stay in the text area");
        let vis_w = app.editor_visible_width.get();
        assert!(
            screen_x < crate::buffer::Buffer::GUTTER_WIDTH as u16 + vis_w as u16,
            "hardware cursor must stay left of the v-bar; got screen_x={screen_x}"
        );
    }

    #[test]
    fn hscrollbar_right_end_reaches_max_hscroll_and_keeps_eol_caret() {
        let mut app = long_line_app();
        let rect = editor_hscrollbar_rect(&app).expect("hbar visible");
        let end_x = rect.x + rect.width.saturating_sub(1);
        let y = crate::ui::layout::HEADER_ROWS + app.editor_visible_lines.get() as u16;
        handle_mouse(left_down(end_x, y), &mut app);
        app.active_buffer_mut().refresh_max_line_width();
        assert_eq!(
            app.active_buffer().scroll_offset.1,
            app.active_buffer().max_hscroll(),
            "→ cap must reach max_hscroll so the thumb matches End"
        );

        // Cursor at EOF, then the same bar-end jump, must keep the hardware caret.
        let mut app = long_line_app();
        {
            let buf = app.active_buffer_mut();
            buf.cursor = buf.rope.len_bytes();
            buf.ensure_cursor_horizontally_visible();
            buf.clamp_hscroll();
        }
        let rect = editor_hscrollbar_rect(&app).expect("hbar visible");
        let end_x = rect.x + rect.width.saturating_sub(1);
        let target = hscrollbar_target_for_col(&app, end_x).expect("end cell maps");
        {
            let buf = app.active_buffer_mut();
            buf.scroll_offset.1 = target;
            buf.clamp_hscroll();
        }
        let (screen_x, _y) =
            compute_cursor_position(&app).expect("EOL caret still visible at bar end");
        let vis_w = app.active_buffer().visible_width.max(1);
        assert!(
            screen_x < crate::buffer::Buffer::GUTTER_WIDTH as u16 + vis_w as u16,
            "hardware cursor must stay left of the v-bar; got screen_x={screen_x}"
        );
    }

    #[test]
    fn hscrollbar_row_is_above_status_with_line_glyphs_to_the_right_edge() {
        // 1 header + 10 editor + 1 status. Long line forces the h-bar, which
        // must occupy the last editor row (not the status row) and meet the
        // vertical bar's column with `┘`.
        let backend = TestBackend::new(80, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(&[], false);
        app.config.word_wrap = false;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&"x".repeat(200), None);
        terminal.draw(|f| ui(f, &mut app)).unwrap();
        let buf = terminal.backend().buffer();
        let status_y = 11u16;
        let hbar_y = 10u16;

        for x in 0..80u16 {
            let ch = buf[(x, status_y)].symbol();
            assert!(
                !["▄", "▁", "█", "─", "━", "┘"].contains(&ch),
                "status row must not carry h-bar glyphs, found {ch:?} at x={x}"
            );
        }

        let mut saw_track = false;
        for x in 0..80u16 {
            let ch = buf[(x, hbar_y)].symbol();
            assert_ne!(ch, "█", "full-cell block on h-bar at x={x}");
            assert_ne!(ch, "▄", "lower-half block on h-bar at x={x}");
            assert_ne!(ch, "▁", "lower-eighth block on h-bar at x={x}");
            if ch == "─" || ch == "━" || ch == "←" || ch == "┘" {
                saw_track = true;
            }
        }
        assert!(saw_track, "h-bar row should contain line glyphs");
        assert_eq!(
            buf[(79, hbar_y)].symbol(),
            "┘",
            "right edge must join the vertical bar column"
        );
        assert!(
            app.editor_hscrollbar_visible.get(),
            "long unwrapped line must show the h-bar"
        );
    }

    #[test]
    fn hidden_line_numbers_paint_text_at_column_zero() {
        let backend = TestBackend::new(80, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(&[], false);
        app.config.show_line_numbers = false;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str("HELLO", None);
        terminal.draw(|f| ui(f, &mut app)).unwrap();
        let buf = terminal.backend().buffer();
        let y = crate::ui::layout::HEADER_ROWS;
        assert_eq!(
            editor_cell(buf, 0, y),
            "H",
            "first text column must occupy x=0 when the gutter is hidden"
        );
        assert_eq!(app.editor_visible_width.get(), 79); // 80 - vbar 1, no gutter
    }

    #[test]
    fn shown_line_numbers_keep_six_column_gutter() {
        let backend = TestBackend::new(80, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(&[], false);
        app.config.show_line_numbers = true;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str("HELLO", None);
        terminal.draw(|f| ui(f, &mut app)).unwrap();
        let buf = terminal.backend().buffer();
        let y = crate::ui::layout::HEADER_ROWS;
        assert_eq!(editor_cell(buf, 3, y), "1");
        assert_eq!(editor_cell(buf, 4, y), "|");
        assert_eq!(editor_cell(buf, 6, y), "H");
        assert_eq!(app.editor_visible_width.get(), 73); // 80 - gutter 6 - vbar 1
    }

    #[test]
    fn hardware_cursor_x_tracks_live_gutter_width() {
        let mut app = App::new(&[], false);
        app.config.word_wrap = false;
        app.config.show_line_numbers = true;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str("HELLO", None);
        app.editor_visible_lines.set(20);
        app.editor_visible_width.set(40);
        let (x_on, _) = compute_cursor_position(&app).expect("caret in view");
        assert_eq!(x_on, Buffer::GUTTER_WIDTH as u16);

        app.config.show_line_numbers = false;
        let (x_off, _) = compute_cursor_position(&app).expect("caret in view");
        assert_eq!(x_off, 0);
    }

    #[test]
    fn click_at_column_zero_places_caret_when_gutter_hidden() {
        let mut app = App::new(&[], false);
        app.config.show_line_numbers = false;
        app.config.word_wrap = false;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str("HELLO", None);
        app.active_buffer_mut().cursor = 5; // not already at col 0
        app.editor_visible_lines.set(20);
        let y = crate::ui::layout::HEADER_ROWS;
        handle_mouse(left_down(0, y), &mut app);
        assert_eq!(
            app.active_buffer().cursor_position(),
            (0, 0),
            "x=0 is the first text column when line numbers are hidden"
        );
    }

    #[test]
    fn wrap_continuation_has_no_indent_when_gutter_hidden() {
        // Long unwrapped-by-words line of A's. With no gutter the first wrapped
        // continuation row must start at x=0, not x=6.
        let backend = TestBackend::new(40, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(&[], false);
        app.config.show_line_numbers = false;
        app.config.word_wrap = true;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&"A".repeat(80), None);
        terminal.draw(|f| ui(f, &mut app)).unwrap();
        let buf = terminal.backend().buffer();
        let y0 = crate::ui::layout::HEADER_ROWS;
        let y1 = y0 + 1;
        assert_eq!(editor_cell(buf, 0, y0), "A");
        assert_eq!(
            editor_cell(buf, 0, y1),
            "A",
            "wrapped continuation must also start at x=0 when the gutter is hidden"
        );
        assert_eq!(
            app.editor_visible_width.get(),
            39,
            "40-col terminal minus vbar, no gutter"
        );
    }

    #[test]
    fn wrap_continuation_indents_when_gutter_shown() {
        let backend = TestBackend::new(40, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(&[], false);
        app.config.show_line_numbers = true;
        app.config.word_wrap = true;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&"A".repeat(80), None);
        terminal.draw(|f| ui(f, &mut app)).unwrap();
        let buf = terminal.backend().buffer();
        let y0 = crate::ui::layout::HEADER_ROWS;
        let y1 = y0 + 1;
        assert_eq!(editor_cell(buf, 4, y0), "|");
        assert_eq!(editor_cell(buf, 6, y0), "A");
        assert_eq!(editor_cell(buf, 0, y1), " ");
        assert_eq!(editor_cell(buf, 5, y1), " ");
        assert_eq!(
            editor_cell(buf, 6, y1),
            "A",
            "wrap continuation must indent to the text column when line numbers are shown"
        );
    }

    #[test]
    fn click_in_gutter_does_not_move_caret_when_numbers_shown() {
        let mut app = App::new(&[], false);
        app.config.show_line_numbers = true;
        app.config.word_wrap = false;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str("HELLO", None);
        app.active_buffer_mut().cursor = 5;
        app.editor_visible_lines.set(20);
        let y = crate::ui::layout::HEADER_ROWS;
        handle_mouse(left_down(0, y), &mut app);
        assert_eq!(app.active_buffer().cursor_position(), (0, 5));
        handle_mouse(left_down(5, y), &mut app);
        assert_eq!(app.active_buffer().cursor_position(), (0, 5));
        handle_mouse(left_down(Buffer::GUTTER_WIDTH as u16, y), &mut app);
        assert_eq!(
            app.active_buffer().cursor_position(),
            (0, 0),
            "first text column (x=gutter) must place the caret"
        );
    }

    #[test]
    fn both_panels_on_80_shift_the_editor_and_keep_the_bar_off_the_edge() {
        let backend = TestBackend::new(80, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(&[], false);
        app.config.word_wrap = false;
        app.left_panel = Some(crate::ui::side_panel::PanelKind::Functions);
        app.right_panel = Some(crate::ui::side_panel::PanelKind::Variables);
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&"H".repeat(200), None);
        terminal.draw(|f| ui(f, &mut app)).unwrap();
        let buf = terminal.backend().buffer();
        let y = crate::ui::layout::HEADER_ROWS;
        assert_eq!(editor_cell(buf, 0, y), "F");
        assert_eq!(editor_cell(buf, 23, y), "│");
        assert_eq!(
            editor_cell(buf, 30, y),
            "H",
            "text starts after the left panel and gutter"
        );
        assert_eq!(editor_cell(buf, 57, y), "V");
        assert_eq!(app.editor_origin_x.get(), 24);
        assert_eq!(app.editor_visible_width.get(), 25); // 32 editor cols - gutter 6 - vbar
        assert_eq!(
            app.left_panel,
            Some(crate::ui::side_panel::PanelKind::Functions)
        );
        assert_eq!(
            app.right_panel,
            Some(crate::ui::side_panel::PanelKind::Variables)
        );

        let hbar_y = 10u16;
        assert_eq!(
            buf[(55, hbar_y)].symbol(),
            "┘",
            "vertical bar meets the h-bar at the editor edge, not the terminal edge"
        );
        assert_ne!(buf[(79, hbar_y)].symbol(), "┘");
    }

    #[test]
    fn narrow_window_draws_panels_narrower_until_twelve_columns_will_not_fit() {
        // 60 columns cannot hold two 24-column lists and a 24-column editor.
        // Both lists stay. The right one draws at the 12-column floor.
        let backend = TestBackend::new(60, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(&[], false);
        app.left_panel = Some(crate::ui::side_panel::PanelKind::Functions);
        app.right_panel = Some(crate::ui::side_panel::PanelKind::Variables);
        terminal.draw(|f| ui(f, &mut app)).unwrap();
        assert_eq!(
            app.left_panel,
            Some(crate::ui::side_panel::PanelKind::Functions)
        );
        assert_eq!(
            app.right_panel,
            Some(crate::ui::side_panel::PanelKind::Variables)
        );
        assert_eq!(app.format_status, None);
        assert_eq!(app.editor_origin_x.get(), 24);
        assert_eq!(app.right_panel_area.get().width, 12);

        // 40 columns still holds one list. It draws at 16, leaving the editor 24.
        let backend = TestBackend::new(40, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(&[], false);
        app.left_panel = Some(crate::ui::side_panel::PanelKind::Functions);
        terminal.draw(|f| ui(f, &mut app)).unwrap();
        assert_eq!(
            app.left_panel,
            Some(crate::ui::side_panel::PanelKind::Functions)
        );
        assert_eq!(app.editor_origin_x.get(), 16);
        assert_eq!(app.format_status, None);

        // 35 columns cannot hold a 12-column list and a 24-column editor.
        let backend = TestBackend::new(35, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(&[], false);
        app.left_panel = Some(crate::ui::side_panel::PanelKind::Functions);
        terminal.draw(|f| ui(f, &mut app)).unwrap();
        assert_eq!(app.left_panel, None);
        assert_eq!(app.format_status.as_deref(), Some("Window is too narrow"));
        assert_eq!(app.editor_origin_x.get(), 0);
    }

    #[test]
    fn project_panel_is_36_columns_and_shrinks_beside_a_list_on_80() {
        let backend = TestBackend::new(100, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(&[], false);
        app.left_panel = Some(crate::ui::side_panel::PanelKind::Project);
        app.right_panel = Some(crate::ui::side_panel::PanelKind::Variables);
        terminal.draw(|f| ui(f, &mut app)).unwrap();
        assert_eq!(
            app.left_panel,
            Some(crate::ui::side_panel::PanelKind::Project)
        );
        assert_eq!(
            app.right_panel,
            Some(crate::ui::side_panel::PanelKind::Variables)
        );
        assert_eq!(app.editor_origin_x.get(), 36);

        // Already open on 80 columns: both stay. The project tree draws at 32
        // so the variable list can keep 24 and the editor can keep 24.
        let backend = TestBackend::new(80, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(&[], false);
        app.left_panel = Some(crate::ui::side_panel::PanelKind::Project);
        app.right_panel = Some(crate::ui::side_panel::PanelKind::Variables);
        terminal.draw(|f| ui(f, &mut app)).unwrap();
        assert_eq!(
            app.left_panel,
            Some(crate::ui::side_panel::PanelKind::Project)
        );
        assert_eq!(
            app.right_panel,
            Some(crate::ui::side_panel::PanelKind::Variables)
        );
        assert_eq!(app.editor_origin_x.get(), 32);
        assert_eq!(app.left_panel_area.get().width, 32);
        assert_eq!(app.right_panel_area.get().width, 24);
        assert_eq!(app.format_status, None);
        assert_eq!(app.panel_widths.project, 36);
    }

    #[test]
    fn click_in_the_left_panel_does_not_move_the_caret() {
        let mut app = App::new(&[], false);
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str("HELLO", None);
        app.active_buffer_mut().cursor = 5;
        app.left_panel = Some(crate::ui::side_panel::PanelKind::Functions);
        app.editor_origin_x.set(24);
        app.editor_visible_width.set(25);
        app.editor_visible_lines.set(20);
        let y = crate::ui::layout::HEADER_ROWS;
        handle_mouse(left_down(0, y), &mut app);
        assert_eq!(app.active_buffer().cursor_position(), (0, 5));
        handle_mouse(left_down(24 + Buffer::GUTTER_WIDTH as u16, y), &mut app);
        assert_eq!(
            app.active_buffer().cursor_position(),
            (0, 0),
            "the first text column is origin + gutter"
        );
    }

    #[test]
    fn hardware_cursor_x_includes_the_left_panel() {
        let mut app = App::new(&[], false);
        app.config.word_wrap = false;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str("HELLO", None);
        app.editor_visible_lines.set(20);
        app.editor_visible_width.set(25);
        app.editor_origin_x.set(24);
        let (x, _) = compute_cursor_position(&app).expect("caret in view");
        assert_eq!(x, 24 + Buffer::GUTTER_WIDTH as u16);
    }

    #[test]
    fn right_panel_click_is_not_the_vertical_bar() {
        let mut app = App::new(&[], false);
        app.right_panel = Some(crate::ui::side_panel::PanelKind::Variables);
        app.editor_origin_x.set(0);
        // 56 editor columns on an 80-wide terminal: text 49, bar at column 55.
        app.editor_visible_width.set(49);
        app.editor_visible_lines.set(20);
        assert!(is_editor_vscrollbar_col(&app, 55, 1));
        assert!(!is_editor_vscrollbar_col(&app, 79, 1));
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str("HELLO", None);
        app.active_buffer_mut().cursor = 5;
        let y = crate::ui::layout::HEADER_ROWS;
        handle_mouse(left_down(79, y), &mut app);
        assert!(!app.scrollbar_drag_active);
        assert_eq!(
            app.active_buffer().cursor_position(),
            (0, 5),
            "a click in the right panel must not place the caret"
        );
    }
}

#[cfg(test)]
mod startup_tests {
    use super::{startup_from_args, Startup};

    #[test]
    fn version_flags_are_not_filenames() {
        assert_eq!(startup_from_args(["--version"]), Startup::Version);
        assert_eq!(startup_from_args(["-V"]), Startup::Version);
    }

    #[test]
    fn help_flags_are_not_filenames() {
        assert_eq!(startup_from_args(["--help"]), Startup::Help);
        assert_eq!(startup_from_args(["-h"]), Startup::Help);
    }

    #[test]
    fn help_wins_beside_a_path_and_bas2prg() {
        assert_eq!(startup_from_args(["notes.md", "--help"]), Startup::Help);
        assert_eq!(
            startup_from_args(["--bas2prg", "a.bas", "-h"]),
            Startup::Help
        );
        assert_eq!(startup_from_args(["--help", "--version"]), Startup::Help);
        assert_eq!(startup_from_args(["--version", "--help"]), Startup::Version);
    }

    #[test]
    fn double_dash_keeps_a_help_looking_filename() {
        assert_eq!(
            startup_from_args(["--", "-h"]),
            Startup::Run {
                files: vec!["-h".into()],
                idun: None,
            }
        );
        assert_eq!(
            startup_from_args(["--", "--help"]),
            Startup::Run {
                files: vec!["--help".into()],
                idun: None,
            }
        );
    }

    #[test]
    fn help_text_lists_the_options() {
        let text = super::cli_help();
        assert!(text.contains(env!("CARGO_PKG_DESCRIPTION")));
        for needle in [
            "--bas2prg",
            "--step",
            "--strip-rem",
            "-o",
            "--idun",
            "--version",
        ] {
            assert!(text.contains(needle), "{needle} missing from help");
        }
    }

    #[test]
    fn bas2prg_parses_an_input_and_an_output() {
        assert_eq!(
            startup_from_args(["--bas2prg", "a.bas"]),
            Startup::Bas2Prg {
                input: "a.bas".into(),
                output: None,
                step: 10,
                strip_rem: false,
            }
        );
        assert_eq!(
            startup_from_args([
                "--bas2prg",
                "-o",
                "b.prg",
                "--step",
                "5",
                "--strip-rem",
                "a.bas"
            ]),
            Startup::Bas2Prg {
                input: "a.bas".into(),
                output: Some("b.prg".into()),
                step: 5,
                strip_rem: true,
            }
        );
        assert_eq!(
            startup_from_args(["src/main.bas", "--bas2prg"]),
            Startup::Bas2Prg {
                input: "src/main.bas".into(),
                output: None,
                step: 10,
                strip_rem: false,
            }
        );
        assert!(matches!(
            startup_from_args(["--bas2prg", "--step", "100000000000", "a.bas"]),
            Startup::Bas2Prg {
                ref input,
                output: None,
                step,
                strip_rem: false,
            } if input == "a.bas" && step > 63999
        ));
    }

    #[test]
    fn version_still_wins_and_a_double_dash_keeps_the_name() {
        assert_eq!(
            startup_from_args(["--bas2prg", "a.bas", "--version"]),
            Startup::Version
        );
        assert_eq!(
            startup_from_args(["--", "--bas2prg"]),
            Startup::Run {
                files: vec!["--bas2prg".into()],
                idun: None,
            }
        );
        assert_eq!(
            startup_from_args(["--bas2prg"]),
            Startup::Bas2PrgUsage("give exactly one .bas file")
        );
        assert_eq!(
            startup_from_args(["--bas2prg", "a.bas", "b.bas"]),
            Startup::Bas2PrgUsage("give exactly one .bas file")
        );
        assert_eq!(
            startup_from_args(["--bas2prg", "--idun", "a.bas"]),
            Startup::Bas2PrgUsage("--idun and --no-idun do not apply to --bas2prg")
        );
        assert_eq!(
            startup_from_args(["--bas2prg", "-o"]),
            Startup::Bas2PrgUsage("-o needs a file name")
        );
        assert_eq!(
            startup_from_args(["--bas2prg", "--step", "a.bas"]),
            Startup::Bas2PrgUsage("--step takes a whole number")
        );
    }

    #[test]
    fn version_flag_wins_when_mixed_with_paths() {
        assert_eq!(
            startup_from_args(["src/main.rs", "--version"]),
            Startup::Version
        );
    }

    #[test]
    fn double_dash_keeps_a_version_looking_filename() {
        assert_eq!(
            startup_from_args(["--", "--version"]),
            Startup::Run {
                files: vec!["--version".to_string()],
                idun: None,
            }
        );
    }

    #[test]
    fn ordinary_arguments_stay_filenames() {
        assert_eq!(
            startup_from_args(["src/main.rs", "-notes.txt"]),
            Startup::Run {
                files: vec!["src/main.rs".to_string(), "-notes.txt".to_string()],
                idun: None,
            }
        );
    }

    #[test]
    fn idun_flags_are_not_filenames() {
        assert_eq!(
            startup_from_args(["--idun", "notes.txt"]),
            Startup::Run {
                files: vec!["notes.txt".into()],
                idun: Some(true),
            }
        );
        assert_eq!(
            startup_from_args(["--no-idun"]),
            Startup::Run {
                files: vec![],
                idun: Some(false),
            }
        );
        assert_eq!(
            startup_from_args(["--", "--idun"]),
            Startup::Run {
                files: vec!["--idun".into()],
                idun: None,
            }
        );
    }
}

#[cfg(test)]
mod idun_app_tests {
    use super::{
        active_is_basic, any_modal_open, apply_bracketed_paste, bottom_bar_rows,
        compute_cursor_position, desktop_ctrl_g, editor_ctrl_a, handle_goto_key, idun_ctrl,
        idun_focus_cursor, App,
    };
    use crossterm::event::KeyCode;

    #[test]
    fn idun_app_wraps_and_uses_the_ansi_theme_without_saving() {
        let app = App::new(&[], true);
        assert!(app.idun);
        assert!(app.config.word_wrap);
        assert_eq!(app.theme.name, "idun");
        assert!(!app.select_latched);
        assert!(!app.redraw_all);
    }

    #[test]
    fn idun_ctrl_l_requests_a_full_redraw() {
        let mut app = App::new(&[], true);
        assert!(idun_ctrl(&mut app, KeyCode::Char('l')));
        assert!(app.redraw_all);
        assert!(!idun_ctrl(&mut app, KeyCode::Char('q')));
    }

    #[test]
    fn idun_ctrl_t_pages_help_and_leaves_the_caret() {
        let mut app = App::new(&[], true);
        app.buffers[0].rope = ropey::Rope::from_str(&"line\n".repeat(40));
        app.show_help = true;
        assert!(idun_ctrl(&mut app, KeyCode::Char('d')));
        assert_eq!(app.help_content_scroll.0, 4);
        assert_eq!(app.active_buffer().cursor, 0);
        app.show_help = false;
        app.help_content_scroll = (0, 0);
        assert!(idun_ctrl(&mut app, KeyCode::Char('d')));
        assert_eq!(app.help_content_scroll.0, 0);
        assert!(app.active_buffer().cursor > 0);
    }

    #[test]
    fn desktop_ctrl_g_toggles_goto_and_idun_ctrl_g_opens_help() {
        let mut app = App::new(&[], false);
        assert!(desktop_ctrl_g(&mut app));
        assert!(app.goto_state.is_some());
        assert!(desktop_ctrl_g(&mut app));
        assert!(app.goto_state.is_none());

        let mut idun = App::new(&[], true);
        assert!(!desktop_ctrl_g(&mut idun));
        assert!(idun.goto_state.is_none());
        assert!(idun_ctrl(&mut idun, KeyCode::Char('g')));
        assert!(idun.show_help);
        assert!(idun.goto_state.is_none());
    }

    #[test]
    fn ctrl_a_does_nothing_while_goto_is_open() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("abc");
        app.open_goto();
        editor_ctrl_a(&mut app);
        assert!(app.active_buffer().selection.is_none());
        assert!(app.goto_state.is_some());
    }

    #[test]
    fn goto_field_keys_edit_before_a_menu_and_esc_closes() {
        let mut app = App::new(&[], false);
        app.open_goto();
        app.active_menu = Some("Tools".into());
        assert!(handle_goto_key(&mut app, KeyCode::Char('1')));
        assert!(handle_goto_key(&mut app, KeyCode::Char('2')));
        assert_eq!(app.goto_state.as_ref().unwrap().input, "12");
        assert!(!handle_goto_key(&mut app, KeyCode::Enter));
        assert!(app.goto_state.is_some());
        app.active_menu = None;
        assert!(handle_goto_key(&mut app, KeyCode::Backspace));
        assert!(handle_goto_key(&mut app, KeyCode::Backspace));
        assert!(handle_goto_key(&mut app, KeyCode::Char('2')));
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str("a\nb\n", None);
        assert!(handle_goto_key(&mut app, KeyCode::Enter));
        assert!(app.goto_state.is_none());
        assert_eq!(
            app.active_buffer().cursor,
            app.active_buffer().rope.line_to_byte(1)
        );

        app.open_goto();
        app.goto_insert_digit('3');
        assert!(handle_goto_key(&mut app, KeyCode::Backspace));
        assert!(app.goto_state.as_ref().unwrap().input.is_empty());
        assert!(handle_goto_key(&mut app, KeyCode::Esc));
        assert!(app.goto_state.is_none());
    }

    #[test]
    fn goto_paste_does_not_reach_the_buffer() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("x");
        app.open_goto();
        apply_bracketed_paste(&mut app, "a1b2");
        assert_eq!(app.goto_state.as_ref().unwrap().input, "12");
        assert_eq!(app.active_buffer().rope.to_string(), "x");
    }

    #[test]
    fn goto_bar_is_one_row_and_counts_as_modal() {
        let mut app = App::new(&[], false);
        assert_eq!(bottom_bar_rows(&app), 0);
        app.open_goto();
        assert_eq!(bottom_bar_rows(&app), 1);
        assert!(any_modal_open(&app));
        app.close_goto();
        app.toggle_find();
        assert_eq!(bottom_bar_rows(&app), 1);
        let mut idun = App::new(&[], true);
        idun.toggle_find();
        assert_eq!(bottom_bar_rows(&idun), 2);
    }

    #[test]
    fn idun_latch_extends_the_next_arrow() {
        let mut app = App::new(&[], true);
        app.active_buffer_mut().insert_char('a');
        app.active_buffer_mut().insert_char('b');
        app.active_buffer_mut().move_home(false);
        assert!(idun_ctrl(&mut app, KeyCode::Char('b')));
        assert!(app.select_latched);
        let extend = app.idun && app.select_latched;
        app.active_buffer_mut().move_cursor(1, extend);
        assert!(app.active_buffer().selection.is_some());
    }

    #[test]
    fn idun_ctrl_r_switches_to_the_next_tab() {
        let mut app = App::new(&[], true);
        app.new_tab();
        app.active = 0;
        assert_eq!(app.buffers.len(), 2);
        assert_eq!(app.active, 0);
        assert!(idun_ctrl(&mut app, KeyCode::Char('r')));
        assert_eq!(app.active, 1);
        assert!(idun_ctrl(&mut app, KeyCode::Char('r')));
        assert_eq!(app.active, 0);
    }

    #[test]
    fn idun_ctrl_r_ignored_while_file_dialog_is_open() {
        let mut app = App::new(&[], true);
        app.new_tab();
        app.active = 0;
        assert_eq!(app.active, 0);
        app.show_file_dialog(false);
        assert!(app.show_file_dialog);
        assert!(!idun_ctrl(&mut app, KeyCode::Char('r')));
        assert_eq!(app.active, 0);
    }

    #[test]
    fn idun_ctrl_p_closes_the_function_list_and_opens_the_file_menu() {
        use crate::symbols::{Symbol, SymbolKind};
        use crate::ui::side_panel::PanelKind;
        let mut app = App::new(&[], true);
        app.symbol_override = Some(vec![Symbol {
            name: "main".into(),
            kind: SymbolKind::Function,
            line: 0,
            byte: 0,
        }]);
        app.toggle_symbol_list(PanelKind::Functions);
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        assert!(idun_ctrl(&mut app, KeyCode::Char('p')));
        assert!(app.left_panel.is_none());
        assert!(app.panel_focus.is_none());
        assert_eq!(app.active_menu.as_deref(), Some("File"));
    }

    #[test]
    fn idun_menu_cursor_sits_on_the_mark() {
        let mut app = App::new(&[], true);
        app.frame_width.set(80);
        app.frame_height.set(24);
        app.active_menu = Some("File".into());
        app.menu_selected = 1;
        let (x, y) = idun_focus_cursor(&app).unwrap();
        let rect = crate::ui::header::dropdown_rect(
            ratatui::layout::Rect::new(0, 0, 80, 24),
            "File",
            true,
            active_is_basic(&app),
        );
        assert_eq!(x, rect.x + 1);
        assert_eq!(y, rect.y + 1 + 1);
    }

    #[test]
    fn idun_file_dialog_cursor_sits_on_the_first_button_mark() {
        let mut app = App::new(&[], true);
        app.frame_width.set(80);
        app.frame_height.set(24);
        app.show_file_dialog(false);
        app.file_dialog_selected = 0;
        let (x, y) = idun_focus_cursor(&app).unwrap();
        let term_area = ratatui::layout::Rect::new(0, 0, 80, 24);
        let popup = crate::ui::popups::file_dialog::file_dialog_rect(term_area, true);
        let labels = crate::ui::popups::file_dialog::button_labels(false);
        let ranges = crate::ui::button::ButtonRow::button_x_ranges(popup, &labels, app.idun);
        assert_eq!(x, ranges[0].0 - 1);
        assert_eq!(
            y,
            crate::ui::popups::file_dialog::file_dialog_button_row(popup)
        );
    }

    #[test]
    fn idun_file_dialog_cursor_sits_on_the_mark() {
        let mut app = App::new(&[], true);
        app.frame_width.set(80);
        app.frame_height.set(24);
        app.show_file_dialog(false);
        app.file_dialog_selected = 1;
        let (x, y) = idun_focus_cursor(&app).unwrap();
        let term_area = ratatui::layout::Rect::new(0, 0, 80, 24);
        let popup = crate::ui::popups::file_dialog::file_dialog_rect(term_area, true);
        let labels = crate::ui::popups::file_dialog::button_labels(false);
        let ranges = crate::ui::button::ButtonRow::button_x_ranges(popup, &labels, app.idun);
        assert_eq!(x, ranges[1].0 - 1);
        assert_eq!(
            y,
            crate::ui::popups::file_dialog::file_dialog_button_row(popup)
        );
    }

    #[test]
    fn idun_help_cursor_sits_in_the_corner() {
        let mut app = App::new(&[], true);
        app.frame_width.set(80);
        app.frame_height.set(24);
        app.open_help();
        let (x, y) = idun_focus_cursor(&app).unwrap();
        assert_eq!((x, y), (0, 23));
    }

    #[test]
    fn idun_hides_the_caret_on_a_list_and_on_the_project_picker() {
        use crate::symbols::{Symbol, SymbolKind};
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], true);
        app.editor_visible_lines.set(20);
        app.active_buffer_mut().visible_width = 40;
        assert!(compute_cursor_position(&app).is_some());
        app.symbol_override = Some(vec![Symbol {
            name: "main".into(),
            kind: SymbolKind::Function,
            line: 0,
            byte: 0,
        }]);
        app.toggle_symbol_list(PanelKind::Functions);
        assert!(compute_cursor_position(&app).is_none());
        app.close_side(Side::Left);
        app.show_project_picker();
        assert!(app.project_picker.is_some());
        assert!(compute_cursor_position(&app).is_none());
    }
}

#[cfg(test)]
mod bracketed_paste_tests {
    use super::*;

    #[test]
    fn bracketed_paste_is_one_undo() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("keep");
        apply_bracketed_paste(&mut app, "one\r\ntwo");
        assert_eq!(app.active_buffer().text(), "keepone\ntwo");
        app.undo();
        assert_eq!(app.active_buffer().text(), "keep");
        app.undo();
        assert_eq!(app.active_buffer().text(), "");
    }

    #[test]
    fn bracketed_paste_replaces_a_selection_in_one_undo() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("abcdef");
        app.active_buffer_mut().selection = Some(2..4);
        apply_bracketed_paste(&mut app, "XY");
        assert_eq!(app.active_buffer().text(), "abXYef");
        assert!(app.active_buffer().selection.is_none());
        app.undo();
        assert_eq!(app.active_buffer().text(), "abcdef");
    }

    #[test]
    fn bracketed_paste_into_find_replace_leaves_the_query() {
        let mut app = App::new(&[], false);
        app.toggle_find();
        let fs = app.find_state.as_mut().unwrap();
        fs.focus = crate::ui::find::FindFocus::Replace;
        fs.query = "old".into();
        apply_bracketed_paste(&mut app, "new\n");
        let fs = app.find_state.as_ref().unwrap();
        assert_eq!(fs.query, "old");
        assert_eq!(fs.replace, "new");
    }

    #[test]
    fn bracketed_paste_into_find_query_leaves_the_buffer() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("keep");
        app.toggle_find();
        apply_bracketed_paste(&mut app, "hello\nworld");
        assert_eq!(app.find_state.as_ref().unwrap().query, "helloworld");
        assert_eq!(app.active_buffer().text(), "keep");
    }

    #[test]
    fn bracketed_paste_in_find_command_mode_is_ignored() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("keep");
        app.toggle_find();
        app.find_state.as_mut().unwrap().focus = crate::ui::find::FindFocus::Command;
        apply_bracketed_paste(&mut app, "nope");
        assert_eq!(app.find_state.as_ref().unwrap().query, "");
        assert_eq!(app.active_buffer().text(), "keep");
    }

    #[test]
    fn bracketed_paste_while_a_menu_is_open_leaves_the_buffer() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("keep");
        app.active_menu = Some("Edit".into());
        apply_bracketed_paste(&mut app, "nope");
        assert_eq!(app.active_buffer().text(), "keep");
    }

    #[test]
    fn bracketed_paste_while_confirm_is_open_leaves_the_buffer() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("keep");
        app.show_confirm_dialog("Quit with unsaved changes?", "quit");
        apply_bracketed_paste(&mut app, "yes");
        assert!(!app.should_quit);
        assert_eq!(app.active_buffer().text(), "keep");
    }

    #[test]
    fn bracketed_paste_into_the_file_dialog_keeps_a_path() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("keep");
        app.show_file_dialog(false);
        apply_bracketed_paste(&mut app, "/tmp/a.txt\n");
        assert_eq!(app.file_path_input, "/tmp/a.txt");
        assert_eq!(app.active_buffer().text(), "keep");
    }

    #[test]
    fn bracketed_paste_into_the_save_name_field() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("keep");
        app.show_file_dialog(true);
        app.open_file_browser();
        app.browser_button_selected = crate::ui::popups::file_browser::FOCUS_FILENAME;
        app.browser_filename.clear();
        apply_bracketed_paste(&mut app, "notes.txt\n");
        assert_eq!(app.browser_filename, "notes.txt");
        assert_eq!(app.active_buffer().text(), "keep");
    }

    #[test]
    fn bracketed_paste_into_the_dictionary_field() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("keep");
        app.open_dictionary();
        app.dictionary_begin_add();
        apply_bracketed_paste(&mut app, "well-known\n");
        let draft = app
            .dictionary
            .as_ref()
            .and_then(|state| state.editor.as_ref())
            .map(|editor| editor.draft.clone())
            .unwrap_or_default();
        assert_eq!(draft, "well-known");
        assert_eq!(app.active_buffer().text(), "keep");
    }

    #[test]
    fn bracketed_paste_into_the_theme_name() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("keep");
        app.open_themes();
        themes_popup_start_edit(&mut app, true);
        apply_bracketed_paste(&mut app, "Night\n");
        let name = app
            .themes_edit
            .as_ref()
            .map(|edit| edit.name.clone())
            .unwrap_or_default();
        assert_eq!(name, "Night");
        assert_eq!(app.active_buffer().text(), "keep");
    }
}

#[cfg(test)]
mod popup_spacing_tests {
    use super::*;
    use crate::ui::popups::basic_tool::BasicToolKind;
    use crate::ui::popups::help::HelpTab;
    use crate::ui::popups::project_item::{ProjectItemState, ProjectOp};
    use ratatui::backend::TestBackend;
    use std::path::PathBuf;

    /// Every popup in the app, opened with text long enough to reach the edges.
    fn popups(idun: bool) -> Vec<(&'static str, App)> {
        let entries = || {
            (0..40)
                .map(|i| crate::ui::popups::file_browser::BrowserEntry {
                    name: format!("{}{i}.txt", "long-name-".repeat(9)),
                    is_dir: i < 2,
                    path: PathBuf::from(format!("/home/user/some/folder/file{i}.txt")),
                })
                .collect::<Vec<_>>()
        };
        let mut out: Vec<(&'static str, App)> = Vec::new();
        let mut add = |name: &'static str, open: &dyn Fn(&mut App)| {
            let mut app = App::new(&[], idun);
            open(&mut app);
            assert!(app.popup_is_open(), "{name} did not open");
            out.push((name, app));
        };
        add("confirm", &|app| {
            app.show_confirm_dialog("Quit with unsaved changes?", "quit")
        });
        add("confirm long", &|app| {
            app.show_confirm_dialog(
                "Replace the file /home/user/projects/notes/a-long-file-name.txt?",
                "x",
            )
        });
        add("reload", &|app| {
            app.reload_message = "notes.txt changed on disk. Reload it and lose your edits?".into();
            app.show_reload = true;
        });
        for op in [None, Some(ProjectOp::Copy), Some(ProjectOp::NewFolder)] {
            add("project item", &|app| {
                let item = crate::project_tree::FlatRow {
                    name: "long-name-".repeat(9),
                    path: PathBuf::from("/home/user/some/folder"),
                    is_dir: false,
                    depth: 0,
                    expanded: false,
                };
                let mut state = ProjectItemState::menu(Some(item));
                state.op = op;
                state.text = "/home/user/folder/".repeat(12);
                state.notice = "Permission denied. ".repeat(9);
                app.project_item = Some(state);
            });
        }
        for installing in [false, true] {
            add("update", &|app| {
                app.update_prompt = Some(popups::update::UpdatePrompt {
                    installing,
                    ..popups::update::UpdatePrompt::new(update::Release {
                        version: "0.10.12".into(),
                        bundle: String::new(),
                    })
                });
            });
        }
        if !idun {
            add("word count", &|app| app.compute_and_show_word_count());
        }
        add("info", &|app| {
            app.show_info_popup(
                "Format",
                format!("rustfmt failed: {}", "error text ".repeat(20)),
            )
        });
        add("configure", &|app| app.open_configure());
        add("open", &|app| app.show_file_dialog(false));
        add("save as", &|app| {
            app.show_file_dialog(true);
            app.file_path_input = "/home/user/folder/".repeat(12);
            app.file_dialog_message = "Permission denied. ".repeat(9);
        });
        add("browse", &|app| {
            app.show_file_dialog(false);
            app.open_file_browser();
            app.browser_entries = entries();
        });
        add("save browse", &|app| {
            app.show_file_dialog(true);
            app.open_file_browser();
            app.browser_entries = entries();
            app.browser_filename = "long-name-".repeat(12);
        });
        add("recent files", &|app| {
            app.show_file_dialog(false);
            app.open_file_browser();
            app.browser_mode = crate::ui::popups::file_browser::BrowserMode::Recent;
            app.browser_entries = entries()[..5].to_vec();
        });
        add("project recent", &|app| {
            app.show_project_picker();
            let state = app.project_picker.as_mut().unwrap();
            state.mode = crate::ui::popups::project_folder::PickerMode::Recent;
            state.entries = entries()[..5].to_vec();
        });
        add("project browse", &|app| {
            app.show_project_picker();
            let state = app.project_picker.as_mut().unwrap();
            state.mode = crate::ui::popups::project_folder::PickerMode::Browse;
            state.entries = entries();
        });
        add("spelling", &|app| {
            app.spelling = Some(crate::ui::popups::spelling::SpellingState {
                word: "teh".into(),
                range: 0..3,
                suggestions: vec!["the".into(), "ten".into()],
                selected: 0,
                button: 0,
                focus: crate::ui::popups::spelling::SpellingFocus::List,
                row_hover: None,
                button_hover: None,
            });
        });
        add("dictionary", &|app| {
            app.open_dictionary();
            app.dictionary.as_mut().unwrap().words = (0..40)
                .map(|i| format!("{}{i}", "word".repeat(20)))
                .collect();
        });
        add("renumber", &|app| {
            app.open_basic_tool(BasicToolKind::Renumber)
        });
        add("compile", &|app| {
            app.open_basic_tool(BasicToolKind::Compile);
            app.basic_tool.as_mut().unwrap().notice = "Line 10 is not valid. ".repeat(6);
        });
        for (name, tab) in [
            ("help shortcuts", HelpTab::Shortcuts),
            ("help languages", HelpTab::Languages),
            ("help about", HelpTab::About),
        ] {
            add(name, &|app| {
                app.open_help();
                app.help_tab = tab;
            });
        }
        if idun {
            add("idun colors", &|app| app.open_idun_colors());
        } else {
            add("themes", &|app| app.open_themes());
            add("theme editor", &|app| {
                app.open_themes();
                themes_popup_start_edit(app, true);
            });
        }
        out
    }

    fn draw(app: &mut App, w: u16, h: u16) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| ui(f, app)).unwrap();
        let buf = terminal.backend().buffer();
        (0..h)
            .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect())
            .collect()
    }

    /// Two blank columns inside the left border, or a `>` marker in them. Two
    /// on the right too, where only a scrollbar may use the outer one.
    #[test]
    fn popup_text_keeps_the_same_distance_from_both_borders() {
        for (idun, w, h) in [(false, 80, 24), (false, 130, 45), (true, 80, 24)] {
            for (name, mut app) in popups(idun) {
                let rows = draw(&mut app, w, h);
                let corner = if idun { '+' } else { '┌' };
                let top = rows.iter().position(|r| r.contains(corner)).unwrap();
                let edge: Vec<char> = rows[top].chars().collect();
                let left = edge.iter().position(|c| *c == corner).unwrap();
                let end = if idun { '+' } else { '┐' };
                let right = edge.iter().rposition(|c| *c == end).unwrap();
                for row in &rows[top + 1..] {
                    let cells: Vec<char> = row.chars().collect();
                    if !"│|".contains(cells[left]) {
                        break;
                    }
                    let lead: String = cells[left + 1..left + 3].iter().collect();
                    assert!(["  ", "> ", " >"].contains(&&*lead), "{name}: {row}");
                    assert_eq!(cells[right - 2], ' ', "{name}: {row}");
                    assert!(" ↑↓█│|#+^v".contains(cells[right - 1]), "{name}: {row}");
                }
            }
        }
    }
}
