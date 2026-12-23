// Top-level App state, event loop, high-level commands
// See Design Spec §6 data model sketch and AGENTS.md recommended structure.

use crate::buffer::Buffer;
use crate::config::Config;
use crate::config::IdunColors;
use crate::file_watch::{classify, DiskEvent, FileStamp};
use crate::idun::{apply_idun_palette, IdunPalette, IdunRole};
use crate::project_files;
use crate::project_tree::FlatRow;
use crate::syntax::SyntaxHighlighter;
use crate::theme::Theme;
use crate::ui::find::{FindFocus, FindState};
use crate::ui::popups::basic_tool::{BasicToolFocus, BasicToolKind, BasicToolState};
use crate::ui::popups::project_item::{ops_for, ProjectItemState, ProjectOp};
use crate::ui::popups::update::UpdatePrompt;
use crate::update;
use crate::utils::clipboard::ClipboardWrapper;
use ratatui::layout::Rect;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReloadChoice {
    Reload,
    Always,
    Keep,
}

#[derive(Default)] // Debug removed because SyntaxHighlighter doesn't impl it
pub struct App {
    pub buffers: Vec<Buffer>,
    pub active: usize,
    pub config: Config,
    pub theme: Theme,
    /// C64 / vt100 session. Word wrap and the ANSI theme stay in memory.
    pub idun: bool,
    pub idun_palette: IdunPalette,
    /// `word_wrap` from disk before Idun forces wrap in session memory.
    idun_disk_word_wrap: bool,
    /// Cut/copy yank buffer when `idun` (no OS clipboard).
    idun_clipboard: Option<String>,
    /// Selection latch for a keyboard without Shift+arrow. Starts false.
    pub select_latched: bool,
    /// The next draw clears the terminal, then this returns to false.
    pub redraw_all: bool,
    pub highlighter: SyntaxHighlighter,
    pub show_help: bool,
    pub clipboard: ClipboardWrapper,
    pub find_state: Option<FindState>,
    pub goto_state: Option<crate::ui::goto::GotoState>,
    pub goto_go_hover: bool,
    pub show_word_count: bool,
    pub word_count_text: String,
    pub info_popup_title: String,
    pub format_status: Option<String>,
    /// Active tab in the help popup.
    pub help_tab: crate::ui::popups::help::HelpTab,
    /// Scroll offset (row, col) for the help popup content. Used to scroll the
    /// shortcuts page when content exceeds the popup's inner height.
    pub help_content_scroll: (u16, u16),
    /// Currently open menu for dropdown ("File", "Edit", "Tools", "Settings")
    pub active_menu: Option<String>,
    // ----- Configure popup (tab size, toggles) -----
    pub show_configure: bool,
    /// Selected row index in the Configure popup (0..N_ROWS-1).
    pub configure_selected: usize,
    /// Row currently under the mouse (live hover). When set, steals the
    /// highlight from the keyboard selection so only one row is highlighted.
    pub configure_row_hover: Option<usize>,
    /// Hovered footer button in the Configure popup (0=Toggle, 1=Close).
    pub configure_button_hover: Option<usize>,
    // ----- Idun Colors popup -----
    pub show_idun_colors: bool,
    pub idun_color_row: usize,
    pub idun_color_footer: Option<usize>,
    pub idun_color_snapshot: Option<IdunPalette>,
    // ----- Themes popup -----
    pub show_themes: bool,
    /// Which screen of the Themes popup is active: list or editor.
    pub themes_mode: crate::ui::popups::themes::ThemesMode,
    /// Selected row in the Themes list (built-ins then customs).
    pub themes_selected: usize,
    /// Themes list scroll offset (rows). The list can exceed the popup height
    /// once several custom themes are installed.
    pub themes_scroll: u16,
    /// Row currently under the mouse in the Themes list.
    pub themes_list_hover: Option<usize>,
    /// Hovered footer button in the Themes list.
    pub themes_button_hover: Option<usize>,
    /// Editor-mode state (name buffer, in-progress theme, focused field, role
    /// list scroll). Populated when the user picks New/Edit; `None` in list mode.
    pub themes_edit: Option<crate::ui::popups::themes::ThemeEditState>,
    // legacy (removed): show_settings/settings_selected/settings_theme_hover
    /// Selected index in currently open dropdown menu (if any)
    pub menu_selected: usize,
    // Popup states for Sprint 2
    pub show_confirm: bool,
    pub confirm_message: String,
    pub confirm_action: Option<String>, // "close_tab", "close_tab_index", "quit" etc
    /// Set by "Replace existing file?" Yes, read once by the next Save As write.
    pub save_replace_confirmed: bool,
    /// Tab index pending an unsaved-changes confirm from a `close_tab` call.
    pub confirm_index: Option<usize>,
    pub show_file_dialog: bool,
    pub file_dialog_is_save: bool,
    pub file_path_input: String,
    pub file_dialog_message: String,
    /// Keyboard selection state for buttons
    pub file_dialog_selected: usize, // 0 = Save/Open, 1 = Cancel
    pub confirm_selected: usize, // 0 = Confirm, 1 = Cancel
    /// Button hover states (per popup)
    pub file_dialog_button_hover: Option<usize>, // 0 = Save/Open, 1 = Cancel
    pub confirm_button_hover: Option<usize>, // 0 = Confirm, 1 = Cancel
    /// External-change reload prompt. Stacks above other popups, below confirm.
    pub show_reload: bool,
    pub reload_message: String,
    pub reload_index: Option<usize>,
    /// 0 = Reload, 1 = Always, 2 = Keep.
    pub reload_selected: usize,
    pub reload_button_hover: Option<usize>,
    /// Whether this is the copy `install.sh` manages. Read once at startup,
    /// because an update deletes the file the running process came from.
    pub can_update: bool,
    /// A check or an install running on its own thread.
    pub update_job: Option<Receiver<update::Outcome>>,
    /// What the last job found, until it can be shown.
    pub update_result: Option<update::Outcome>,
    /// Set when the user asked for the running check, so that it also reports
    /// "nothing new" and errors.
    update_asked: bool,
    /// Installed during this session. The running program is still the old one.
    updated_to: Option<String>,
    pub update_prompt: Option<UpdatePrompt>,
    pub reload_queue: VecDeque<usize>,
    // ----- File browser popup state -----
    /// True while the directory-listing popup is open over the file dialog.
    pub show_file_browser: bool,
    /// Directory currently being listed.
    pub browser_cwd: std::path::PathBuf,
    /// Cached listing of `browser_cwd` (refreshed on dir change / hidden toggle).
    pub browser_entries: Vec<crate::ui::popups::file_browser::BrowserEntry>,
    /// Currently highlighted row in the listing.
    pub browser_selected: usize,
    /// Entry index currently under the mouse (live hover preview). When set,
    /// this row steals the highlight from the keyboard selection so only one
    /// row is highlighted at a time. Cleared when the mouse leaves the list.
    pub browser_list_hover: Option<usize>,
    /// Whether dotfile entries are shown.
    pub browser_show_hidden: bool,
    /// Last IO/permission error from `read_directory`, shown inline. Cleared
    /// on a successful refresh.
    pub browser_error: Option<String>,
    /// Which view the browser is showing: the live directory or the persisted
    /// recent-files list.
    pub browser_mode: crate::ui::popups::file_browser::BrowserMode,
    /// Hovered footer button index in the browser (matches `browser_footer_labels()`).
    pub browser_button_hover: Option<usize>,
    /// Keyboard-selected footer button index in the browser.
    pub browser_button_selected: usize,
    /// Remembers whether the browser was launched from Save As (true) or Open.
    pub browser_origin_is_save: bool,
    /// Save As only: filename typed in the browser Name field (not a path).
    pub browser_filename: String,
    /// Last directory used for Save As, used to pre-fill the path for subsequent saves.
    pub last_save_directory: Option<std::path::PathBuf>,
    /// Mouse position tracking
    pub last_mouse_pos: Option<(u16, u16)>,
    /// True while the left mouse button is held down in the editor area after
    /// an initial click (used to drive drag selection + edge auto-scroll).
    /// Cleared on MouseUp, on popup open, and when switching input mode.
    pub mouse_drag_active: bool,
    /// True while the left mouse button is held down over the editor scrollbar
    /// (click-to-jump / drag-to-scrub). Mutually exclusive with
    /// `mouse_drag_active`: a scrollbar press never starts a text selection.
    pub scrollbar_drag_active: bool,
    /// True while the left mouse button is held down over the editor
    /// horizontal scrollbar (click-to-jump / drag-to-scrub). Mutually
    /// exclusive with `mouse_drag_active` and `scrollbar_drag_active`.
    pub hscrollbar_drag_active: bool,
    /// Popup whose overflow scrollbar is being dragged. Separate from
    /// `scrollbar_drag_active` because the event loop clears the editor flag
    /// whenever a modal is open.
    pub popup_scrollbar_drag: Option<PopupFocus>,
    /// Set to true to exit the main loop cleanly (used by menu Quit etc.)
    pub should_quit: bool,
    /// Last known height (in lines) of the editor viewport area. Used for PgUp/PgDn and better scrolling.
    pub editor_visible_lines: std::cell::Cell<usize>,
    /// Last known width (in columns) of the editor text area (excludes gutter +
    /// scrollbar). Used by horizontal auto-scroll to follow the cursor.
    pub editor_visible_width: std::cell::Cell<usize>,
    /// Screen column where the editor rect starts (gutter, text, vertical bar).
    /// `ui()` sets this every frame. The hardware cursor and mouse clicks add it
    /// so a left panel does not shift the caret into the list.
    pub editor_origin_x: std::cell::Cell<u16>,
    /// Painted panel rects. A zero rect means that side is closed.
    pub left_panel_area: std::cell::Cell<Rect>,
    pub right_panel_area: std::cell::Cell<Rect>,
    /// Symbol list docked on the left. Session-only; not written to config.
    pub left_panel: Option<crate::ui::side_panel::PanelKind>,
    /// Symbol list docked on the right. The two lists never share a side.
    pub right_panel: Option<crate::ui::side_panel::PanelKind>,
    /// Which open list owns Up/Down, Enter, and Esc. `None` means the editor.
    /// Alt+Left and Alt+Right set this when that side already has a list.
    pub panel_focus: Option<crate::ui::side_panel::Side>,
    /// Session width of each panel kind. Not written to config.
    pub panel_widths: crate::ui::side_panel::PanelWidths,
    /// Drag on a panel's inner `│`. Separate from the list scrollbar.
    pub panel_resize_drag: Option<crate::ui::side_panel::Side>,
    pub function_nav: crate::ui::side_panel::PanelNav,
    pub variable_nav: crate::ui::side_panel::PanelNav,
    /// Buffer id last applied to each symbol list. A new id clears `free_scroll`
    /// so the next settle shows that file instead of the previous window.
    function_follow_id: Option<u64>,
    variable_follow_id: Option<u64>,
    /// Scroll drag for a list's own bar. Separate from the editor bars.
    pub panel_scrollbar_drag: Option<crate::ui::side_panel::Side>,
    /// Chosen project folder for this session. Hiding the tree does not clear it.
    /// Not written to config. Recent folders live in `config.recent_projects`.
    pub project_root: Option<PathBuf>,
    pub project_tree: Option<crate::project_tree::ProjectTree>,
    pub project_nav: crate::ui::side_panel::PanelNav,
    pub project_show_hidden: bool,
    /// Project-folder picker. `None` when it is closed. Not restored on startup.
    pub project_picker: Option<crate::ui::popups::project_folder::PickerState>,
    /// Project browser action menu or path form. `None` when it is closed.
    pub project_item: Option<ProjectItemState>,
    /// What the open delete confirmation is about.
    project_delete: Option<PathBuf>,
    pub symbol_cache: Option<crate::symbols::SymbolCache>,
    /// Tests inject definitions so the lists can jump before a scanner exists.
    #[cfg(test)]
    pub symbol_override: Option<Vec<crate::symbols::Symbol>>,
    /// Whether `ui()` reserved a row for the editor horizontal scrollbar this
    /// frame. `editor::render` reads this instead of recomputing from
    /// `buf.visible_lines` (already post-subtract).
    pub editor_hscrollbar_visible: std::cell::Cell<bool>,
    /// First visible file-tab index in the packed header strip.
    pub tab_scroll: usize,
    /// Last known header row width (columns). Used when scrolling the tab strip
    /// outside of `ui()` (e.g. click/wheel handlers).
    pub header_width: std::cell::Cell<usize>,
    /// Last frame width from `ui()`. Idun cursor geometry rebuilds popups from this.
    pub frame_width: std::cell::Cell<u16>,
    /// Last frame height from `ui()`.
    pub frame_height: std::cell::Cell<u16>,
    /// Parse-state checkpoint cache for the active buffer. `refresh_highlight_cache`
    /// ensures an overscanned window; the editor reads spans via `line_spans`.
    pub highlight_cache: crate::highlight_cache::HighlightCache,
    /// Buffer id `highlight_cache` belongs to.
    highlight_owner: Option<u64>,
    /// Caches of the other open tabs, by buffer id. Switching back to a long
    /// file then resumes from its checkpoints instead of parsing from line 0.
    parked_highlights: std::collections::HashMap<u64, crate::highlight_cache::HighlightCache>,
    /// Lazily built English dictionary. `None` until spellcheck is used.
    pub spell_engine: Option<crate::spellcheck::SpellEngine>,
    /// Misspelling ranges for the highlight window of the active buffer.
    pub spell_cache: crate::spellcheck::SpellCache,
    /// Word the caret is still composing. Paint hides it; the cache does not.
    pub spell_hold: Option<crate::spellcheck::SpellHold>,
    /// Last `(buffer id, generation)` seen by the hold. `None` until the first frame.
    pub spell_seen: Option<(u64, u64)>,
    /// Open suggestion popup. `None` when it is closed.
    pub spelling: Option<crate::ui::popups::spelling::SpellingState>,
    /// Personal-word list. `None` when it is closed. The word editor, when
    /// open, lives inside this state and is painted on top of the list.
    pub dictionary: Option<crate::ui::popups::dictionary::DictionaryState>,
    /// Renumber Lines / Compile to PRG. `None` when the dialog is closed.
    pub basic_tool: Option<BasicToolState>,
    /// 0 = primary, 1 = Cancel. `None` when the pointer is off both buttons.
    pub basic_tool_button_hover: Option<usize>,
    /// Tests point dictionary reads and writes here so they never touch the
    /// real `dictionary.txt`. `None` means the list is empty and writes fail.
    #[cfg(test)]
    pub dictionary_path_override: Option<PathBuf>,
}

/// Which centered popup currently owns input. Highest z-order wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupFocus {
    Confirm,
    Reload,
    ProjectFolder,
    FileBrowser,
    FileDialog,
    Themes,
    Configure,
    IdunColors,
    Help,
    WordCount,
    Spelling,
    Dictionary,
    BasicTool,
    Update,
    ProjectItem,
}

/// Result of a successful open. `loaded` is false when an existing tab was
/// focused. Callers warn only when `loaded && read_only`, so focusing the
/// same file again does not repeat the popup.
#[derive(Debug)]
pub struct OpenedFile {
    pub read_only: bool,
    pub loaded: bool,
}

fn idun_word_count(words: usize) -> String {
    if words == 1 {
        "1 word".to_string()
    } else {
        format!("{words} words")
    }
}

fn recent_project_entries(paths: &[String]) -> Vec<crate::ui::popups::file_browser::BrowserEntry> {
    paths
        .iter()
        .map(|stored| {
            let path = PathBuf::from(stored);
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| stored.clone());
            crate::ui::popups::file_browser::BrowserEntry {
                name,
                is_dir: true,
                path,
            }
        })
        .collect()
}

fn parse_basic_step(text: &str) -> Option<u32> {
    let step = text.parse::<u32>().ok()?;
    if (1..=63999).contains(&step) {
        Some(step)
    } else {
        None
    }
}

fn write_prg(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    crate::fs_access::write_synced(path, bytes)
}

impl App {
    #[cfg(test)]
    pub fn new(initial_files: &[String], idun: bool) -> Self {
        let (config, notice) = Config::load();
        Self::with_config(initial_files, idun, config, notice)
    }

    /// `main` loads the config once, to pick the layout, and hands it here.
    /// `config_notice` is shown in the startup notice popup.
    pub fn with_config(
        initial_files: &[String],
        idun: bool,
        mut config: Config,
        config_notice: Option<String>,
    ) -> Self {
        let idun_palette = config.idun_colors.palette();
        let mut theme = crate::themes::ThemeRegistry::load()
            .by_name(&config.theme)
            .cloned()
            .unwrap_or_default();
        let idun_disk_word_wrap = config.word_wrap;
        if idun {
            theme = Theme::idun();
            apply_idun_palette(&mut theme, &idun_palette);
            // In memory only. App::new must not call Config::save.
            config.word_wrap = true;
        }
        let mut highlighter = SyntaxHighlighter::new();
        highlighter.idun = idun;
        highlighter.palette = idun_palette;

        let mut buffers = Vec::new();
        let mut notices: Vec<String> = config_notice.into_iter().collect();
        let mut notice_title = if notices.is_empty() {
            "Word Count"
        } else {
            "Settings"
        };
        if initial_files.is_empty() {
            buffers.push(Buffer::placeholder());
        } else {
            for f in initial_files {
                let path = PathBuf::from(f);
                match std::fs::read_to_string(&path) {
                    Ok(contents) => {
                        let mut buf = Buffer::from_str(&contents, Some(path.clone()));
                        if !crate::fs_access::can_write_regular_file(&path) {
                            buf.read_only = true;
                            notices.push(crate::fs_access::read_only_message(&path));
                            if notice_title == "Word Count" {
                                notice_title = "Read-only";
                            }
                        }
                        buffers.push(buf);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        // A missing path is a new file. An existing path that
                        // cannot be read must not become an empty tab: Ctrl+S
                        // would overwrite the real bytes.
                        let mut b = Buffer::new();
                        b.set_path(path);
                        buffers.push(b);
                    }
                    Err(e) => {
                        notices.push(crate::fs_access::open_denied_message(&path, &e));
                        notice_title = "Cannot Open";
                    }
                }
            }
            if buffers.is_empty() {
                buffers.push(Buffer::placeholder());
            }
        }
        let show_open_notice = !notices.is_empty();
        let open_notice_body = notices.join("\n\n");

        Self {
            buffers,
            active: 0,
            config,
            theme,
            idun,
            idun_palette,
            idun_disk_word_wrap,
            idun_clipboard: None,
            select_latched: false,
            redraw_all: false,
            highlighter,
            show_help: false,
            clipboard: ClipboardWrapper::new(),
            find_state: None,
            goto_state: None,
            goto_go_hover: false,
            show_word_count: show_open_notice,
            word_count_text: open_notice_body,
            info_popup_title: if show_open_notice {
                notice_title.to_string()
            } else {
                "Word Count".to_string()
            },
            format_status: None,
            help_tab: crate::ui::popups::help::HelpTab::default(),
            help_content_scroll: (0, 0),
            active_menu: None,
            show_configure: false,
            configure_selected: 0,
            configure_row_hover: None,
            configure_button_hover: None,
            show_idun_colors: false,
            idun_color_row: 0,
            idun_color_footer: None,
            idun_color_snapshot: None,
            show_themes: false,
            themes_mode: crate::ui::popups::themes::ThemesMode::default(),
            themes_selected: 0,
            themes_scroll: 0,
            themes_list_hover: None,
            themes_button_hover: None,
            themes_edit: None,
            menu_selected: 0,
            show_confirm: false,
            confirm_message: String::new(),
            confirm_action: None,
            save_replace_confirmed: false,
            confirm_index: None,
            show_file_dialog: false,
            file_dialog_is_save: false,
            file_path_input: String::new(),
            file_dialog_message: String::new(),
            file_dialog_selected: 0,
            confirm_selected: 0,
            file_dialog_button_hover: None,
            confirm_button_hover: None,
            show_reload: false,
            reload_message: String::new(),
            reload_index: None,
            reload_selected: 0,
            reload_button_hover: None,
            can_update: false,
            update_job: None,
            update_result: None,
            update_asked: false,
            updated_to: None,
            update_prompt: None,
            reload_queue: VecDeque::new(),
            show_file_browser: false,
            browser_cwd: PathBuf::new(),
            browser_entries: Vec::new(),
            browser_selected: 0,
            browser_list_hover: None,
            browser_show_hidden: false,
            browser_error: None,
            browser_mode: crate::ui::popups::file_browser::BrowserMode::default(),
            browser_button_hover: None,
            browser_button_selected: 0,
            browser_origin_is_save: false,
            browser_filename: String::new(),
            last_save_directory: std::env::current_dir().ok(),
            last_mouse_pos: None,
            mouse_drag_active: false,
            scrollbar_drag_active: false,
            hscrollbar_drag_active: false,
            popup_scrollbar_drag: None,
            should_quit: false,
            editor_visible_lines: std::cell::Cell::new(20),
            editor_visible_width: std::cell::Cell::new(80),
            editor_origin_x: std::cell::Cell::new(0),
            left_panel_area: std::cell::Cell::new(Rect::default()),
            right_panel_area: std::cell::Cell::new(Rect::default()),
            left_panel: None,
            right_panel: None,
            panel_focus: None,
            panel_widths: crate::ui::side_panel::PanelWidths::default(),
            panel_resize_drag: None,
            function_nav: crate::ui::side_panel::PanelNav::default(),
            variable_nav: crate::ui::side_panel::PanelNav::default(),
            function_follow_id: None,
            variable_follow_id: None,
            panel_scrollbar_drag: None,
            project_root: None,
            project_tree: None,
            project_nav: crate::ui::side_panel::PanelNav::default(),
            project_show_hidden: false,
            project_picker: None,
            project_item: None,
            project_delete: None,
            symbol_cache: None,
            #[cfg(test)]
            symbol_override: None,
            editor_hscrollbar_visible: std::cell::Cell::new(false),
            tab_scroll: 0,
            header_width: std::cell::Cell::new(0),
            frame_width: std::cell::Cell::new(0),
            frame_height: std::cell::Cell::new(0),
            highlight_cache: crate::highlight_cache::HighlightCache::new(),
            highlight_owner: None,
            parked_highlights: std::collections::HashMap::new(),
            spell_engine: None,
            spell_cache: crate::spellcheck::SpellCache::default(),
            spell_hold: None,
            spell_seen: None,
            spelling: None,
            dictionary: None,
            basic_tool: None,
            basic_tool_button_hover: None,
            #[cfg(test)]
            dictionary_path_override: None,
        }
    }

    pub fn active_buffer(&self) -> &Buffer {
        &self.buffers[self.active]
    }

    pub fn active_buffer_mut(&mut self) -> &mut Buffer {
        &mut self.buffers[self.active]
    }

    /// Columns reserved for the line-number gutter in the current config.
    /// `Buffer::GUTTER_WIDTH` when numbers are shown, `0` when hidden so text
    /// reclaims the column (Todo-List: line-number gap).
    pub fn gutter_width(&self) -> usize {
        if self.config.show_line_numbers {
            Buffer::GUTTER_WIDTH
        } else {
            0
        }
    }

    fn buffer_supports_symbols(&self) -> bool {
        #[cfg(test)]
        if self.symbol_override.is_some() {
            return true;
        }
        crate::symbols::supports(self.active_buffer().language)
    }

    fn current_symbols(&mut self) -> Vec<crate::symbols::Symbol> {
        #[cfg(test)]
        if let Some(list) = &self.symbol_override {
            return list.clone();
        }
        let (id, generation, language, rope) = {
            let buf = self.active_buffer();
            (buf.id, buf.generation, buf.language, buf.rope.clone())
        };
        if let Some(cache) = &self.symbol_cache {
            if cache.id == id && cache.generation == generation && cache.language == language {
                return cache.symbols.clone();
            }
        }
        let symbols = crate::symbols::collect(language, &rope);
        self.symbol_cache = Some(crate::symbols::SymbolCache {
            id,
            generation,
            language,
            symbols: symbols.clone(),
        });
        symbols
    }

    fn symbols_of(
        &mut self,
        kind: crate::ui::side_panel::PanelKind,
    ) -> Vec<crate::symbols::Symbol> {
        use crate::symbols::SymbolKind;
        use crate::ui::side_panel::PanelKind;
        let want = match kind {
            PanelKind::Functions => SymbolKind::Function,
            PanelKind::Variables => SymbolKind::Variable,
            PanelKind::Project => return Vec::new(),
        };
        self.current_symbols()
            .into_iter()
            .filter(|symbol| symbol.kind == want)
            .collect()
    }

    fn nav_mut(
        &mut self,
        kind: crate::ui::side_panel::PanelKind,
    ) -> &mut crate::ui::side_panel::PanelNav {
        use crate::ui::side_panel::PanelKind;
        match kind {
            PanelKind::Functions => &mut self.function_nav,
            PanelKind::Variables => &mut self.variable_nav,
            PanelKind::Project => &mut self.project_nav,
        }
    }

    pub fn kind_on(
        &self,
        side: crate::ui::side_panel::Side,
    ) -> Option<crate::ui::side_panel::PanelKind> {
        use crate::ui::side_panel::Side;
        match side {
            Side::Left => self.left_panel,
            Side::Right => self.right_panel,
        }
    }

    fn side_of(
        &self,
        kind: crate::ui::side_panel::PanelKind,
    ) -> Option<crate::ui::side_panel::Side> {
        use crate::ui::side_panel::Side;
        if self.left_panel == Some(kind) {
            Some(Side::Left)
        } else if self.right_panel == Some(kind) {
            Some(Side::Right)
        } else {
            None
        }
    }

    fn set_side(
        &mut self,
        side: crate::ui::side_panel::Side,
        kind: Option<crate::ui::side_panel::PanelKind>,
    ) {
        use crate::ui::side_panel::Side;
        match side {
            Side::Left => self.left_panel = kind,
            Side::Right => self.right_panel = kind,
        }
    }

    pub fn list_message(&self, kind: crate::ui::side_panel::PanelKind) -> &'static str {
        use crate::ui::side_panel::PanelKind;
        if kind == PanelKind::Project {
            return "Empty folder";
        }
        if !self.buffer_supports_symbols() {
            "Not a code file"
        } else {
            match kind {
                PanelKind::Functions => "No functions",
                PanelKind::Variables => "No variables",
                PanelKind::Project => "Empty folder",
            }
        }
    }

    /// Give the keyboard to the open list on `side`.
    /// The highlight snaps to the symbol at or above the caret.
    /// Returns false when that side has no list.
    pub fn focus_side(&mut self, side: crate::ui::side_panel::Side) -> bool {
        let Some(kind) = self.kind_on(side) else {
            return false;
        };
        let already = self.panel_focus == Some(side);
        self.panel_focus = Some(side);
        if !already && kind != crate::ui::side_panel::PanelKind::Project {
            self.snap_list_to_caret(kind);
        }
        true
    }

    /// Open, focus, or close `kind`. A closed list prefers its own side and
    /// takes the other side when that one is free. Both lists never share a side.
    pub fn toggle_symbol_list(&mut self, kind: crate::ui::side_panel::PanelKind) {
        use crate::ui::side_panel::{fit_panels, Side};
        let width = self.header_width.get() as u16;
        let width = if width == 0 { 80 } else { width };

        if let Some(side) = self.side_of(kind) {
            if self.panel_focus == Some(side) {
                self.close_side(side);
            } else {
                self.focus_side(side);
            }
            return;
        }
        if !self.buffer_supports_symbols() {
            self.format_status = Some("No symbols for this file".to_string());
            return;
        }

        let preferred = kind.preferred_side();
        let other = preferred.other();
        let side = if self.kind_on(preferred).is_none() {
            preferred
        } else if self.kind_on(other).is_none() {
            other
        } else if self.idun {
            self.close_side(other);
            preferred
        } else {
            self.format_status = Some("Both sides are in use".to_string());
            return;
        };
        if self.idun {
            let opposite = side.other();
            if self.kind_on(opposite).is_some() {
                self.close_side(opposite);
            }
        }

        let mut left = self.left_panel;
        let mut right = self.right_panel;
        match side {
            Side::Left => left = Some(kind),
            Side::Right => right = Some(kind),
        }
        let fitted = fit_panels(left, right, width, self.panel_widths);
        if fitted.left != left || fitted.right != right {
            self.format_status = Some(fitted.notice.unwrap_or("Window is too narrow").to_string());
            return;
        }
        self.left_panel = fitted.left;
        self.right_panel = fitted.right;
        self.focus_side(side);
    }

    pub fn close_side(&mut self, side: crate::ui::side_panel::Side) {
        self.set_side(side, None);
        if self.panel_focus == Some(side) {
            self.panel_focus = None;
        }
        if self.panel_scrollbar_drag == Some(side) {
            self.panel_scrollbar_drag = None;
        }
        if self.panel_resize_drag == Some(side) {
            self.panel_resize_drag = None;
        }
    }

    /// Grow or shrink the focused panel by `delta` columns.
    /// The step starts from the width on screen, so a key that cannot
    /// draw a wider panel leaves the saved width alone.
    pub fn resize_focused_panel(&mut self, delta: i16) {
        use crate::ui::side_panel::{painted_widths, step_panel_cols, MIN_EDITOR_COLS};
        let Some(side) = self.panel_focus else {
            return;
        };
        let Some(kind) = self.kind_on(side) else {
            return;
        };
        let term = self.panel_width();
        let (left_w, right_w) =
            painted_widths(self.left_panel, self.right_panel, self.panel_widths, term);
        let (current, other) = match side {
            crate::ui::side_panel::Side::Left => (left_w, right_w.unwrap_or(0)),
            crate::ui::side_panel::Side::Right => (right_w, left_w.unwrap_or(0)),
        };
        let Some(current) = current else {
            return;
        };
        let room = term.saturating_sub(MIN_EDITOR_COLS).saturating_sub(other);
        let Some(next) = step_panel_cols(current, delta, room) else {
            return;
        };
        if next != current {
            self.panel_widths.set(kind, next);
        }
    }

    /// Set the panel on `side` to the column under the pointer.
    /// The editor keeps 24 columns, and the other panel keeps its drawn width.
    pub fn resize_panel_to_pointer(&mut self, side: crate::ui::side_panel::Side, mouse_x: u16) {
        use crate::ui::side_panel::{
            clamp_panel_cols, painted_widths, width_at_pointer, MIN_EDITOR_COLS,
        };
        let Some(kind) = self.kind_on(side) else {
            return;
        };
        let area = match side {
            crate::ui::side_panel::Side::Left => self.left_panel_area.get(),
            crate::ui::side_panel::Side::Right => self.right_panel_area.get(),
        };
        if area.width == 0 {
            return;
        }
        let term = self.panel_width();
        let (left_w, right_w) =
            painted_widths(self.left_panel, self.right_panel, self.panel_widths, term);
        let other = match side {
            crate::ui::side_panel::Side::Left => right_w.unwrap_or(0),
            crate::ui::side_panel::Side::Right => left_w.unwrap_or(0),
        };
        let room = term.saturating_sub(MIN_EDITOR_COLS).saturating_sub(other);
        let Some(cols) = clamp_panel_cols(width_at_pointer(side, area, mouse_x), room) else {
            return;
        };
        let painted = match side {
            crate::ui::side_panel::Side::Left => left_w,
            crate::ui::side_panel::Side::Right => right_w,
        };
        // A drag that lands on the width already on screen must keep a larger
        // saved width, so growing the window can restore it.
        if painted != Some(cols) {
            self.panel_widths.set(kind, cols);
        }
    }

    fn panel_width(&self) -> u16 {
        let width = self.header_width.get() as u16;
        if width == 0 {
            80
        } else {
            width
        }
    }

    pub fn project_flat_rows(&self) -> Vec<crate::project_tree::FlatRow> {
        self.project_tree
            .as_ref()
            .map(|tree| tree.flatten())
            .unwrap_or_default()
    }

    fn panel_row_count(&mut self, kind: crate::ui::side_panel::PanelKind) -> usize {
        use crate::ui::side_panel::PanelKind;
        match kind {
            PanelKind::Functions | PanelKind::Variables => self.symbols_of(kind).len(),
            PanelKind::Project => self.project_flat_rows().len(),
        }
    }

    pub fn project_panel_focused(&self) -> bool {
        self.panel_focus.is_some_and(|side| {
            self.kind_on(side) == Some(crate::ui::side_panel::PanelKind::Project)
        })
    }

    /// Open the folder picker unless another popup already owns input.
    pub fn show_project_picker(&mut self) {
        if self.popup_focus().is_some() {
            return;
        }
        self.config.prune_missing_recent_projects();
        let cwd = self.project_picker_start();
        let mut state = crate::ui::popups::project_folder::PickerState::recent(cwd);
        state.entries = recent_project_entries(&self.config.recent_projects);
        self.project_picker = Some(state);
    }

    fn project_picker_start(&self) -> PathBuf {
        if let Some(root) = &self.project_root {
            if root.is_dir() {
                return root.clone();
            }
        }
        if let Some(path) = self.active_buffer().path.as_ref().and_then(|p| p.parent()) {
            if path.is_dir() {
                return path.to_path_buf();
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            if home.is_dir() {
                return home;
            }
        }
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    }

    fn refill_project_picker(&mut self) {
        use crate::ui::popups::file_browser::read_directory;
        use crate::ui::popups::project_folder::PickerMode;
        let Some(state) = self.project_picker.as_ref() else {
            return;
        };
        let mode = state.mode;
        let cwd = state.cwd.clone();
        let show_hidden = state.show_hidden;
        let (entries, error) = match mode {
            PickerMode::Recent => (recent_project_entries(&self.config.recent_projects), None),
            PickerMode::Browse => match read_directory(&cwd, show_hidden) {
                Ok(entries) => (entries, None),
                Err(err) => (Vec::new(), Some(err.to_string())),
            },
        };
        if let Some(state) = self.project_picker.as_mut() {
            state.entries = entries;
            state.error = error;
            state.row_hover = None;
            if state.selected >= state.entries.len() {
                state.selected = 0;
            }
        }
    }

    pub fn project_picker_cancel(&mut self) {
        self.project_picker = None;
    }

    pub fn project_picker_key(&mut self, code: crossterm::event::KeyCode) {
        use crate::ui::popups::project_folder::{footer_labels, PickerMode, FOCUS_LIST};
        use crossterm::event::KeyCode;
        let Some(state) = self.project_picker.as_ref() else {
            return;
        };
        let mode = state.mode;
        let on_list = state.button == FOCUS_LIST;
        let button_count = footer_labels(mode).len();
        let on_button = state.button < button_count;
        if on_button {
            let delta = match code {
                KeyCode::Left | KeyCode::Up | KeyCode::Char('k') => Some(-1),
                KeyCode::Right | KeyCode::Down | KeyCode::Char('j') => Some(1),
                _ => None,
            };
            if let Some(delta) = delta {
                if let Some(state) = self.project_picker.as_mut() {
                    let len = button_count as i32;
                    state.button = (state.button as i32 + delta).rem_euclid(len) as usize;
                    state.row_hover = None;
                }
                return;
            }
        }
        match code {
            KeyCode::Esc => self.project_picker_cancel(),
            KeyCode::Up | KeyCode::Char('k') => self.project_picker_move(-1),
            KeyCode::Down | KeyCode::Char('j') => self.project_picker_move(1),
            KeyCode::Tab => {
                let labels = footer_labels(mode);
                if let Some(state) = self.project_picker.as_mut() {
                    if state.button == FOCUS_LIST {
                        state.button = 0;
                    } else if state.button + 1 >= labels.len() {
                        state.button = FOCUS_LIST;
                    } else {
                        state.button += 1;
                    }
                    state.row_hover = None;
                }
            }
            KeyCode::BackTab => {
                if let Some(state) = self.project_picker.as_mut() {
                    state.button = if state.button == FOCUS_LIST {
                        button_count.saturating_sub(1)
                    } else if state.button == 0 {
                        FOCUS_LIST
                    } else {
                        state.button - 1
                    };
                    state.row_hover = None;
                }
            }
            KeyCode::Enter => {
                if on_list {
                    self.project_picker_activate_row();
                } else if let Some(index) = self.project_picker.as_ref().map(|s| s.button) {
                    self.project_picker_activate_button(index);
                }
            }
            KeyCode::Backspace | KeyCode::Left | KeyCode::Char('h') | KeyCode::Char('-')
                if mode == PickerMode::Browse =>
            {
                self.project_picker_up();
            }
            KeyCode::Delete | KeyCode::Backspace if mode == PickerMode::Recent => {
                self.project_picker_remove_selected();
            }
            _ => {}
        }
    }

    pub fn project_picker_move_public(&mut self, delta: isize) {
        self.project_picker_move(delta);
    }

    fn project_picker_move(&mut self, delta: isize) {
        let Some(state) = self.project_picker.as_mut() else {
            return;
        };
        if state.entries.is_empty() {
            return;
        }
        let next = (state.selected as isize + delta).clamp(0, state.entries.len() as isize - 1);
        state.selected = next as usize;
    }

    fn project_picker_activate_row(&mut self) {
        use crate::ui::popups::project_folder::PickerMode;
        let Some(state) = self.project_picker.as_ref() else {
            return;
        };
        let mode = state.mode;
        let entry = state.entries.get(state.selected).cloned();
        let Some(entry) = entry else {
            return;
        };
        match mode {
            PickerMode::Recent => self.confirm_project_dir(&entry.path),
            PickerMode::Browse if entry.is_dir => {
                if let Some(state) = self.project_picker.as_mut() {
                    state.cwd = entry.path;
                    state.selected = 0;
                }
                self.refill_project_picker();
            }
            PickerMode::Browse => {}
        }
    }

    fn project_picker_activate_button(&mut self, index: usize) {
        use crate::ui::popups::project_folder::{PickerMode, FOCUS_LIST};
        let Some(mode) = self.project_picker.as_ref().map(|s| s.mode) else {
            return;
        };
        match (mode, index) {
            (PickerMode::Recent, 0) | (PickerMode::Browse, 3) => {
                let next = if mode == PickerMode::Recent {
                    PickerMode::Browse
                } else {
                    PickerMode::Recent
                };
                if let Some(state) = self.project_picker.as_mut() {
                    state.mode = next;
                    state.selected = 0;
                    state.button = FOCUS_LIST;
                }
                self.refill_project_picker();
            }
            (PickerMode::Recent, 1) => {
                self.config.clear_recent_projects();
                self.refill_project_picker();
            }
            (PickerMode::Recent, 2) | (PickerMode::Browse, 4) => self.project_picker_cancel(),
            (PickerMode::Browse, 0) => self.project_picker_up(),
            (PickerMode::Browse, 1) => {
                let cwd = self
                    .project_picker
                    .as_ref()
                    .map(|s| s.cwd.clone())
                    .unwrap_or_default();
                self.confirm_project_dir(&cwd);
            }
            (PickerMode::Browse, 2) => self.project_picker_toggle_hidden(),
            _ => {}
        }
    }

    pub fn project_picker_toggle_hidden(&mut self) {
        use crate::ui::popups::project_folder::PickerMode;
        let Some(state) = self.project_picker.as_mut() else {
            return;
        };
        if state.mode != PickerMode::Browse {
            return;
        }
        state.show_hidden = !state.show_hidden;
        self.refill_project_picker();
    }

    fn project_picker_up(&mut self) {
        let parent = self
            .project_picker
            .as_ref()
            .and_then(|s| s.cwd.parent().map(|p| p.to_path_buf()));
        let Some(parent) = parent else {
            return;
        };
        if let Some(state) = self.project_picker.as_mut() {
            state.cwd = parent;
            state.selected = 0;
        }
        self.refill_project_picker();
    }

    fn project_picker_remove_selected(&mut self) {
        let index = self.project_picker.as_ref().map(|state| state.selected);
        if let Some(index) = index {
            self.project_picker_remove_at(index);
        }
    }

    /// Drop the Recent row at `index`. The picker stays open. A removal above
    /// the keyboard row shifts `selected` so it stays on the same folder.
    /// Removing the last row leaves the highlight on the new last row.
    fn project_picker_remove_at(&mut self, index: usize) {
        use crate::ui::popups::project_folder::PickerMode;
        let path = self.project_picker.as_ref().and_then(|state| {
            if state.mode != PickerMode::Recent {
                return None;
            }
            state.entries.get(index).map(|e| e.path.clone())
        });
        let Some(path) = path else {
            return;
        };
        if !self.config.remove_recent_project(&path) {
            return;
        }
        if let Some(state) = self.project_picker.as_mut() {
            if index < state.selected {
                state.selected -= 1;
            }
            let remaining = state.entries.len().saturating_sub(1);
            if state.selected >= remaining {
                state.selected = remaining.saturating_sub(1);
            }
        }
        self.refill_project_picker();
    }

    fn confirm_project_dir(&mut self, path: &Path) {
        if let Err(err) = self.open_project_at(path) {
            if let Some(state) = self.project_picker.as_mut() {
                state.error = Some(err);
            }
        }
    }

    pub fn project_picker_click(&mut self, x: usize, y: usize, area: ratatui::layout::Rect) {
        use crate::ui::popups::project_folder::{
            footer_button_at, list_row_at, outside_popup, recent_x_is_clear, PickerMode, FOCUS_LIST,
        };
        if self.project_picker.is_none() {
            return;
        }
        let x = x as u16;
        let y = y as u16;
        if outside_popup(x, y, area, self.idun) {
            self.project_picker_cancel();
            return;
        }
        let Some(state) = self.project_picker.as_ref() else {
            return;
        };
        let mode = state.mode;
        let selected = state.selected;
        let count = state.entries.len();
        if let Some(index) = footer_button_at(x, y, area, mode, self.idun) {
            if let Some(state) = self.project_picker.as_mut() {
                state.button = index;
            }
            self.project_picker_activate_button(index);
            return;
        }
        if mode == PickerMode::Recent && recent_x_is_clear(x, area, self.idun) {
            if let Some(index) = list_row_at(y, area, selected, self.idun).filter(|&i| i < count) {
                self.project_picker_remove_at(index);
            }
            return;
        }
        if let Some(index) = list_row_at(y, area, selected, self.idun) {
            if index < count {
                if let Some(state) = self.project_picker.as_mut() {
                    state.selected = index;
                    state.button = FOCUS_LIST;
                }
                self.project_picker_activate_row();
            }
        }
    }

    /// Load `path` as the session project and show the tree. A failure leaves
    /// the current root and panels alone.
    pub fn open_project_at(&mut self, path: &Path) -> Result<(), String> {
        if !path.is_dir() {
            return Err("Cannot open that folder".to_string());
        }
        let tree = crate::project_tree::ProjectTree::load(path, self.project_show_hidden)
            .map_err(|err| format!("Cannot open that folder: {err}"))?;
        let root = tree.root.clone();
        self.config.record_recent_project(&root);
        self.project_root = Some(root);
        self.project_tree = Some(tree);
        self.project_nav = crate::ui::side_panel::PanelNav::default();
        self.project_picker = None;
        self.show_project_panel();
        Ok(())
    }

    pub fn toggle_project_browser(&mut self) {
        use crate::ui::side_panel::PanelKind;
        if self.project_root.is_none() {
            self.show_project_picker();
            return;
        }
        if let Some(side) = self.side_of(PanelKind::Project) {
            if self.panel_focus == Some(side) {
                self.close_side(side);
            } else {
                self.focus_side(side);
            }
            return;
        }
        self.show_project_panel();
    }

    /// Put the project tree on the left when it is hidden. An open tree stays
    /// on its current side. Choosing another folder does not re-fit it; the
    /// frame keeps a list that can still draw at 12 columns.
    fn show_project_panel(&mut self) {
        use crate::ui::side_panel::{fit_panels, PanelKind};
        let width = self.panel_width();
        if let Some(side) = self.side_of(PanelKind::Project) {
            self.panel_focus = Some(side);
            return;
        }
        let previous = (self.left_panel, self.right_panel, self.panel_focus);
        let fitted = fit_panels(
            Some(PanelKind::Project),
            self.right_panel,
            width,
            self.panel_widths,
        );
        let kept =
            fitted.left == Some(PanelKind::Project) || fitted.right == Some(PanelKind::Project);
        if !kept {
            self.left_panel = previous.0;
            self.right_panel = previous.1;
            self.panel_focus = previous.2;
            self.format_status = Some(fitted.notice.unwrap_or("Window is too narrow").to_string());
            return;
        }
        self.apply_project_fit(fitted);
    }

    fn apply_project_fit(&mut self, fitted: crate::ui::side_panel::Fit) {
        if let Some(notice) = fitted.notice {
            self.format_status = Some(notice.to_string());
        }
        self.left_panel = fitted.left;
        self.right_panel = fitted.right;
        if let Some(side) = self.side_of(crate::ui::side_panel::PanelKind::Project) {
            self.panel_focus = Some(side);
        } else if self
            .panel_focus
            .is_some_and(|side| self.kind_on(side).is_none())
        {
            self.panel_focus = None;
        }
    }

    pub fn activate_project_index(&mut self, index: usize) {
        use crate::project_tree::ExpandOutcome;
        let Some(row) = self.project_flat_rows().get(index).cloned() else {
            if let Some(side) = self.side_of(crate::ui::side_panel::PanelKind::Project) {
                self.panel_focus = Some(side);
            }
            return;
        };
        self.project_nav.selected = index;
        if row.is_dir {
            let outcome = self
                .project_tree
                .as_mut()
                .map(|tree| tree.toggle(&row.path));
            match outcome {
                Some(ExpandOutcome::OutsideRoot) => {
                    self.format_status = Some("That link leaves the project folder".to_string());
                }
                Some(ExpandOutcome::Loop) => {
                    self.format_status = Some("That folder is already open above".to_string());
                }
                Some(ExpandOutcome::Io(message)) => {
                    self.format_status = Some(format!("Cannot read that folder: {message}"));
                }
                _ => {}
            }
            let len = self.project_flat_rows().len();
            if len == 0 {
                self.project_nav.selected = 0;
            } else if self.project_nav.selected >= len {
                self.project_nav.selected = len - 1;
            }
            return;
        }
        match self.open_file_in_tab(&row.path) {
            Ok(opened) => {
                if opened.loaded && opened.read_only {
                    self.warn_active_read_only();
                }
                self.panel_focus = None;
            }
            Err(message) => self.show_info_popup("Cannot Open", message),
        }
    }

    pub fn reload_project_tree(&mut self) {
        let failed = self
            .project_tree
            .as_mut()
            .and_then(|tree| tree.reload().err());
        if let Some(message) = failed {
            self.format_status = Some(format!("Cannot read that folder: {message}"));
        }
        let len = self.project_flat_rows().len();
        if len == 0 {
            self.project_nav.selected = 0;
        } else if self.project_nav.selected >= len {
            self.project_nav.selected = len - 1;
        }
    }

    /// Right click in the project browser. `index` is `None` below the last
    /// row and on the header.
    pub fn open_project_menu(&mut self, index: Option<usize>) {
        let item = index.and_then(|index| self.project_flat_rows().get(index).cloned());
        if let (Some(index), Some(_)) = (index, &item) {
            self.project_nav.selected = index;
        }
        self.panel_focus = self.side_of(crate::ui::side_panel::PanelKind::Project);
        self.project_item = Some(ProjectItemState::menu(item));
    }

    /// Start an action on the selected row of the project browser.
    pub fn start_project_op(&mut self, op: ProjectOp) {
        let item = self
            .project_flat_rows()
            .get(self.project_nav.selected)
            .cloned();
        self.start_project_op_on(item, op);
    }

    /// Start row `index` of the open action menu.
    pub fn choose_project_op(&mut self, index: usize) {
        if let Some(menu) = self.project_item.take() {
            if let Some(op) = ops_for(menu.item.as_ref()).get(index) {
                self.start_project_op_on(menu.item, *op);
            }
        }
    }

    fn start_project_op_on(&mut self, item: Option<FlatRow>, op: ProjectOp) {
        if !ops_for(item.as_ref()).contains(&op) {
            self.format_status = Some(match item {
                Some(_) => "Only files can be copied".to_string(),
                None => "This folder is empty".to_string(),
            });
            return;
        }
        if op == ProjectOp::Delete {
            if let Some(row) = item {
                self.confirm_project_delete(row.path);
            }
            return;
        }
        let inside = |path: &Path| {
            let root = self.project_root.as_deref().unwrap_or(Path::new(""));
            path.strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .into_owned()
        };
        let text = match &item {
            None => String::new(),
            Some(row) if op != ProjectOp::NewFolder => inside(&row.path),
            Some(row) => {
                let dir = if row.is_dir {
                    Some(row.path.as_path())
                } else {
                    row.path.parent()
                };
                match dir.map(inside).filter(|dir| !dir.is_empty()) {
                    Some(dir) => format!("{dir}/"),
                    None => String::new(),
                }
            }
        };
        self.project_item = Some(ProjectItemState::form(item, op, text));
    }

    fn confirm_project_delete(&mut self, path: PathBuf) {
        let clip = if self.idun { '>' } else { '…' };
        let name = crate::ui::side_panel::clip_text(&file_display_name(&path), 24, clip);
        // Only the link goes when it is a link to a folder.
        let message = if path.is_dir() && !path.is_symlink() {
            format!("Delete {name} and everything inside it for good?")
        } else {
            format!("Delete {name} for good?")
        };
        self.project_delete = Some(path);
        self.show_confirm_dialog(&message, "delete_project_item");
        self.confirm_selected = 1;
    }

    fn delete_project_item(&mut self, path: &Path) {
        let name = file_display_name(path);
        self.format_status = Some(match project_files::delete_item(path) {
            Ok(()) => format!("Deleted {name}"),
            Err(err) => format!("Could not delete all of {name}: {err}"),
        });
        self.reload_project_tree();
    }

    /// Run the open form. A problem stays in the form as a notice.
    pub fn submit_project_item(&mut self) {
        let (Some(form), Some(root)) = (self.project_item.as_ref(), self.project_root.as_ref())
        else {
            return;
        };
        let op = form.op;
        let source = match op {
            Some(ProjectOp::NewFolder) => None,
            _ => form.item.as_ref().map(|row| row.path.clone()),
        };
        let result =
            project_files::destination(root, &form.text, source.as_deref()).and_then(|to| {
                match (&source, op) {
                    (Some(from), Some(ProjectOp::Move)) => self.move_project_item(from, &to),
                    (Some(from), _) => project_files::copy_file(from, &to)
                        .map(|()| (to, "Copied to"))
                        .map_err(|err| err.to_string()),
                    (None, _) => std::fs::create_dir(&to)
                        .map(|()| (to, "Created"))
                        .map_err(|err| err.to_string()),
                }
            });
        match result {
            Ok((path, done)) => {
                self.project_item = None;
                self.format_status = Some(format!("{done} {}", path.display()));
                self.select_project_path(&path);
            }
            Err(message) => {
                if let Some(form) = self.project_item.as_mut() {
                    form.notice = message;
                }
            }
        }
    }

    /// Move `from` and point the open tabs under it at their new place, so
    /// that saving does not bring the old file back.
    fn move_project_item(
        &mut self,
        from: &Path,
        to: &Path,
    ) -> Result<(PathBuf, &'static str), String> {
        let old = project_files::resolve_parent(from);
        let open: Vec<(usize, PathBuf)> = self
            .buffers
            .iter()
            .enumerate()
            .filter_map(|(index, buffer)| {
                let path = buffer.path.as_deref()?;
                // A file opened through a link is listed under the link.
                if let Ok(below) = path.strip_prefix(from) {
                    return Some((index, below.to_path_buf()));
                }
                let path = project_files::resolve_parent(path)?;
                let below = path.strip_prefix(old.as_deref()?).ok()?;
                Some((index, below.to_path_buf()))
            })
            .collect();
        project_files::move_item(from, to)?;
        for (index, below) in open {
            // Joining an empty path would leave a trailing slash.
            let path = if below.as_os_str().is_empty() {
                to.to_path_buf()
            } else {
                to.join(below)
            };
            self.buffers[index].moved_to(path);
        }
        Ok((to.to_path_buf(), "Moved to"))
    }

    fn select_project_path(&mut self, path: &Path) {
        self.reload_project_tree();
        let path = project_files::resolve_parent(path).unwrap_or_else(|| path.to_path_buf());
        if let Some(tree) = self.project_tree.as_mut() {
            tree.reveal(&path);
        }
        if let Some(index) = self
            .project_flat_rows()
            .iter()
            .position(|row| row.path == path)
        {
            self.project_nav.selected = index;
            self.project_nav.free_scroll = false;
        }
    }

    pub fn toggle_project_hidden(&mut self) {
        let on = !self.project_show_hidden;
        if let Some(tree) = self.project_tree.as_mut() {
            if let Err(message) = tree.set_show_hidden(on) {
                self.project_show_hidden = tree.show_hidden();
                self.format_status = Some(format!("Cannot read that folder: {message}"));
                return;
            }
        }
        self.project_show_hidden = on;
    }

    /// Move the panel on `from` to `to`, swapping when `to` is occupied.
    pub fn move_panel(
        &mut self,
        from: crate::ui::side_panel::Side,
        to: crate::ui::side_panel::Side,
    ) {
        if from == to {
            return;
        }
        let moving = self.kind_on(from);
        let occupant = self.kind_on(to);
        self.set_side(to, moving);
        self.set_side(from, occupant);
        self.panel_focus = moving.map(|_| to);
    }

    fn snap_list_to_caret(&mut self, kind: crate::ui::side_panel::PanelKind) {
        let line = self.active_buffer().cursor_position().0;
        let symbols = self.symbols_of(kind);
        let selected = symbols
            .iter()
            .rposition(|symbol| symbol.line <= line)
            .unwrap_or(0);
        let viewport = self
            .side_of(kind)
            .map(|side| self.list_viewport(side))
            .unwrap_or(0);
        let nav = self.nav_mut(kind);
        nav.selected = selected;
        nav.free_scroll = false;
        nav.scroll = 0;
        crate::ui::side_panel::reveal(selected, &mut nav.scroll, viewport);
    }

    pub fn sync_open_list(&mut self, kind: crate::ui::side_panel::PanelKind, viewport: usize) {
        let id = self.active_buffer().id;
        let changed = match kind {
            crate::ui::side_panel::PanelKind::Functions => {
                let changed = self.function_follow_id.is_some_and(|prev| prev != id);
                self.function_follow_id = Some(id);
                changed
            }
            crate::ui::side_panel::PanelKind::Variables => {
                let changed = self.variable_follow_id.is_some_and(|prev| prev != id);
                self.variable_follow_id = Some(id);
                changed
            }
            crate::ui::side_panel::PanelKind::Project => false,
        };
        if changed {
            self.nav_mut(kind).free_scroll = false;
        }
        let focused = self
            .side_of(kind)
            .is_some_and(|side| self.panel_focus == Some(side));
        let line = self.active_buffer().cursor_position().0;
        let symbols = self.symbols_of(kind);
        let len = symbols.len();
        if !focused && len > 0 {
            let caret = symbols
                .iter()
                .rposition(|symbol| symbol.line <= line)
                .unwrap_or(0)
                .min(len - 1);
            let nav = self.nav_mut(kind);
            if caret != nav.selected {
                nav.selected = caret;
                nav.free_scroll = false;
            }
        }
        let nav = self.nav_mut(kind);
        crate::ui::side_panel::settle(nav, len, viewport);
    }

    pub fn list_rows(
        &mut self,
        kind: crate::ui::side_panel::PanelKind,
    ) -> Vec<crate::ui::side_panel::ListRow> {
        self.symbols_of(kind)
            .into_iter()
            .map(|symbol| crate::ui::side_panel::ListRow {
                label: symbol.name,
                line_no: symbol.line + 1,
            })
            .collect()
    }

    pub fn nudge_focused_list(&mut self, delta: isize) {
        let Some(side) = self.panel_focus else {
            return;
        };
        let Some(kind) = self.kind_on(side) else {
            return;
        };
        let len = self.panel_row_count(kind);
        if len == 0 {
            return;
        }
        let viewport = self.list_viewport(side);
        let nav = self.nav_mut(kind);
        let next = (nav.selected as isize + delta).clamp(0, len as isize - 1) as usize;
        nav.selected = next;
        nav.free_scroll = false;
        crate::ui::side_panel::reveal(next, &mut nav.scroll, viewport);
    }

    pub fn activate_focused_list(&mut self) {
        let Some(side) = self.panel_focus else {
            return;
        };
        let Some(kind) = self.kind_on(side) else {
            return;
        };
        let viewport = self.list_viewport(side);
        let nav = self.nav_mut(kind);
        nav.free_scroll = false;
        let selected = nav.selected;
        crate::ui::side_panel::reveal(selected, &mut nav.scroll, viewport);
        self.activate_list_index(kind, selected);
    }

    pub fn activate_visible_row(&mut self, side: crate::ui::side_panel::Side, row: usize) {
        let Some(kind) = self.kind_on(side) else {
            return;
        };
        let index = self.nav_mut(kind).scroll + row;
        self.activate_list_index(kind, index);
    }

    fn activate_list_index(&mut self, kind: crate::ui::side_panel::PanelKind, index: usize) {
        if kind == crate::ui::side_panel::PanelKind::Project {
            self.activate_project_index(index);
            return;
        }
        let symbols = self.symbols_of(kind);
        let Some(symbol) = symbols.get(index) else {
            self.panel_focus = self.side_of(kind);
            return;
        };
        let byte = symbol.byte;
        self.nav_mut(kind).selected = index;
        self.jump_to_byte(byte);
        self.panel_focus = None;
    }

    pub fn jump_to_byte(&mut self, byte: usize) {
        let vis = self.editor_visible_lines.get().max(1);
        let wrap = self.config.word_wrap;
        let tab = self.config.tab_size;
        let buf = self.active_buffer_mut();
        buf.cursor = byte.min(buf.rope.len_bytes());
        buf.clear_selection();
        if wrap {
            buf.word_wrap = true;
            buf.tab_size = tab;
            buf.ensure_wrap_layout();
            let layout = buf
                .cached_wrap()
                .cloned()
                .expect("ensure_wrap_layout fills the wrap cache");
            buf.ensure_cursor_visible_wrapped(&layout, vis);
        } else {
            buf.ensure_cursor_visible(vis);
        }
    }

    pub fn scroll_panel(&mut self, side: crate::ui::side_panel::Side, delta: isize) {
        let Some(kind) = self.kind_on(side) else {
            return;
        };
        let len = self.panel_row_count(kind);
        let viewport = self.list_viewport(side).max(1);
        let max_scroll = len.saturating_sub(viewport);
        let nav = self.nav_mut(kind);
        let next = (nav.scroll as isize + delta).clamp(0, max_scroll as isize) as usize;
        nav.scroll = next;
        nav.free_scroll = true;
    }

    pub fn scroll_panel_to_row(&mut self, side: crate::ui::side_panel::Side, y: u16) {
        let Some(kind) = self.kind_on(side) else {
            return;
        };
        let rect = match side {
            crate::ui::side_panel::Side::Left => self.left_panel_area.get(),
            crate::ui::side_panel::Side::Right => self.right_panel_area.get(),
        };
        let geom = crate::ui::side_panel::panel_geom(rect, side, self.idun);
        let len = self.panel_row_count(kind);
        let viewport = geom.list.height as usize;
        let bar = crate::ui::scrollbar::OverflowBar {
            total: len,
            position: 0,
            viewport: viewport.max(1),
        };
        if let Some(pos) = bar.target_for_row(y, geom.scrollbar) {
            let max_scroll = len.saturating_sub(viewport.max(1));
            let nav = self.nav_mut(kind);
            nav.scroll = pos.min(max_scroll);
            nav.free_scroll = true;
        }
    }

    fn list_viewport(&self, side: crate::ui::side_panel::Side) -> usize {
        let rect = match side {
            crate::ui::side_panel::Side::Left => self.left_panel_area.get(),
            crate::ui::side_panel::Side::Right => self.right_panel_area.get(),
        };
        crate::ui::side_panel::panel_geom(rect, side, self.idun)
            .list
            .height as usize
    }

    /// Apply the current editor viewport to every buffer, clamp scroll, and
    /// fill the highlight cache for the active tab.
    ///
    /// Must run inside `ui()` *after* the layout size is known and *before*
    /// `editor::render`, so wrap math, scroll, and cache window all use the
    /// same width/height as the frame being painted (resize crash).
    pub fn apply_editor_viewport(&mut self, vis_h: usize, content_w: usize) {
        let vis_h = vis_h.max(1);
        let content_w = content_w.max(1);
        self.editor_visible_lines.set(vis_h);
        self.editor_visible_width.set(content_w);
        let wrap = self.config.word_wrap;
        let tab = self.config.tab_size;
        for b in self.buffers.iter_mut() {
            b.visible_lines = vis_h;
            b.visible_width = content_w;
            b.word_wrap = wrap;
            b.tab_size = tab;
            b.refresh_max_line_width();
            if wrap {
                b.scroll_offset.1 = 0;
            } else {
                b.clamp_hscroll();
            }
            if wrap {
                b.ensure_wrap_layout();
                let total = b
                    .cached_wrap()
                    .map(|layout| layout.total_screen_rows)
                    .unwrap_or(0);
                b.clamp_scroll_wrapped(total);
            } else {
                b.clamp_scroll(vis_h);
            }
        }
        let scroll_row = self.active_buffer().scroll_offset.0;
        if wrap {
            self.active_buffer_mut().ensure_wrap_layout();
            let (start, count) = {
                let buf = self.active_buffer();
                let layout = buf
                    .cached_wrap()
                    .expect("wrap cache filled for the viewport");
                crate::wrap::logical_window(layout, scroll_row, vis_h)
            };
            self.refresh_highlight_cache(start, count);
        } else {
            self.refresh_highlight_cache(scroll_row, vis_h);
        }
        self.sync_spell_hold(Instant::now());
        self.refresh_spell_cache();
    }

    /// Ensure the highlight cache covers the active buffer's visible window.
    ///
    fn clear_highlight_edit_flags(&mut self) {
        let buf = self.active_buffer_mut();
        buf.local_edit_from = None;
        buf.force_rehighlight = false;
    }

    /// Delegates to `HighlightCache::ensure_window_edited` with the buffer's
    /// local-edit flags, then clears those flags. A hit is a cheap no-op;
    /// otherwise fill resumes from the nearest kept parse checkpoint.
    pub fn refresh_highlight_cache(&mut self, start_line: usize, count: usize) {
        if !self.config.syntax_highlighting {
            self.highlight_cache.invalidate();
            return;
        }
        self.highlighter.palette = self.idun_palette;
        let id = self.active_buffer().id;
        if self.highlight_owner != Some(id) {
            let cache = self.parked_highlights.remove(&id).unwrap_or_default();
            let previous = std::mem::replace(&mut self.highlight_cache, cache);
            if let Some(owner) = self.highlight_owner {
                if self.buffers.iter().any(|buf| buf.id == owner) {
                    self.parked_highlights.insert(owner, previous);
                }
            }
            self.highlight_owner = Some(id);
        }
        let App {
            highlighter,
            highlight_cache,
            buffers,
            active,
            ..
        } = self;
        let buf = &buffers[*active];
        let n_lines = buf.line_count();
        let language = buf.language;
        let generation = buf.generation;
        let source = buf.id;
        let edit_from = buf.local_edit_from;
        let full = buf.force_rehighlight;
        highlight_cache.ensure_window_edited(
            highlighter,
            |i| buffers[*active].line(i),
            n_lines,
            start_line,
            count,
            language,
            generation,
            source,
            edit_from,
            full,
        );
        self.clear_highlight_edit_flags();
    }

    /// Read-only access to the highlight cache for the active buffer.
    pub fn cached_visible_spans(&self) -> &crate::highlight_cache::HighlightCache {
        &self.highlight_cache
    }

    pub fn current_theme(&self) -> &Theme {
        &self.theme
    }

    /// Switch tab (wrap around)
    pub fn switch_tab(&mut self, delta: isize) {
        if self.buffers.is_empty() {
            return;
        }
        let len = self.buffers.len() as isize;
        let new = (self.active as isize + delta).rem_euclid(len) as usize;
        self.active = new;
        self.ensure_active_tab_visible();
    }

    pub fn close_current_tab(&mut self) {
        if self.active_buffer().is_modified {
            self.show_confirm_dialog("Close tab with unsaved changes?", "close_tab");
            return;
        }
        self.remove_tab_at(self.active);
    }

    /// Close the tab at `index` (e.g. middle-click on the tab). A modified tab
    /// routes through the unsaved-changes confirm dialog; the pending index is
    /// stored in `confirm_index` so `close_confirm` removes the right buffer.
    pub fn close_tab(&mut self, index: usize) {
        if index >= self.buffers.len() {
            return;
        }
        if self.buffers[index].is_modified {
            self.show_confirm_dialog("Close tab with unsaved changes?", "close_tab_index");
            self.confirm_index = Some(index);
            return;
        }
        self.remove_tab_at(index);
    }

    /// Remove the buffer at `index` and rebalance `active`. Resets to a fresh
    /// placeholder when it is the last buffer. Shared by `close_current_tab`,
    /// `close_tab`, and the confirm-dialog routing in `close_confirm`.
    fn remove_tab_at(&mut self, index: usize) {
        if index >= self.buffers.len() {
            return;
        }
        if self.buffers.len() <= 1 {
            self.buffers[0] = Buffer::placeholder();
            self.active = 0;
            self.clear_reload_queue();
            self.ensure_active_tab_visible();
            return;
        }
        let removed = self.buffers.remove(index);
        self.parked_highlights.remove(&removed.id);
        self.remap_reload_queue_after_remove(index);
        if self.active == index {
            if self.active >= self.buffers.len() {
                self.active = self.buffers.len() - 1;
            }
        } else if self.active > index {
            self.active -= 1;
        }
        self.ensure_active_tab_visible();
    }

    fn clear_reload_queue(&mut self) {
        self.reload_queue.clear();
        self.reload_index = None;
        self.show_reload = false;
        self.reload_message.clear();
        self.reload_button_hover = None;
    }

    fn remap_reload_queue_after_remove(&mut self, removed: usize) {
        if self.reload_index == Some(removed) {
            self.reload_index = None;
            self.show_reload = false;
            self.reload_message.clear();
            self.reload_button_hover = None;
        } else if let Some(i) = self.reload_index {
            if i > removed {
                self.reload_index = Some(i - 1);
            }
        }
        let mut next = VecDeque::new();
        for i in self.reload_queue.drain(..) {
            if i == removed {
                continue;
            }
            next.push_back(if i > removed { i - 1 } else { i });
        }
        self.reload_queue = next;
    }

    pub fn new_tab(&mut self) {
        self.buffers.push(Buffer::new());
        self.active = self.buffers.len() - 1;
        self.ensure_active_tab_visible();
    }

    pub fn tab_names(&self) -> Vec<String> {
        self.buffers
            .iter()
            .map(|buf| crate::ui::header::buffer_tab_name(buf, self.idun))
            .collect()
    }

    /// Clamp `tab_scroll` to a packed window. Does **not** pull the active tab
    /// into view — that would fight `[>]` / wheel on every `ui()` frame.
    pub fn clamp_tab_strip(&mut self, header_width: usize) {
        self.header_width.set(header_width);
        if self.buffers.is_empty() {
            self.tab_scroll = 0;
            return;
        }
        let names = self.tab_names();
        let layout = crate::ui::header::layout_tab_strip(&names, header_width, self.tab_scroll);
        self.tab_scroll = layout.first_visible;
    }

    /// Pull the active tab into the packed window. Call when `active` changes,
    /// not on every draw.
    pub fn ensure_active_tab_visible(&mut self) {
        let header_width = self.header_width.get().max(1);
        if self.buffers.is_empty() {
            self.tab_scroll = 0;
            return;
        }
        let names = self.tab_names();
        let layout = crate::ui::header::layout_tab_strip(&names, header_width, self.tab_scroll);
        if self.active < layout.first_visible
            || (layout.overflowing && !layout.tabs.iter().any(|t| t.index == self.active))
        {
            self.tab_scroll = self.active;
        }
        self.clamp_tab_strip(header_width);
    }

    pub fn scroll_tab_strip(&mut self, delta: isize) {
        let width = self.header_width.get().max(1);
        let next = (self.tab_scroll as isize + delta).max(0) as usize;
        self.tab_scroll = next;
        self.clamp_tab_strip(width);
    }

    /// Write the active buffer. No path opens Save As and returns `Ok`.
    /// A write error leaves `is_modified` set and opens the info popup.
    pub fn save_current(&mut self) -> Result<(), String> {
        let Some(path) = self.active_buffer().path.clone() else {
            self.show_file_dialog(true);
            return Ok(());
        };
        if let Err(e) =
            crate::fs_access::write_synced(&path, self.active_buffer().text().as_bytes())
        {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                self.active_buffer_mut().read_only = true;
            }
            let message = crate::fs_access::save_error_message(&path, &e);
            self.show_info_popup("Cannot Save", message.clone());
            return Err(message);
        }
        let buf = self.active_buffer_mut();
        buf.mark_saved();
        buf.read_only = false;
        buf.disk_stamp = crate::file_watch::FileStamp::of(&path);
        buf.disk_gone_notified = false;
        if let Some(parent) = path.parent() {
            self.last_save_directory = Some(parent.to_path_buf());
        }
        Ok(())
    }

    pub fn copy_selection_or_line(&mut self) -> bool {
        let buf = self.active_buffer();
        let text = if let Some(sel) = &buf.selection {
            let start = sel.start.min(buf.rope.len_bytes());
            let end = sel.end.min(buf.rope.len_bytes());
            buf.rope.byte_slice(start..end).to_string()
        } else {
            // copy current line as convenience
            let (row, _) = buf.cursor_position();
            buf.line(row)
        };
        if self.idun {
            self.idun_clipboard = Some(text);
            true
        } else {
            self.clipboard.copy(&text)
        }
    }

    pub fn cut(&mut self) {
        self.copy_selection_or_line();
        if self.active_buffer().selection.is_some() {
            self.active_buffer_mut().delete();
        }
    }

    pub fn paste(&mut self) {
        let text = if self.idun {
            self.idun_clipboard.clone()
        } else {
            self.clipboard.paste()
        };
        if let Some(text) = text {
            self.active_buffer_mut().insert(&text);
        }
    }

    // --- Find & Replace (Sprint 2) ---

    pub fn toggle_find(&mut self) {
        self.goto_state = None;
        self.goto_go_hover = false;
        if self.find_state.is_some() {
            self.find_state = None;
        } else {
            let mut fs = FindState::new();
            fs.focus = FindFocus::Query;
            // seed with current selection or word if any (basic)
            if let Some(sel) = &self.active_buffer().selection {
                let start = sel.start.min(self.active_buffer().rope.len_bytes());
                let end = sel.end.min(self.active_buffer().rope.len_bytes());
                fs.query = self.active_buffer().rope.byte_slice(start..end).to_string();
            }
            self.find_state = Some(fs);
            self.update_find_matches();
        }
    }

    pub fn open_goto(&mut self) {
        self.find_state = None;
        if self.idun {
            self.close_side(crate::ui::side_panel::Side::Left);
            self.close_side(crate::ui::side_panel::Side::Right);
        } else {
            self.panel_focus = None;
        }
        if self.goto_state.is_some() {
            if let Some(state) = self.goto_state.as_mut() {
                state.rejected = false;
            }
            return;
        }
        self.goto_state = Some(crate::ui::goto::GotoState::default());
        self.goto_go_hover = false;
    }

    pub fn close_goto(&mut self) {
        self.goto_state = None;
        self.goto_go_hover = false;
    }

    pub fn toggle_goto(&mut self) {
        if self.goto_state.is_some() {
            self.close_goto();
        } else {
            self.open_goto();
        }
    }

    pub fn goto_insert_digit(&mut self, ch: char) {
        if !ch.is_ascii_digit() {
            return;
        }
        if let Some(state) = self.goto_state.as_mut() {
            state.input.push(ch);
            state.rejected = false;
        }
    }

    pub fn goto_backspace(&mut self) {
        if let Some(state) = self.goto_state.as_mut() {
            if state.input.pop().is_some() {
                state.rejected = false;
            }
        }
    }

    pub fn goto_paste_digits(&mut self, text: &str) {
        let extra: String = text.chars().filter(|ch| ch.is_ascii_digit()).collect();
        if extra.is_empty() {
            return;
        }
        if let Some(state) = self.goto_state.as_mut() {
            state.input.push_str(&extra);
            state.rejected = false;
        }
    }

    pub fn goto_submit(&mut self) {
        let Some(input) = self.goto_state.as_ref().map(|state| state.input.clone()) else {
            return;
        };
        let parsed = crate::ui::goto::parse_line(&input);
        let count = self.active_buffer().line_count();
        let Some(n) = parsed.filter(|n| *n <= count) else {
            if let Some(state) = self.goto_state.as_mut() {
                state.rejected = true;
            }
            return;
        };
        let wrap = self.config.word_wrap;
        {
            let buf = self.active_buffer_mut();
            buf.cursor = buf.rope.line_to_byte(n - 1);
            buf.clear_selection();
            buf.word_wrap = wrap;
            if wrap {
                let vis = buf.visible_lines.max(1);
                buf.with_wrap_layout(|buf, layout| buf.ensure_cursor_visible_wrapped(layout, vis));
            } else {
                let vis = buf.visible_lines.max(1);
                buf.ensure_cursor_visible(vis);
                buf.ensure_cursor_horizontally_visible();
            }
        }
        self.close_goto();
    }

    /// Toggle word wrap on/off, persist the setting, and re-sync every buffer's
    /// viewport (reset hscroll, re-clamp scroll to the new range, ensure the
    /// cursor is visible). Called by both the Alt+Z shortcut and the Tools menu
    /// item so keyboard and mouse paths stay behaviorally identical
    /// (AGENTS Core Principle 2).
    pub fn toggle_word_wrap(&mut self) {
        let on = !self.config.word_wrap;
        self.config.set_word_wrap(on);
        let w = self.editor_visible_width.get().max(1);
        let vis = self.editor_visible_lines.get().max(1);
        let tab = self.config.tab_size;
        for b in self.buffers.iter_mut() {
            b.visible_width = w;
            if on {
                // Turning wrap ON: `scroll_offset.0` becomes a screen row.
                // Reset hscroll, clamp into the wrapped range, then keep the
                // cursor visible via the wrapped (screen-row) variant. The
                // unwrapped `ensure_cursor_visible` treats `scroll_offset.0`
                // as a logical-line index and would overwrite it with a
                // logical value, corrupting the screen-row invariant
                // (final-review Important-1).
                b.scroll_offset.1 = 0;
                b.word_wrap = true;
                b.tab_size = tab;
                b.ensure_wrap_layout();
                let layout = b
                    .cached_wrap()
                    .cloned()
                    .expect("ensure_wrap_layout fills the wrap cache");
                let total = layout.total_screen_rows;
                let max = total.saturating_sub(vis);
                if b.scroll_offset.0 > max {
                    b.scroll_offset.0 = max;
                }
                b.ensure_cursor_visible_wrapped(&layout, vis);
            } else {
                // Turning wrap OFF: `scroll_offset.0` reverts to a logical
                // line index, so the unwrapped variant is correct.
                b.ensure_cursor_visible(vis);
            }
        }
    }

    pub fn update_find_input(&mut self, append: Option<char>, backspace: bool) {
        if let Some(fs) = &mut self.find_state {
            let editing_replace = fs.focus == FindFocus::Replace;
            let target = if editing_replace {
                &mut fs.replace
            } else {
                &mut fs.query
            };
            if backspace {
                target.pop();
            } else if let Some(ch) = append {
                target.push(ch);
            }
            if !editing_replace {
                // Only re-search and reset current when the query itself changes.
                // Typing in replace box should not reset navigation position.
                self.update_find_matches();
            }
        }
    }

    /// Terminal paste into the focused find field. Newlines are dropped so a
    /// multi-line clipboard stays one search string, and matches refresh once.
    pub fn paste_into_find(&mut self, text: &str) {
        let editing_replace = self
            .find_state
            .as_ref()
            .is_some_and(|fs| fs.editing_text() && fs.focus == FindFocus::Replace);
        let editing = self.find_state.as_ref().is_some_and(|fs| fs.editing_text());
        if !editing {
            return;
        }
        let extra: String = text.chars().filter(|ch| !ch.is_control()).collect();
        if extra.is_empty() {
            return;
        }
        if let Some(fs) = &mut self.find_state {
            if editing_replace {
                fs.replace.push_str(&extra);
            } else {
                fs.query.push_str(&extra);
            }
        }
        if !editing_replace {
            self.update_find_matches();
        }
    }

    pub fn update_find_matches(&mut self) {
        let text = if let Some(_fs) = &self.find_state {
            self.active_buffer().text()
        } else {
            return;
        };
        if let Some(fs) = &mut self.find_state {
            fs.matches = find_matches_in_text(
                &text,
                &fs.query,
                fs.case_sensitive,
                fs.use_regex,
                fs.whole_word,
            );
            fs.current_match = 0;
        }
    }

    pub fn find_next(&mut self) {
        let (has_matches, new_idx) = if let Some(fs) = &mut self.find_state {
            if fs.matches.is_empty() {
                (false, 0)
            } else {
                fs.current_match = (fs.current_match + 1) % fs.matches.len();
                (true, fs.current_match)
            }
        } else {
            (false, 0)
        };
        if has_matches {
            self.jump_to_match_index(new_idx);
        }
    }

    pub fn find_prev(&mut self) {
        let (has_matches, new_idx) = if let Some(fs) = &mut self.find_state {
            if fs.matches.is_empty() {
                (false, 0)
            } else {
                fs.current_match = if fs.current_match == 0 {
                    fs.matches.len() - 1
                } else {
                    fs.current_match - 1
                };
                (true, fs.current_match)
            }
        } else {
            (false, 0)
        };
        if has_matches {
            self.jump_to_match_index(new_idx);
        }
    }

    fn jump_to_match_index(&mut self, idx: usize) {
        let mrange = if let Some(fs) = &self.find_state {
            if let Some(r) = fs.matches.get(idx) {
                r.clone()
            } else {
                return;
            }
        } else {
            return;
        };
        let vis = self.editor_visible_lines.get().max(5);
        let word_wrap = self.config.word_wrap;
        let tab_size = self.config.tab_size;
        let b = self.active_buffer_mut();
        let pos = mrange.start;
        let end = mrange.end.min(b.rope.len_bytes());
        b.cursor = pos;
        b.selection = Some(pos..end);
        if word_wrap {
            b.word_wrap = true;
            b.tab_size = tab_size;
            b.ensure_wrap_layout();
            let layout = b
                .cached_wrap()
                .cloned()
                .expect("ensure_wrap_layout fills the wrap cache");
            b.ensure_cursor_visible_wrapped(&layout, vis);
            let cursor_row = crate::wrap::screen_row_of_byte(&layout, &b.rope, 0, b.cursor);
            if cursor_row < b.scroll_offset.0 || cursor_row >= b.scroll_offset.0 + vis {
                b.scroll_offset.0 = cursor_row.saturating_sub(vis / 2);
            }
            // No horizontal adjust under wrap.
        } else {
            // Use minimal ensure (from slice 1) so nav doesn't jump view unnecessarily.
            b.ensure_cursor_visible(vis);
            // If still far (e.g. initial), modest recenter with real vis.
            let (row, _) = b.cursor_position();
            if row < b.scroll_offset.0 || row >= b.scroll_offset.0 + vis {
                b.scroll_offset.0 = row.saturating_sub(vis / 2);
            }
            // Bring the match column into view horizontally (matches off the right
            // edge used to land the cursor invisibly).
            b.ensure_cursor_horizontally_visible();
        }
    }

    pub fn replace_current(&mut self) {
        let repl = match &self.find_state {
            Some(fs) => fs.replace.clone(),
            None => return,
        };
        // An empty replacement would just delete the matched word, which is
        // almost always a mistake. Treat it as a no-op instead.
        if repl.is_empty() {
            return;
        }

        // Determine target range from current selection (preferred) or matches list.
        // Read using shared borrows first.
        let active_sel = self.active_buffer().selection.clone();
        let match_ranges = self.find_state.as_ref().map(|fs| fs.matches.clone());
        let current_idx = self
            .find_state
            .as_ref()
            .map(|fs| fs.current_match)
            .unwrap_or(0);

        let (pos, end) = if let Some(sel) = &active_sel {
            let s = sel.start.min(self.active_buffer().rope.len_bytes());
            let e = sel.end.min(self.active_buffer().rope.len_bytes());
            if e > s {
                (s, e)
            } else if let Some(ranges) = &match_ranges {
                if let Some(r) = ranges.get(current_idx) {
                    let p = r.start.min(self.active_buffer().rope.len_bytes());
                    let ee = r.end.min(self.active_buffer().rope.len_bytes());
                    (p, ee)
                } else {
                    return;
                }
            } else {
                return;
            }
        } else if let Some(ranges) = &match_ranges {
            if let Some(r) = ranges.get(current_idx) {
                let p = r.start.min(self.active_buffer().rope.len_bytes());
                let ee = r.end.min(self.active_buffer().rope.len_bytes());
                (p, ee)
            } else {
                return;
            }
        } else {
            return;
        };

        let b = self.active_buffer_mut();
        if end > pos {
            b.selection = Some(pos..end);
        } else {
            b.selection = None;
        }
        b.insert(&repl); // uses push_undo + selection-replace (or insert) + adjust + modified
        self.update_find_matches();
        // Advance to next match after replace for convenience
        self.find_next();
    }

    pub fn replace_all(&mut self) {
        let fs = match &self.find_state {
            Some(fs) if !fs.query.is_empty() => fs.clone(),
            _ => return,
        };
        // An empty replacement would delete every match. Treat it as a no-op
        // to avoid an accidental delete-all.
        if fs.replace.is_empty() {
            return;
        }
        let buf = self.active_buffer_mut();
        let text = buf.text();
        let path = buf.path.clone();

        let new_text = if fs.use_regex {
            match find_regex(&fs.query, fs.case_sensitive, true) {
                Some(re) => re.replace_all(&text, fs.replace.as_str()).into_owned(),
                None => text.clone(),
            }
        } else {
            // Byte ranges, so slice the string. Ropey's remove/insert take
            // char indices and would land after any non-ASCII text.
            let matches =
                find_matches_in_text(&text, &fs.query, fs.case_sensitive, false, fs.whole_word);
            let mut out = String::with_capacity(text.len());
            let mut last = 0;
            for r in matches {
                out.push_str(&text[last..r.start]);
                out.push_str(&fs.replace);
                last = r.end;
            }
            out.push_str(&text[last..]);
            out
        };

        if new_text != text {
            buf.push_undo();
            buf.rope = ropey::Rope::from_str(&new_text);
            buf.path = path;
            buf.cursor = buf.cursor.min(buf.rope.len_bytes());
            buf.selection = None;
            buf.is_modified = true;
            buf.discard_local_edit();
            buf.bump_generation();
        }
        self.update_find_matches();
    }

    pub fn clear_find(&mut self) {
        self.find_state = None;
    }

    pub fn is_find_active(&self) -> bool {
        self.find_state.is_some()
    }

    pub fn compute_and_show_word_count(&mut self) {
        if self.popup_is_open() {
            return;
        }
        let buf = self.active_buffer();
        let text = buf.text();
        let words = text.split_whitespace().count();
        let chars = text.chars().count();
        let lines = buf.line_count();
        let selection = buf.selection.clone().map(|sel| {
            let s = sel.start.min(buf.rope.len_bytes());
            let e = sel.end.min(buf.rope.len_bytes());
            let sub = buf.rope.byte_slice(s..e).to_string();
            (sub.split_whitespace().count(), sub.chars().count())
        });
        if self.idun {
            let mut line = format!("{}, {chars} chars", idun_word_count(words));
            if let Some((sw, _sc)) = selection {
                line.push_str(", ");
                line.push_str(&idun_word_count(sw));
            }
            self.format_status = Some(line);
            return;
        }
        let mut info = format!("Words: {words}\nCharacters: {chars}\nLines: {lines}");
        if let Some((sw, sc)) = selection {
            info.push_str(&format!(
                "\n\nSelection:\n  Words: {sw}\n  Characters: {sc}"
            ));
        }
        self.info_popup_title = "Word Count".into();
        self.word_count_text = info;
        self.show_word_count = true;
    }

    pub fn show_info_popup(&mut self, title: &str, body: String) {
        if self.popup_is_open() && !self.show_word_count {
            return;
        }
        self.info_popup_title = title.to_string();
        self.word_count_text = body;
        self.show_word_count = true;
    }

    pub fn close_word_count(&mut self) {
        self.show_word_count = false;
    }

    pub fn open_menu(&mut self, name: &str) {
        if self.popup_is_open() {
            return;
        }
        if self.active_menu.as_deref() == Some(name) {
            self.active_menu = None;
            self.menu_selected = 0;
        } else {
            self.active_menu = Some(name.to_string());
            self.menu_selected = 0;
        }
    }

    pub fn close_menu(&mut self) {
        self.active_menu = None;
        self.menu_selected = 0;
    }

    /// Move the open dropdown to the next or previous header menu.
    /// No-op when no menu is open. Resets `menu_selected` because File,
    /// Edit, Tools, and Settings have different lengths.
    pub fn cycle_open_menu(&mut self, forward: bool) {
        let Some(current) = self.active_menu.as_deref() else {
            return;
        };
        let order = crate::ui::header::MENU_ORDER;
        let idx = order.iter().position(|&n| n == current).unwrap_or(0);
        let next = if forward {
            (idx + 1) % order.len()
        } else if idx == 0 {
            order.len() - 1
        } else {
            idx - 1
        };
        self.active_menu = Some(order[next].to_string());
        self.menu_selected = 0;
    }

    // ----- Configure popup -----
    pub fn open_configure(&mut self) {
        if self.popup_is_open() {
            return;
        }
        self.show_configure = true;
        self.configure_selected = 0;
        self.configure_row_hover = None;
        self.configure_button_hover = None;
        self.close_menu();
    }

    pub fn close_configure(&mut self) {
        self.show_configure = false;
    }

    // ----- Idun Colors popup -----
    pub fn open_idun_colors(&mut self) {
        if !self.idun || self.popup_is_open() {
            return;
        }
        self.idun_color_snapshot = Some(self.idun_palette);
        self.idun_color_row = 0;
        self.idun_color_footer = None;
        self.show_idun_colors = true;
        self.close_menu();
    }

    fn sync_idun_palette(&mut self) {
        apply_idun_palette(&mut self.theme, &self.idun_palette);
        self.highlighter.palette = self.idun_palette;
    }

    pub fn cancel_idun_colors(&mut self) {
        if let Some(snapshot) = self.idun_color_snapshot.take() {
            self.idun_palette = snapshot;
            self.sync_idun_palette();
        }
        self.show_idun_colors = false;
    }

    pub fn reset_idun_colors(&mut self) {
        self.idun_palette = IdunPalette::builtin();
        self.sync_idun_palette();
    }

    pub fn save_idun_colors(&mut self) {
        self.config.idun_colors = IdunColors::from_palette(self.idun_palette);
        let session_wrap = self.config.word_wrap;
        if self.idun {
            self.config.word_wrap = self.idun_disk_word_wrap;
        }
        #[cfg(not(test))]
        self.config.save();
        if self.idun {
            self.config.word_wrap = session_wrap;
        }
        self.idun_color_snapshot = None;
        self.show_idun_colors = false;
    }

    pub fn idun_colors_key(&mut self, code: crossterm::event::KeyCode) {
        use crate::ui::popups::idun_colors::{footer_labels, ROLE_ROWS};
        use crossterm::event::KeyCode;

        match code {
            KeyCode::Esc => self.cancel_idun_colors(),
            KeyCode::Tab | KeyCode::BackTab => {
                self.idun_color_footer = if self.idun_color_footer.is_some() {
                    None
                } else {
                    Some(0)
                };
            }
            KeyCode::Enter => match self.idun_color_footer {
                None => {}
                Some(0) => self.save_idun_colors(),
                Some(1) => self.reset_idun_colors(),
                Some(2) => self.cancel_idun_colors(),
                Some(_) => {}
            },
            KeyCode::Char('j') | KeyCode::Down => {
                if self.idun_color_footer.is_some() {
                    let i = self.idun_color_footer.unwrap();
                    self.idun_color_footer = Some((i + 1).rem_euclid(footer_labels().len()));
                } else {
                    self.idun_color_row = (self.idun_color_row + 1) % ROLE_ROWS;
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if self.idun_color_footer.is_some() {
                    let i = self.idun_color_footer.unwrap();
                    self.idun_color_footer =
                        Some((i as i32 - 1).rem_euclid(footer_labels().len() as i32) as usize);
                } else {
                    self.idun_color_row = if self.idun_color_row == 0 {
                        ROLE_ROWS - 1
                    } else {
                        self.idun_color_row - 1
                    };
                }
            }
            KeyCode::Left => {
                if let Some(i) = self.idun_color_footer {
                    self.idun_color_footer =
                        Some((i as i32 - 1).rem_euclid(footer_labels().len() as i32) as usize);
                } else {
                    let role = IdunRole::ALL[self.idun_color_row];
                    self.idun_palette.cycle(role, -1);
                    self.sync_idun_palette();
                }
            }
            KeyCode::Right => {
                if let Some(i) = self.idun_color_footer {
                    self.idun_color_footer = Some((i + 1).rem_euclid(footer_labels().len()));
                } else {
                    let role = IdunRole::ALL[self.idun_color_row];
                    self.idun_palette.cycle(role, 1);
                    self.sync_idun_palette();
                }
            }
            _ => {}
        }
    }

    /// Number of editable rows in the Configure popup. Kept in sync with
    /// `popups::configure::render`. Exposed as a shared constant so the key/mouse
    /// handlers and the renderer never drift apart.
    pub fn configure_row_count() -> usize {
        crate::ui::popups::configure::ROW_COUNT
    }

    /// Apply a change to a Configure row and persist + live-apply it.
    /// `delta` is +1/-1 for steppers (tab size) or ignored for toggles.
    /// For toggles the value is flipped regardless of `delta`.
    pub fn configure_adjust(&mut self, row: usize, delta: i32) {
        use crate::ui::popups::configure::{
            ROW_AUTO_RELOAD, ROW_CHECK_UPDATES, ROW_LINE_NUMBERS, ROW_SPELLCHECK, ROW_SYNTAX,
            ROW_TAB_SIZE, ROW_WORD_WRAP,
        };
        match row {
            ROW_TAB_SIZE => {
                // Tab size stepper (clamped 1..=8 by Config).
                let new = (self.config.tab_size as i32 + delta).clamp(1, 8) as u8;
                self.config.set_tab_size(new);
            }
            ROW_WORD_WRAP => self.toggle_word_wrap(), // handles viewport re-sync
            ROW_LINE_NUMBERS => {
                self.config
                    .set_show_line_numbers(!self.config.show_line_numbers);
            }
            ROW_AUTO_RELOAD => {
                let on = !self.config.auto_reload_all;
                self.config.set_auto_reload_all(on);
                if on {
                    let _ = self.check_external_changes();
                }
            }
            ROW_SPELLCHECK => self.toggle_spellcheck(),
            ROW_SYNTAX => self.toggle_syntax_highlighting(),
            ROW_CHECK_UPDATES => self.config.set_check_updates(!self.config.check_updates),
            _ => {}
        }
    }

    /// Settings > Check for Updates. Offers a skipped release again.
    pub fn check_for_updates(&mut self) {
        self.close_menu();
        if !self.can_update {
            self.show_info_popup(
                "Update",
                format!(
                    "This copy was not installed with install.sh, so it cannot update itself. \
                     New versions are at {}",
                    update::releases_page()
                ),
            );
            return;
        }
        if let Some(version) = &self.updated_to {
            self.show_info_popup("Update", restart_message(version));
            return;
        }
        self.update_asked = true;
        self.format_status = Some("Checking for updates...".to_string());
        if self.update_job.is_none() {
            self.update_job = Some(update::check());
        }
    }

    /// Show the result of a finished check or install. It waits until nothing
    /// is open and the keyboard is `idle`, so that a popup does not take keys
    /// meant for the text. Returns true when the screen changed.
    pub fn poll_update(&mut self, idle: bool) -> bool {
        if let Some(Ok(outcome)) = self.update_job.as_ref().map(|job| job.try_recv()) {
            self.update_job = None;
            self.update_result = Some(outcome);
        }
        let free = match self.popup_focus() {
            Some(focus) => focus == PopupFocus::Update,
            None => self.active_menu.is_none() && (idle || self.update_asked),
        };
        if !free {
            return false;
        }
        let Some(outcome) = self.update_result.take() else {
            return false;
        };
        self.update_prompt = None;
        let asked = std::mem::take(&mut self.update_asked);
        if asked {
            self.format_status = None;
        }
        match outcome {
            update::Outcome::Checked(Ok(Some(release))) => {
                if !asked && release.version == self.config.skipped_version {
                    return false;
                }
                self.update_prompt = Some(UpdatePrompt::new(release));
            }
            update::Outcome::Checked(_) if !asked => return false,
            update::Outcome::Checked(Ok(None)) => {
                self.format_status = Some(format!(
                    "rust-edit {} is the newest version",
                    update::VERSION
                ));
            }
            update::Outcome::Checked(Err(err)) => {
                self.show_info_popup("Update", format!("Could not check for updates: {err}"));
            }
            update::Outcome::Installed(Ok(release)) => {
                self.show_info_popup("Update", restart_message(&release.version));
                self.updated_to = Some(release.version);
            }
            update::Outcome::Installed(Err(err)) => self.show_info_popup(
                "Update",
                format!(
                    "The update did not finish: {err}. You can download it from {}",
                    update::releases_page()
                ),
            ),
        }
        true
    }

    /// Press a button of the update prompt.
    pub fn update_prompt_choose(&mut self, button: usize) {
        let Some(prompt) = self.update_prompt.as_mut() else {
            return;
        };
        match button {
            0 if !prompt.installing => {
                prompt.installing = true;
                prompt.button_hover = None;
                self.update_job = Some(update::install(prompt.release.clone()));
            }
            2 => {
                self.config.set_skipped_version(&prompt.release.version);
                self.update_prompt = None;
            }
            _ => self.update_prompt = None,
        }
    }

    pub fn toggle_syntax_highlighting(&mut self) {
        let on = !self.config.syntax_highlighting;
        self.config.set_syntax_highlighting(on);
        if on {
            self.spell_cache.drop_plain();
        } else {
            self.highlight_cache.invalidate();
        }
    }

    pub fn toggle_spellcheck(&mut self) {
        let on = !self.config.spellcheck;
        self.config.set_spellcheck(on);
        if !on {
            self.spell_cache.clear();
            self.spelling = None;
        }
    }

    fn refresh_spell_cache(&mut self) {
        if !self.config.spellcheck {
            self.spell_cache.clear();
            if !self.config.syntax_highlighting {
                self.clear_highlight_edit_flags();
            }
            return;
        }
        if self.spell_engine.is_none() {
            match crate::spellcheck::SpellEngine::load() {
                Ok(engine) => self.spell_engine = Some(engine),
                Err(message) => {
                    self.format_status = Some(message);
                    self.spell_cache.clear();
                    if !self.config.syntax_highlighting {
                        self.clear_highlight_edit_flags();
                    }
                    return;
                }
            }
        }
        if !self.config.syntax_highlighting {
            let App {
                spell_engine,
                spell_cache,
                highlighter,
                buffers,
                active,
                ..
            } = self;
            let Some(engine) = spell_engine.as_ref() else {
                return;
            };
            let buf = &buffers[*active];
            let edit_from = buf.local_edit_from;
            let full = buf.force_rehighlight;
            let n_lines = buf.line_count();
            let (view_start, view_count) = if buf.word_wrap {
                let layout = buf
                    .cached_wrap()
                    .expect("apply_editor_viewport fills the wrap cache before spell");
                crate::wrap::logical_window(layout, buf.scroll_offset.0, buf.visible_lines.max(1))
            } else {
                (buf.scroll_offset.0, buf.visible_lines.max(1))
            };
            spell_cache.sync_plain(
                engine,
                highlighter,
                buf.language,
                buf.generation,
                buf.id,
                n_lines,
                view_start,
                view_count,
                edit_from,
                full,
                |index| buffers[*active].line(index),
                |index| buffers[*active].rope.line_to_byte(index),
            );
            self.clear_highlight_edit_flags();
            return;
        }
        let App {
            spell_engine,
            spell_cache,
            highlight_cache,
            highlighter,
            buffers,
            active,
            ..
        } = self;
        let Some(engine) = spell_engine.as_ref() else {
            return;
        };
        let buf = &buffers[*active];
        let language = buf.language;
        let generation = buf.generation;
        let source = buf.id;
        spell_cache.sync(
            engine,
            highlighter,
            highlight_cache,
            language,
            generation,
            source,
            |index| buf.line(index),
            |index| buf.rope.line_to_byte(index),
        );
    }

    /// Arm or clear the composing-word hold.
    ///
    /// The first sight of a buffer, and a switch to another buffer, only records
    /// `(id, generation)`. A hold starts on a later generation bump while the
    /// caret is still in a word. Navigation does not bump generation, so it
    /// never starts one.
    fn sync_spell_hold(&mut self, now: Instant) {
        let id = self.active_buffer().id;
        let generation = self.active_buffer().generation;
        if !self.config.spellcheck {
            // Edits made while spellcheck is off must not look like a fresh edit
            // when it is turned back on.
            self.spell_hold = None;
            self.spell_seen = Some((id, generation));
            return;
        }
        let Some((seen_id, seen_gen)) = self.spell_seen else {
            self.spell_seen = Some((id, generation));
            self.spell_hold = None;
            return;
        };
        if seen_id != id {
            self.spell_hold = None;
            self.spell_seen = Some((id, generation));
            return;
        }
        if generation != seen_gen {
            self.spell_seen = Some((id, generation));
            self.spell_hold =
                self.composing_word_range()
                    .map(|range| crate::spellcheck::SpellHold {
                        buffer_id: id,
                        range,
                        since: now,
                    });
            return;
        }
        let word = self.composing_word_range();
        let still = self
            .spell_hold
            .as_ref()
            .is_some_and(|hold| hold.buffer_id == id && word.as_ref() == Some(&hold.range));
        if !still {
            self.spell_hold = None;
        }
    }

    /// Absolute byte range of the token the caret is composing, if any.
    ///
    /// `Buffer::line` keeps the trailing break. A caret on that break still
    /// counts when the word ends at the stripped length.
    fn composing_word_range(&self) -> Option<std::ops::Range<usize>> {
        let buf = self.active_buffer();
        let len = buf.rope.len_bytes();
        if len == 0 {
            return None;
        }
        let cursor = buf.cursor.min(len);
        let line = buf.rope.byte_to_line(cursor);
        let line_start = buf.rope.line_to_byte(line);
        let raw = buf.line(line);
        let stripped_len = raw.trim_end_matches(['\n', '\r']).len();
        let stripped = &raw[..stripped_len];
        let cursor_in_line = cursor.saturating_sub(line_start).min(stripped_len);
        let local = crate::spellcheck::word_at_cursor(stripped, cursor_in_line)?;
        Some((local.start + line_start)..(local.end + line_start))
    }

    /// Misspellings to paint. The cache stays complete; the composing word is
    /// omitted until its pause ends.
    pub fn spell_ranges_for_line(
        &self,
        line: usize,
    ) -> std::borrow::Cow<'_, [std::ops::Range<usize>]> {
        let ranges = self.spell_cache.line_ranges(line);
        let Some(hold) = self.spell_hold.as_ref() else {
            return std::borrow::Cow::Borrowed(ranges);
        };
        let buffer_id = self.active_buffer().id;
        let elapsed = Instant::now().saturating_duration_since(hold.since);
        if hold.buffer_id != buffer_id
            || elapsed >= crate::spellcheck::SPELL_SETTLE
            || !ranges.iter().any(|range| range == &hold.range)
        {
            return std::borrow::Cow::Borrowed(ranges);
        }
        std::borrow::Cow::Owned(crate::spellcheck::omit_held_misspelling(
            ranges,
            Some(hold),
            buffer_id,
            elapsed,
        ))
    }

    /// Remaining pause for the active buffer's hold. `None` so the poll does
    /// not wake early, including when the remaining time is already zero.
    pub fn spell_settle_timeout(&self, now: Instant) -> Option<Duration> {
        let hold = self.spell_hold.as_ref()?;
        if hold.buffer_id != self.active_buffer().id {
            return None;
        }
        let remain = crate::spellcheck::SPELL_SETTLE
            .saturating_sub(now.saturating_duration_since(hold.since));
        if remain.is_zero() {
            None
        } else {
            Some(remain)
        }
    }

    pub fn open_spelling(&mut self) {
        if self.popup_is_open() {
            return;
        }
        if !self.config.spellcheck {
            self.format_status = Some("Spellcheck is off".into());
            return;
        }
        let vis = self.editor_visible_lines.get().max(1);
        let width = self.editor_visible_width.get().max(1);
        self.apply_editor_viewport(vis, width);
        let len = self.active_buffer().rope.len_bytes();
        if len == 0 {
            self.format_status = Some("No misspelling at the cursor".into());
            return;
        }
        let cursor = self.active_buffer().cursor.min(len);
        let line = self.active_buffer().rope.byte_to_line(cursor);
        let ranges = self.misspelling_ranges_on_line(line);
        let Some(range) = crate::spellcheck::misspelling_at(&ranges, cursor) else {
            self.format_status = Some("No misspelling at the cursor".into());
            return;
        };
        let word = {
            let rope = &self.active_buffer().rope;
            let start = rope.byte_to_char(range.start.min(rope.len_bytes()));
            let end = rope.byte_to_char(range.end.min(rope.len_bytes()));
            rope.slice(start..end).to_string()
        };
        let Some(engine) = self.spell_engine.as_ref() else {
            self.format_status = Some("Spellcheck dictionary failed to load".into());
            return;
        };
        let suggestions = engine.suggestions(&word);
        let focus = if suggestions.is_empty() {
            crate::ui::popups::spelling::SpellingFocus::Buttons
        } else {
            crate::ui::popups::spelling::SpellingFocus::List
        };
        self.spelling = Some(crate::ui::popups::spelling::SpellingState {
            word,
            range,
            suggestions,
            selected: 0,
            button: 0,
            focus,
            row_hover: None,
            button_hover: None,
        });
        self.close_menu();
    }

    fn misspelling_ranges_on_line(&self, line: usize) -> Vec<std::ops::Range<usize>> {
        if self.spell_cache.covers_line(line) {
            return self.spell_cache.line_ranges(line).to_vec();
        }
        let App {
            spell_engine,
            highlight_cache,
            highlighter,
            buffers,
            active,
            ..
        } = self;
        let Some(engine) = spell_engine.as_ref() else {
            return Vec::new();
        };
        let buf = &buffers[*active];
        let kind = crate::spellcheck::spell_kind(buf.language);
        if kind == crate::spellcheck::SpellKind::Off {
            return Vec::new();
        }
        if self.config.syntax_highlighting {
            let Some((checkpoint, snap)) = highlight_cache.resume_at(line) else {
                return Vec::new();
            };
            return crate::spellcheck::misspellings_from_checkpoint(
                engine,
                highlighter,
                snap,
                checkpoint,
                line,
                line + 1,
                kind,
                &mut |index| buf.line(index),
                &mut |index| buf.rope.line_to_byte(index),
            )
            .pop()
            .unwrap_or_default();
        }
        self.spell_cache.misspellings_on_line_plain(
            engine,
            highlighter,
            line,
            kind,
            &mut |index| buf.line(index),
            &mut |index| buf.rope.line_to_byte(index),
        )
    }

    pub fn close_spelling(&mut self) {
        self.spelling = None;
    }

    pub fn accept_spelling(&mut self, index: usize) {
        let Some(state) = self.spelling.clone() else {
            return;
        };
        if self.active_buffer().read_only {
            self.format_status = Some("Read-only".into());
            return;
        }
        let current = {
            let rope = &self.active_buffer().rope;
            if state.range.end > rope.len_bytes() {
                String::new()
            } else {
                let start = rope.byte_to_char(state.range.start);
                let end = rope.byte_to_char(state.range.end);
                rope.slice(start..end).to_string()
            }
        };
        if current != state.word {
            self.spelling = None;
            self.format_status = Some("The word changed".into());
            return;
        }
        let Some(suggestion) = state.suggestions.get(index).cloned() else {
            return;
        };
        let replacement = crate::spellcheck::apply_case(&state.word, &suggestion);
        self.active_buffer_mut()
            .replace_byte_range(state.range, &replacement);
        self.spelling = None;
    }

    pub fn spelling_add_word(&mut self) {
        let Some(state) = self.spelling.clone() else {
            return;
        };
        let Some(engine) = self.spell_engine.as_mut() else {
            self.format_status = Some("Spellcheck dictionary failed to load".into());
            return;
        };
        match engine.add_personal(&state.word) {
            Ok(()) => {
                self.format_status = Some(format!("Added \"{}\" to your dictionary", state.word));
            }
            Err(message) => self.format_status = Some(message),
        }
        self.spell_cache.clear();
        self.spelling = None;
    }

    pub fn spelling_ignore(&mut self) {
        let Some(state) = self.spelling.clone() else {
            return;
        };
        if let Some(engine) = self.spell_engine.as_mut() {
            engine.ignore(&state.word);
        }
        self.spell_cache.clear();
        self.spelling = None;
    }

    fn dictionary_file(&self) -> Option<PathBuf> {
        #[cfg(test)]
        {
            self.dictionary_path_override.clone()
        }
        #[cfg(not(test))]
        {
            crate::spellcheck::personal_dictionary_path()
        }
    }

    /// `Ok("")` when the file or the config directory is missing. Any other
    /// read error is `Err` so a later rewrite cannot replace the file with
    /// an empty list.
    fn read_dictionary_text(&self) -> Result<String, ()> {
        let Some(path) = self.dictionary_file() else {
            return Ok(String::new());
        };
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(text),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(_) => Err(()),
        }
    }

    fn dictionary_io_error(&mut self) {
        self.format_status = Some("Could not write dictionary.txt".into());
    }

    fn dictionary_read_error(&mut self) {
        self.format_status = Some("Could not read dictionary.txt".into());
    }

    /// Replace the open list with `text` and keep `select` on screen.
    fn show_dictionary_text(&mut self, text: &str, select: Option<&str>, viewport: usize) {
        let words = crate::spellcheck::personal_word_list(text);
        let Some(state) = self.dictionary.as_mut() else {
            return;
        };
        state.words = words;
        state.editor = None;
        state.row_hover = None;
        state.button_hover = None;
        if state.words.is_empty() {
            state.selected = 0;
            state.scroll = 0;
            state.focus = crate::ui::popups::dictionary::DictionaryFocus::Buttons;
            state.button = 0;
            return;
        }
        if let Some(word) = select {
            if let Some(index) = state
                .words
                .iter()
                .position(|entry| crate::spellcheck::same_personal_word(entry, word))
            {
                state.selected = index;
            }
        }
        if state.selected >= state.words.len() {
            state.selected = state.words.len() - 1;
        }
        state.focus = crate::ui::popups::dictionary::DictionaryFocus::List;
        state.scroll =
            crate::ui::popups::dictionary::reveal(state.selected, state.scroll, viewport.max(1));
    }

    pub fn open_dictionary(&mut self) {
        if self.popup_is_open() {
            return;
        }
        let words = match self.read_dictionary_text() {
            Ok(text) => crate::spellcheck::personal_word_list(&text),
            Err(()) => {
                self.dictionary_read_error();
                Vec::new()
            }
        };
        self.dictionary = Some(crate::ui::popups::dictionary::DictionaryState::new(words));
        self.close_menu();
    }

    pub fn close_dictionary(&mut self) {
        self.dictionary = None;
        if self.popup_scrollbar_drag == Some(PopupFocus::Dictionary) {
            self.popup_scrollbar_drag = None;
        }
    }

    pub fn dictionary_begin_add(&mut self) {
        let Some(state) = self.dictionary.as_mut() else {
            return;
        };
        if state.editor.is_some() {
            return;
        }
        state.begin_add();
        self.popup_scrollbar_drag = None;
    }

    pub fn dictionary_begin_edit(&mut self) {
        let Some(state) = self.dictionary.as_ref() else {
            return;
        };
        if state.editor.is_some() {
            return;
        }
        if state.words.is_empty() {
            self.format_status = Some("No custom words".into());
            return;
        }
        if let Some(state) = self.dictionary.as_mut() {
            state.begin_edit();
        }
        self.popup_scrollbar_drag = None;
    }

    pub fn dictionary_cancel_editor(&mut self) {
        if let Some(state) = self.dictionary.as_mut() {
            state.editor = None;
        }
    }

    pub fn dictionary_move(&mut self, delta: i32, viewport: usize) {
        let Some(state) = self.dictionary.as_mut() else {
            return;
        };
        if state.editor.is_some()
            || state.focus != crate::ui::popups::dictionary::DictionaryFocus::List
        {
            return;
        }
        let len = state.words.len();
        if len == 0 {
            return;
        }
        let next = (state.selected as i32 + delta).clamp(0, len as i32 - 1) as usize;
        state.selected = next;
        state.scroll = crate::ui::popups::dictionary::reveal(next, state.scroll, viewport);
        state.row_hover = None;
    }

    pub fn dictionary_wheel(&mut self, delta: i32, viewport: usize) {
        let can_scroll = self
            .dictionary
            .as_ref()
            .is_some_and(|state| state.editor.is_none() && !state.words.is_empty());
        if !can_scroll {
            return;
        }
        if let Some(state) = self.dictionary.as_mut() {
            state.focus = crate::ui::popups::dictionary::DictionaryFocus::List;
        }
        self.dictionary_move(delta, viewport);
    }

    pub fn dictionary_set_scroll(&mut self, pos: usize, viewport: usize) {
        let Some(state) = self.dictionary.as_mut() else {
            return;
        };
        if state.editor.is_some() {
            return;
        }
        let viewport = viewport.max(1);
        let max = state.words.len().saturating_sub(viewport);
        state.scroll = pos.min(max);
        if state.words.is_empty() {
            return;
        }
        let last = (state.scroll + viewport - 1).min(state.words.len() - 1);
        if state.selected < state.scroll {
            state.selected = state.scroll;
        } else if state.selected > last {
            state.selected = last;
        }
    }

    pub fn dictionary_toggle_focus(&mut self) {
        let Some(state) = self.dictionary.as_mut() else {
            return;
        };
        if state.editor.is_some() {
            return;
        }
        use crate::ui::popups::dictionary::DictionaryFocus;
        state.focus = if state.words.is_empty() || state.focus == DictionaryFocus::List {
            DictionaryFocus::Buttons
        } else {
            DictionaryFocus::List
        };
        state.row_hover = None;
        state.button_hover = None;
    }

    pub fn dictionary_cycle_button(&mut self, delta: i32) {
        let Some(state) = self.dictionary.as_mut() else {
            return;
        };
        if state.editor.is_some()
            || state.focus != crate::ui::popups::dictionary::DictionaryFocus::Buttons
        {
            return;
        }
        state.button = (state.button as i32 + delta).rem_euclid(3) as usize;
        state.button_hover = None;
    }

    pub fn dictionary_activate_button(&mut self, index: usize) {
        match index {
            0 => self.dictionary_begin_add(),
            1 => self.dictionary_begin_edit(),
            _ => self.close_dictionary(),
        }
    }

    pub fn dictionary_activate_focused(&mut self) {
        let on_list = self.dictionary.as_ref().is_some_and(|state| {
            state.focus == crate::ui::popups::dictionary::DictionaryFocus::List
                && !state.words.is_empty()
        });
        if on_list {
            self.dictionary_begin_edit();
        } else {
            let button = self
                .dictionary
                .as_ref()
                .map(|state| state.button)
                .unwrap_or(2);
            self.dictionary_activate_button(button);
        }
    }

    pub fn dictionary_remove_selected(&mut self, viewport: usize) {
        let Some(state) = self.dictionary.as_ref() else {
            return;
        };
        if state.editor.is_some() {
            return;
        }
        if state.words.is_empty() {
            self.format_status = Some("No custom words".into());
            return;
        }
        if state.focus != crate::ui::popups::dictionary::DictionaryFocus::List {
            return;
        }
        let index = state.selected;
        self.dictionary_remove_at(index, viewport);
    }

    pub fn dictionary_remove_at(&mut self, index: usize, viewport: usize) {
        let Some(word) = self
            .dictionary
            .as_ref()
            .and_then(|state| state.words.get(index).cloned())
        else {
            return;
        };
        let text = match self.read_dictionary_text() {
            Ok(text) => text,
            Err(()) => {
                self.dictionary_read_error();
                return;
            }
        };
        let next = crate::spellcheck::dictionary_text_without(&text, &word);
        let Some(path) = self.dictionary_file() else {
            self.dictionary_io_error();
            return;
        };
        if crate::spellcheck::rewrite_personal_dictionary(&path, &next).is_err() {
            self.dictionary_io_error();
            return;
        }
        if let Some(engine) = self.spell_engine.as_mut() {
            engine.forget_personal(&word);
        }
        self.spell_cache.clear();
        self.show_dictionary_text(&next, None, viewport);
        if let Some(state) = self.dictionary.as_mut() {
            if !state.words.is_empty() {
                state.selected = index.min(state.words.len() - 1);
                state.scroll = crate::ui::popups::dictionary::reveal(
                    state.selected,
                    state.scroll,
                    viewport.max(1),
                );
                state.focus = crate::ui::popups::dictionary::DictionaryFocus::List;
            }
        }
        self.format_status = Some(format!("Removed \"{word}\" from your dictionary"));
    }

    pub fn dictionary_commit_editor(&mut self, viewport: usize) {
        let Some(editor) = self
            .dictionary
            .as_ref()
            .and_then(|state| state.editor.clone())
        else {
            return;
        };
        let word = match crate::spellcheck::acceptable_personal_word(&editor.draft) {
            Ok(word) => word,
            Err(message) => {
                self.format_status = Some(message.into());
                return;
            }
        };
        if editor.adding {
            self.add_dictionary_word(word, viewport);
        } else {
            self.edit_dictionary_word(&editor.origin, word, viewport);
        }
    }

    fn add_dictionary_word(&mut self, word: String, viewport: usize) {
        if let Some(index) = self.dictionary.as_ref().and_then(|state| {
            state
                .words
                .iter()
                .position(|entry| crate::spellcheck::same_personal_word(entry, &word))
        }) {
            if let Some(state) = self.dictionary.as_mut() {
                state.selected = index;
                state.editor = None;
                state.focus = crate::ui::popups::dictionary::DictionaryFocus::List;
                state.scroll =
                    crate::ui::popups::dictionary::reveal(index, state.scroll, viewport.max(1));
            }
            self.format_status = Some("Already in your dictionary".into());
            return;
        }
        let text = match self.read_dictionary_text() {
            Ok(text) => text,
            Err(()) => {
                self.dictionary_read_error();
                return;
            }
        };
        let Some(path) = self.dictionary_file() else {
            self.dictionary_io_error();
            return;
        };
        if crate::spellcheck::append_personal_word(&path, &word).is_err() {
            self.dictionary_io_error();
            return;
        }
        if let Some(engine) = self.spell_engine.as_mut() {
            engine.remember_personal(&word);
        }
        self.spell_cache.clear();
        let mut next = text;
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next.push_str(&word);
        next.push('\n');
        self.show_dictionary_text(&next, Some(&word), viewport);
        self.format_status = Some(format!("Added \"{word}\" to your dictionary"));
    }

    fn edit_dictionary_word(&mut self, from: &str, to: String, viewport: usize) {
        if from == to {
            self.dictionary_cancel_editor();
            return;
        }
        let clash = self.dictionary.as_ref().is_some_and(|state| {
            state.words.iter().any(|entry| {
                crate::spellcheck::same_personal_word(entry, &to)
                    && !crate::spellcheck::same_personal_word(entry, from)
            })
        });
        if clash {
            self.format_status = Some("Already in your dictionary".into());
            return;
        }
        let text = match self.read_dictionary_text() {
            Ok(text) => text,
            Err(()) => {
                self.dictionary_read_error();
                return;
            }
        };
        let next = crate::spellcheck::dictionary_text_replacing(&text, from, &to);
        let Some(path) = self.dictionary_file() else {
            self.dictionary_io_error();
            return;
        };
        if crate::spellcheck::rewrite_personal_dictionary(&path, &next).is_err() {
            self.dictionary_io_error();
            return;
        }
        if let Some(engine) = self.spell_engine.as_mut() {
            if !crate::spellcheck::same_personal_word(from, &to) {
                engine.forget_personal(from);
                engine.remember_personal(&to);
            }
        }
        self.spell_cache.clear();
        self.show_dictionary_text(&next, Some(&to), viewport);
        self.format_status = Some(format!("Updated \"{from}\" to \"{to}\""));
    }

    /// Toggle the focused Configure row (bools flip; tab size steps up by one).
    pub fn configure_toggle(&mut self, row: usize) {
        match row {
            crate::ui::popups::configure::ROW_TAB_SIZE => self.configure_adjust(row, 1),
            _ => self.configure_adjust(row, 0),
        }
    }

    // ----- Themes popup -----
    pub fn open_themes(&mut self) {
        if self.popup_is_open() {
            return;
        }
        self.show_themes = true;
        self.themes_mode = crate::ui::popups::themes::ThemesMode::List;
        // Default-select the currently active theme so the list opens pointing
        // at what the user is seeing.
        let registry = crate::themes::ThemeRegistry::load();
        let active_name = &self.theme.name;
        self.themes_selected = registry
            .all()
            .iter()
            .position(|t| &t.name == active_name)
            .unwrap_or(0);
        self.themes_scroll = 0;
        self.themes_list_hover = None;
        self.themes_button_hover = None;
        self.themes_edit = None;
        self.close_menu();
    }

    pub fn close_themes(&mut self) {
        self.show_themes = false;
        self.themes_edit = None;
        self.popup_scrollbar_drag = None;
    }

    /// Apply a theme by registry index (built-ins then customs) live + persist.
    /// Out-of-range indices are ignored.
    pub fn apply_theme_by_index(&mut self, idx: usize) {
        let registry = crate::themes::ThemeRegistry::load();
        if let Some(theme) = registry.all().get(idx) {
            self.theme = (*theme).clone();
            self.config.set_theme(&self.theme.name);
        }
    }

    /// Format the current document. Language tools on PATH win; otherwise the
    /// conservative builtin pass runs. Returns true if the buffer text changed.
    pub fn format_current_document(&mut self) -> bool {
        self.format_status = None;
        let tab_size = self.config.tab_size;
        let (language, path, text) = {
            let buf = self.active_buffer();
            (buf.language, buf.path.clone(), buf.text())
        };
        let outcome = crate::format::format_document(
            crate::format::FormatRequest {
                language,
                path: path.as_deref(),
                text: &text,
                tab_size,
            },
            &crate::format::SystemRunner,
        );
        match outcome {
            crate::format::FormatOutcome::Changed {
                text: new_text,
                via,
            } => {
                self.active_buffer_mut().replace_document(&new_text);
                self.format_status = Some(format!("Formatted with {}", via.label()));
                self.update_find_matches();
                true
            }
            crate::format::FormatOutcome::Unchanged { via } => {
                self.format_status = Some(format!("Already formatted ({})", via.label()));
                false
            }
            crate::format::FormatOutcome::Failed { message } => {
                self.show_info_popup("Format Document", message);
                false
            }
        }
    }

    // --- Sprint 2 popup helpers ---

    pub fn popup_focus(&self) -> Option<PopupFocus> {
        if self.show_confirm {
            Some(PopupFocus::Confirm)
        } else if self.show_reload {
            Some(PopupFocus::Reload)
        } else if self.project_picker.is_some() {
            Some(PopupFocus::ProjectFolder)
        } else if self.show_file_browser {
            Some(PopupFocus::FileBrowser)
        } else if self.show_file_dialog {
            Some(PopupFocus::FileDialog)
        } else if self.show_themes {
            Some(PopupFocus::Themes)
        } else if self.show_idun_colors {
            Some(PopupFocus::IdunColors)
        } else if self.show_configure {
            Some(PopupFocus::Configure)
        } else if self.dictionary.is_some() {
            Some(PopupFocus::Dictionary)
        } else if self.spelling.is_some() {
            Some(PopupFocus::Spelling)
        } else if self.show_help {
            Some(PopupFocus::Help)
        } else if self.show_word_count {
            Some(PopupFocus::WordCount)
        } else if self.basic_tool.is_some() {
            Some(PopupFocus::BasicTool)
        } else if self.update_prompt.is_some() {
            Some(PopupFocus::Update)
        } else if self.project_item.is_some() {
            Some(PopupFocus::ProjectItem)
        } else {
            None
        }
    }

    pub fn popup_is_open(&self) -> bool {
        self.popup_focus().is_some()
    }

    pub fn open_basic_tool(&mut self, kind: BasicToolKind) {
        if self.popup_is_open() {
            return;
        }
        self.close_menu();
        self.basic_tool_button_hover = None;
        let step = "10".to_string();
        let state = match kind {
            BasicToolKind::Renumber => BasicToolState {
                kind,
                file: String::new(),
                file_caret: 0,
                step,
                step_caret: 2,
                strip_rem: false,
                focus: BasicToolFocus::Step,
                notice: String::new(),
            },
            BasicToolKind::Compile => {
                let file = self
                    .active_buffer()
                    .path
                    .as_ref()
                    .map(|path| crate::basic::prg_path(path).to_string_lossy().into_owned())
                    .unwrap_or_else(|| "untitled.prg".to_string());
                let file_caret = file.chars().count();
                BasicToolState {
                    kind,
                    file,
                    file_caret,
                    step,
                    step_caret: 2,
                    strip_rem: false,
                    focus: BasicToolFocus::File,
                    notice: String::new(),
                }
            }
        };
        self.basic_tool = Some(state);
    }

    pub fn close_basic_tool(&mut self) {
        self.basic_tool = None;
        self.basic_tool_button_hover = None;
    }

    pub fn basic_tool_submit(&mut self) {
        let Some(state) = self.basic_tool.as_ref() else {
            return;
        };
        if state.focus == BasicToolFocus::Cancel {
            self.close_basic_tool();
            return;
        }
        let kind = state.kind;
        let step_text = state.step.clone();
        let strip_rem = state.strip_rem;
        let file = state.file.clone();
        let Some(step) = parse_basic_step(&step_text) else {
            if let Some(state) = self.basic_tool.as_mut() {
                state.notice = "Step must be 1 to 63999".to_string();
            }
            return;
        };
        match kind {
            BasicToolKind::Renumber => self.submit_renumber(step),
            BasicToolKind::Compile => self.submit_compile(step, strip_rem, &file),
        }
    }

    fn submit_renumber(&mut self, step: u32) {
        let source = self.active_buffer().text();
        match crate::basic::renumber(&source, step) {
            Ok(text) => {
                self.active_buffer_mut().replace_document(&text);
                self.update_find_matches();
                self.format_status = Some("Renumbered".to_string());
                self.close_basic_tool();
            }
            Err(err) => {
                if let Some(state) = self.basic_tool.as_mut() {
                    state.notice = err.to_string();
                }
            }
        }
    }

    fn submit_compile(&mut self, step: u32, strip_rem: bool, file: &str) {
        let name = self
            .active_buffer()
            .path
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|| "untitled".to_string());
        let source = self.active_buffer().text();
        let read = |path: &Path| std::fs::read_to_string(path).map_err(|err| err.to_string());
        let bytes = match crate::basic::compile(&source, &name, &read, step, strip_rem) {
            Ok(bytes) => bytes,
            Err(err) => {
                if let Some(state) = self.basic_tool.as_mut() {
                    state.notice = err.to_string();
                }
                return;
            }
        };
        let path = PathBuf::from(file);
        if let Err(err) = write_prg(&path, &bytes) {
            if let Some(state) = self.basic_tool.as_mut() {
                state.notice = err.to_string();
            }
            return;
        }
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| file.to_string());
        self.format_status = Some(format!("Wrote {file_name}"));
        self.close_basic_tool();
    }

    pub fn open_help(&mut self) {
        if self.popup_is_open() {
            return;
        }
        self.show_help = true;
        self.help_content_scroll = (0, 0);
        self.close_menu();
    }

    pub fn close_help(&mut self) {
        self.show_help = false;
        self.popup_scrollbar_drag = None;
    }

    pub fn show_confirm_dialog(&mut self, message: &str, action: &str) {
        self.confirm_selected = 0;
        self.confirm_message = message.to_string();
        self.confirm_action = Some(action.to_string());
        self.show_confirm = true;
    }

    pub fn close_confirm(&mut self, confirmed: bool) {
        if confirmed {
            if let Some(ref action) = self.confirm_action {
                match action.as_str() {
                    "close_tab" => {
                        self.remove_tab_at(self.active);
                    }
                    "close_tab_index" => {
                        if let Some(idx) = self.confirm_index.take() {
                            self.remove_tab_at(idx);
                        }
                    }
                    "quit" => {
                        // handled in main event loop
                    }
                    "save_as_replace" => {
                        self.save_replace_confirmed = true;
                        self.close_file_dialog(0);
                    }
                    "delete_project_item" => {
                        if let Some(path) = self.project_delete.take() {
                            self.delete_project_item(&path);
                        }
                    }
                    _ => {}
                }
            }
        }
        self.show_confirm = false;
        self.confirm_message.clear();
        self.confirm_action = None;
        self.confirm_index = None;
        self.present_next_reload_prompt();
    }

    /// Poll every pathed buffer for outside disk changes.
    /// Returns true if a reload, prompt, or status notice happened.
    pub fn check_external_changes(&mut self) -> bool {
        let mut changed = false;
        let save_blocks_active = self.show_file_dialog && self.file_dialog_is_save;
        let n = self.buffers.len();
        for i in 0..n {
            let Some(path) = self.buffers[i].path.clone() else {
                continue;
            };
            let now = FileStamp::of(&path);
            match classify(self.buffers[i].disk_stamp, now) {
                DiskEvent::Unchanged => {}
                DiskEvent::Deleted => {
                    if !self.buffers[i].disk_gone_notified {
                        let name = file_display_name(&path);
                        self.format_status = Some(format!("{name} was deleted on disk"));
                        self.buffers[i].disk_gone_notified = true;
                        self.buffers[i].disk_stamp = None;
                        changed = true;
                    }
                }
                DiskEvent::Modified | DiskEvent::Appeared => {
                    self.buffers[i].disk_gone_notified = false;
                    let dirty = self.buffers[i].is_modified;
                    let auto = !dirty
                        && (self.config.auto_reload_all || self.buffers[i].auto_reload)
                        && !(save_blocks_active && i == self.active);
                    if auto {
                        if self.reload_buffer(i).is_ok() || self.enqueue_reload(i) {
                            changed = true;
                        }
                    } else if self.enqueue_reload(i) {
                        changed = true;
                    }
                }
            }
        }
        if self.present_next_reload_prompt() {
            changed = true;
        }
        changed
    }

    fn enqueue_reload(&mut self, idx: usize) -> bool {
        if self.reload_index == Some(idx) || self.reload_queue.contains(&idx) {
            return false;
        }
        if idx == self.active {
            self.reload_queue.push_front(idx);
        } else {
            self.reload_queue.push_back(idx);
        }
        true
    }

    fn present_next_reload_prompt(&mut self) -> bool {
        if self.show_confirm || self.show_reload {
            return false;
        }
        while let Some(idx) = self.reload_queue.pop_front() {
            if idx >= self.buffers.len() {
                continue;
            }
            let Some(path) = self.buffers[idx].path.clone() else {
                continue;
            };
            match classify(self.buffers[idx].disk_stamp, FileStamp::of(&path)) {
                DiskEvent::Modified | DiskEvent::Appeared => {
                    self.reload_index = Some(idx);
                    self.reload_message = reload_prompt_message(&self.buffers[idx]);
                    self.show_reload = true;
                    self.reload_selected = 0;
                    self.reload_button_hover = None;
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    pub fn close_reload(&mut self, choice: ReloadChoice) {
        if let Some(idx) = self.reload_index.take() {
            if idx < self.buffers.len() {
                match choice {
                    ReloadChoice::Always => {
                        if self.reload_buffer(idx).is_ok() {
                            self.buffers[idx].auto_reload = true;
                        }
                    }
                    ReloadChoice::Reload => {
                        let _ = self.reload_buffer(idx);
                    }
                    ReloadChoice::Keep => {
                        if let Some(path) = self.buffers[idx].path.clone() {
                            self.buffers[idx].disk_stamp = FileStamp::of(&path);
                        }
                    }
                }
            }
        }
        self.show_reload = false;
        self.reload_message.clear();
        self.reload_button_hover = None;
        self.present_next_reload_prompt();
    }

    pub fn reload_buffer(&mut self, idx: usize) -> Result<(), String> {
        let path = self
            .buffers
            .get(idx)
            .and_then(|b| b.path.clone())
            .ok_or_else(|| "no path".to_string())?;
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                let msg = e.to_string();
                self.format_status = Some(format!("Reload failed: {msg}"));
                return Err(msg);
            }
        };
        self.buffers[idx].reload_from(&text);
        self.buffers[idx].disk_stamp = FileStamp::of(&path);
        self.buffers[idx].disk_gone_notified = false;
        if idx == self.active {
            self.highlight_cache.invalidate();
            self.spelling = None;
            if self.is_find_active() {
                self.update_find_matches();
            }
        }
        let name = file_display_name(&path);
        self.format_status = Some(format!("Reloaded {name}"));
        Ok(())
    }

    pub fn show_file_dialog(&mut self, is_save: bool) {
        if self.popup_is_open() {
            return;
        }
        self.file_dialog_selected = 0;
        self.show_file_dialog = true;
        self.file_dialog_is_save = is_save;
        self.file_path_input.clear();
        if is_save {
            // For Save As, pre-fill with current file path if one exists
            if let Some(ref path) = self.active_buffer().path {
                self.file_path_input = path.to_string_lossy().to_string();
            } else if let Some(ref dir) = self.last_save_directory {
                // No current path - use last save directory with untitled filename
                self.file_path_input = dir.join("untitled.txt").to_string_lossy().to_string();
            } else {
                self.file_path_input = "untitled.txt".to_string();
            }
        }
        // For Open, leave path empty so user selects a new file
        self.file_dialog_message = if is_save {
            "Enter path to save as".to_string()
        } else {
            "Enter path to open".to_string()
        };
    }

    /// Open `path` into a tab.
    ///
    /// Order: read the file (error → `Err`, nothing changes). `PermissionDenied`
    /// does not leave an empty tab under that path. If a buffer already holds
    /// this file, focus it (`loaded` is false). Else replace the first
    /// placeholder (`is_initial && path.is_none() && !is_modified`) in place;
    /// else append. On success, records the path in recents and reports
    /// whether this process can write the file.
    pub fn open_file_in_tab(&mut self, path: &Path) -> Result<OpenedFile, String> {
        let contents = match std::fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                return Err(crate::fs_access::open_denied_message(path, &e));
            }
            Err(e) => return Err(e.to_string()),
        };
        let read_only = !crate::fs_access::can_write_regular_file(path);

        if let Some(idx) = self.index_of_open_path(path) {
            self.buffers[idx].read_only = read_only;
            self.active = idx;
            self.config.record_recent_file(path);
            self.ensure_active_tab_visible();
            return Ok(OpenedFile {
                read_only,
                loaded: false,
            });
        }

        let mut new_buf = Buffer::from_str(&contents, Some(path.to_path_buf()));
        new_buf.read_only = read_only;
        if let Some(idx) = self.placeholder_index() {
            self.buffers[idx] = new_buf;
            self.active = idx;
        } else {
            self.buffers.push(new_buf);
            self.active = self.buffers.len() - 1;
        }
        self.config.record_recent_file(path);
        self.ensure_active_tab_visible();
        Ok(OpenedFile {
            read_only,
            loaded: true,
        })
    }

    fn warn_active_read_only(&mut self) {
        let Some(path) = self.active_buffer().path.clone() else {
            return;
        };
        if !self.active_buffer().read_only {
            return;
        }
        self.show_info_popup("Read-only", crate::fs_access::read_only_message(&path));
    }

    pub(crate) fn placeholder_index(&self) -> Option<usize> {
        self.buffers
            .iter()
            .position(|b| b.is_initial && b.path.is_none() && !b.is_modified)
    }

    pub(crate) fn index_of_open_path(&self, path: &Path) -> Option<usize> {
        let want = Self::canonical_or_raw(path);
        self.buffers.iter().position(|b| {
            b.path
                .as_ref()
                .is_some_and(|p| Self::canonical_or_raw(p) == want)
        })
    }

    fn canonical_or_raw(path: &Path) -> PathBuf {
        std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    }

    /// Keyboard selection indices in the file dialog:
    /// 0 = Save/Open, 1 = Browse…, 2 = Cancel.
    pub fn close_file_dialog(&mut self, button: usize) {
        match button {
            0 => {} // Save/Open — handled below
            1 => {
                // Browse… — open the file browser over this dialog instead of
                // confirming. Dialog stays open underneath.
                self.open_file_browser();
                return;
            }
            _ => {
                // Cancel (2) or anything out of range.
                self.show_file_dialog = false;
                self.file_path_input.clear();
                self.file_dialog_message.clear();
                return;
            }
        }

        let path_str = self.file_path_input.trim().to_string();
        if path_str.is_empty() {
            self.show_file_dialog = false;
            self.file_path_input.clear();
            self.file_dialog_message.clear();
            return;
        }
        let path = crate::fs_access::expand_home(&path_str);
        let mut loaded_read_only = false;
        if self.file_dialog_is_save {
            let replace_ok = std::mem::take(&mut self.save_replace_confirmed);
            let own_file =
                self.active_buffer().path.as_deref().is_some_and(|own| {
                    Self::canonical_or_raw(own) == Self::canonical_or_raw(&path)
                });
            if path.is_file() && !own_file && !replace_ok {
                let name = file_display_name(&path);
                self.show_confirm_dialog(&format!("Replace existing {name}?"), "save_as_replace");
                return;
            }
            if let Err(e) =
                crate::fs_access::write_synced(&path, self.active_buffer().text().as_bytes())
            {
                self.file_dialog_message = if e.kind() == std::io::ErrorKind::PermissionDenied {
                    format!("Save error: {e}. You cannot write this path.")
                } else {
                    format!("Save error: {e}")
                };
                return;
            }
            let buf = self.active_buffer_mut();
            buf.set_path(path.clone());
            buf.read_only = false;
            buf.disk_stamp = crate::file_watch::FileStamp::of(&path);
            self.config.record_recent_file(&path);
            // Remember the directory for future Save As operations
            if let Some(parent) = path.parent() {
                self.last_save_directory = Some(parent.to_path_buf());
            }
        } else {
            match self.open_file_in_tab(&path) {
                Ok(opened) => loaded_read_only = opened.loaded && opened.read_only,
                Err(e) => {
                    self.file_dialog_message = format!("Open error: {}", e.replace('\n', " "));
                    return;
                }
            }
        }
        self.show_file_dialog = false;
        self.file_path_input.clear();
        self.file_dialog_message.clear();
        if loaded_read_only {
            self.warn_active_read_only();
        }
    }

    pub fn file_dialog_input_char(&mut self, ch: char) {
        if self.show_file_dialog {
            self.file_path_input.push(ch);
        }
    }

    pub fn file_dialog_backspace(&mut self) {
        if self.show_file_dialog {
            self.file_path_input.pop();
        }
    }

    // ===================== File browser =====================
    //
    // The browser is launched from the file dialog's `[ Browse… ]` button.
    // All filesystem IO is funnelled through `refresh_browser` so error
    // handling stays in one place. Selecting a file does NOT open/save it
    // directly — it populates `file_path_input` and returns the user to the
    // file dialog, preserving the typed-path flow (spec §"Confirm action").

    /// Open the browser over the current file dialog. Seeds the starting
    /// directory from the active buffer's path parent, falling back to the
    /// OS home dir, then the CWD.
    pub fn open_file_browser(&mut self) {
        if !self.show_file_dialog || self.show_confirm {
            return;
        }
        self.browser_origin_is_save = self.file_dialog_is_save;
        self.browser_mode = crate::ui::popups::file_browser::BrowserMode::Dir;
        self.browser_show_hidden = false;
        self.browser_selected = 0;
        self.browser_list_hover = None;
        self.browser_error = None;
        self.browser_button_selected = crate::ui::popups::file_browser::FOCUS_LIST;
        self.browser_button_hover = None;
        self.browser_filename = Path::new(self.file_path_input.trim())
            .file_name()
            .filter(|n| !n.is_empty())
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| crate::ui::popups::file_browser::is_valid_save_filename(s))
            .or_else(|| {
                self.active_buffer()
                    .path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .filter(|s| crate::ui::popups::file_browser::is_valid_save_filename(s))
            })
            .unwrap_or_default();

        let start_dir = self
            .active_buffer()
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| {
                // A buffer path with no directory component (e.g. "Cargo.toml")
                // yields an empty parent — interpret that as the CWD (".").
                if p.as_os_str().is_empty() {
                    PathBuf::from(".")
                } else {
                    p.to_path_buf()
                }
            })
            .or_else(|| directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));

        // Canonicalize so `browser_cwd` is always absolute and free of `.`/`..`
        // segments. Without this, launching the editor with a relative file
        // path (e.g. `rust-edit src/main.rs`) seeds a relative cwd, and
        // `browser_go_up`'s `Path::parent()` call would then yield an empty
        // path → `read_directory("")` → ENOENT, bricking the browser.
        // Fall back to the seed unchanged only if canonicalization itself
        // fails (e.g. the directory vanished between open and browse).
        self.browser_cwd = std::fs::canonicalize(&start_dir).unwrap_or(start_dir);
        self.refresh_browser();
        self.show_file_browser = true;
    }

    /// Close the browser. When `confirmed` is true the currently-selected
    /// entry's path is written into `file_path_input` (file dialog reopens
    /// focused on the action button so the user can hit Save/Open directly).
    /// Directories are never confirmed here — use `browser_use_current_folder`
    /// for the Save As "use this directory" path.
    pub fn close_file_browser(&mut self, confirmed: bool) {
        if confirmed {
            if let Some(entry) = self.browser_entries.get(self.browser_selected) {
                if !entry.is_dir {
                    self.file_path_input = entry.path.to_string_lossy().to_string();
                    self.file_dialog_selected = 0;
                }
            }
        }
        self.show_file_browser = false;
        self.browser_list_hover = None;
        self.popup_scrollbar_drag = None;
    }

    /// Confirm the current directory as the Save As destination, joined with
    /// the Name field. No-op if launched from Open. Empty / invalid names stay
    /// in the browser and focus the Name field — never invent "untitled".
    pub fn browser_use_current_folder(&mut self) {
        if !self.browser_origin_is_save {
            return;
        }
        let name = self.browser_filename.trim();
        if !crate::ui::popups::file_browser::is_valid_save_filename(name) {
            self.browser_error = Some("Enter a filename in the Name field".to_string());
            self.browser_button_selected = crate::ui::popups::file_browser::FOCUS_FILENAME;
            return;
        }
        self.file_path_input = self.browser_cwd.join(name).to_string_lossy().into_owned();
        self.show_file_browser = false;
        self.browser_list_hover = None;
        self.popup_scrollbar_drag = None;
        self.file_dialog_selected = 0;
    }

    pub fn browser_filename_push(&mut self, ch: char) {
        if ch.is_control() || ch == '/' || ch == '\\' {
            return;
        }
        self.browser_filename.push(ch);
        self.browser_error = None;
    }

    pub fn browser_filename_backspace(&mut self) {
        self.browser_filename.pop();
        self.browser_error = None;
    }

    /// Activate a footer button by index. Indices match `browser_footer_labels()`.
    pub fn browser_activate_footer(&mut self, idx: usize) {
        if self.browser_origin_is_save {
            match idx {
                0 => self.browser_use_current_folder(),
                1 => self.browser_go_up(),
                2 => self.browser_toggle_hidden(),
                3 => self.close_file_browser(false),
                _ => {}
            }
        } else {
            match idx {
                0 => match self.browser_mode {
                    crate::ui::popups::file_browser::BrowserMode::Recent => {
                        self.clear_recent_files()
                    }
                    crate::ui::popups::file_browser::BrowserMode::Dir => self.browser_go_up(),
                },
                1 => self.browser_toggle_mode(),
                2 => self.browser_toggle_hidden(),
                3 => self.close_file_browser(false),
                _ => {}
            }
        }
    }

    /// Re-read `browser_cwd` into `browser_entries` (Dir mode only). IO errors
    /// are captured into `browser_error` and the previous listing is cleared;
    /// the app never panics on an unreadable directory.
    pub fn refresh_browser(&mut self) {
        if self.browser_mode != crate::ui::popups::file_browser::BrowserMode::Dir {
            self.refresh_recent();
            return;
        }
        match crate::ui::popups::file_browser::read_directory(
            &self.browser_cwd,
            self.browser_show_hidden,
        ) {
            Ok(entries) => {
                self.browser_entries = entries;
                self.browser_error = None;
                if self.browser_selected >= self.browser_entries.len() {
                    self.browser_selected = self.browser_entries.len().saturating_sub(1);
                }
            }
            Err(e) => {
                self.browser_entries.clear();
                self.browser_error = Some(format!("{}: {}", self.browser_cwd.display(), e));
                self.browser_selected = 0;
            }
        }
    }

    /// Populate `browser_entries` from the persisted recent-files list,
    /// dropping any that no longer exist on disk so the UI never offers a
    /// dead path. Prunes those missing paths out of `config.recent_files`
    /// as well (persisted outside tests).
    pub fn refresh_recent(&mut self) {
        self.config.prune_missing_recent_files();
        self.browser_entries = self
            .config
            .recent_files
            .iter()
            .filter_map(|s| {
                let p = PathBuf::from(s);
                let name = p.file_name()?.to_string_lossy().to_string();
                Some(crate::ui::popups::file_browser::BrowserEntry {
                    name,
                    is_dir: false,
                    path: p,
                })
            })
            .collect();
        self.browser_error = None;
        if self.browser_selected >= self.browser_entries.len() {
            self.browser_selected = self.browser_entries.len().saturating_sub(1);
        }
    }

    /// Remove the recent entry at `idx` from config and the visible list.
    /// No-op when not in Recent mode or `idx` is out of range. Leaves the
    /// browser open. Selection stays on the same index (now the next file)
    /// and is clamped by `refresh_recent`.
    pub fn remove_recent_at(&mut self, idx: usize) {
        if self.browser_mode != crate::ui::popups::file_browser::BrowserMode::Recent {
            return;
        }
        let Some(entry) = self.browser_entries.get(idx) else {
            return;
        };
        let path = entry.path.clone();
        self.config.remove_recent_file(&path);
        if idx < self.browser_selected {
            self.browser_selected -= 1;
        }
        self.browser_list_hover = None;
        self.refresh_recent();
    }

    /// Empty the persisted recents list. No-op outside Recent mode.
    pub fn clear_recent_files(&mut self) {
        if self.browser_mode != crate::ui::popups::file_browser::BrowserMode::Recent {
            return;
        }
        self.config.clear_recent_files();
        self.browser_selected = 0;
        self.browser_list_hover = None;
        self.refresh_recent();
    }

    /// Activate (Enter / click) the selected row. In Dir mode: directories are
    /// entered, files confirm and return to the file dialog. In Recent mode:
    /// any entry confirms immediately (it's always a file path).
    pub fn browser_enter_selected(&mut self) {
        let Some(entry) = self.browser_entries.get(self.browser_selected).cloned() else {
            return;
        };
        match self.browser_mode {
            crate::ui::popups::file_browser::BrowserMode::Dir => {
                if entry.is_dir {
                    // The pinned `..` row's stored path is a literal `cwd/..`,
                    // which would make later `.parent()` calls bounce. Route it
                    // through `browser_go_up` instead so navigation stays on
                    // canonical absolute paths.
                    if entry.name == ".." {
                        self.browser_go_up();
                        return;
                    }
                    self.browser_cwd = entry.path.clone();
                    self.browser_selected = 0;
                    self.refresh_browser();
                } else {
                    self.close_file_browser(true);
                }
            }
            crate::ui::popups::file_browser::BrowserMode::Recent => {
                if entry.is_dir {
                    // Jump into Dir mode at this directory.
                    self.browser_mode = crate::ui::popups::file_browser::BrowserMode::Dir;
                    self.browser_cwd = entry.path;
                    self.browser_selected = 0;
                    self.refresh_browser();
                } else {
                    self.close_file_browser(true);
                }
            }
        }
    }

    /// Go up one directory (Dir mode only). Uses the canonical parent so
    /// repeated ups converge at the filesystem root rather than chasing
    /// literal `..` segments forever.
    pub fn browser_go_up(&mut self) {
        if self.browser_mode != crate::ui::popups::file_browser::BrowserMode::Dir {
            return;
        }
        let parent = match self.browser_cwd.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => return, // already at root, or cwd is empty/relative-rooted
        };
        if parent == self.browser_cwd {
            return; // already at root
        }
        self.browser_cwd = parent;
        self.browser_selected = 0;
        self.browser_list_hover = None;
        self.refresh_browser();
    }

    pub fn browser_toggle_hidden(&mut self) {
        self.browser_show_hidden = !self.browser_show_hidden;
        self.browser_list_hover = None;
        self.refresh_browser();
    }

    /// Switch between directory listing and recent-files view.
    pub fn browser_toggle_mode(&mut self) {
        self.browser_mode = match self.browser_mode {
            crate::ui::popups::file_browser::BrowserMode::Dir => {
                crate::ui::popups::file_browser::BrowserMode::Recent
            }
            crate::ui::popups::file_browser::BrowserMode::Recent => {
                crate::ui::popups::file_browser::BrowserMode::Dir
            }
        };
        self.browser_selected = 0;
        self.browser_list_hover = None;
        self.browser_error = None;
        self.refresh_browser();
    }

    /// Move the row cursor by `delta`, clamping at both ends. Kept in `App`
    /// (not the pure module) because it mutates UI state. Scroll is derived
    /// from the selection at render/click time, so it needs no clamping here.
    /// Clears the mouse hover so the keyboard selection is what shows.
    pub fn browser_move_cursor(&mut self, delta: i32) {
        if self.browser_entries.is_empty() {
            return;
        }
        let n = self.browser_entries.len() as i32;
        let mut next = self.browser_selected as i32 + delta;
        if next < 0 {
            next = 0;
        }
        if next >= n {
            next = n - 1;
        }
        self.browser_selected = next as usize;
        self.browser_list_hover = None;
    }

    /// Jump the row cursor to the first/last entry.
    pub fn browser_jump(&mut self, to_end: bool) {
        if self.browser_entries.is_empty() {
            return;
        }
        self.browser_selected = if to_end {
            self.browser_entries.len() - 1
        } else {
            0
        };
        self.browser_list_hover = None;
    }

    /// Page the row cursor by approximately one viewport height.
    pub fn browser_page(&mut self, up: bool, viewport_rows: usize) {
        let step = viewport_rows.max(1) as i32;
        self.browser_move_cursor(if up { -step } else { step });
    }

    /// Select an explicit row index (e.g. from a mouse click). Out-of-range
    /// indices are clamped.
    pub fn browser_select_index(&mut self, idx: usize) {
        if self.browser_entries.is_empty() {
            return;
        }
        self.browser_selected = idx.min(self.browser_entries.len() - 1);
    }

    /// Footer button labels. Open: Up / Recent-toggle / Hidden / Cancel.
    /// Save As: Use folder / Up / Hidden / Cancel (no Recent — folder pick is
    /// the extra action, and five buttons overflow the 50-col min width).
    pub fn browser_footer_labels(&self) -> [&'static str; 4] {
        let hidden_btn = if self.browser_show_hidden {
            "[ Hidden: on ]"
        } else {
            "[ Hidden: off ]"
        };
        if self.browser_origin_is_save {
            ["[ Use folder ]", "[ Up ]", hidden_btn, "[ Cancel ]"]
        } else {
            let mode_btn = match self.browser_mode {
                crate::ui::popups::file_browser::BrowserMode::Dir => "[ Recent ]",
                // Title already says Recent Files; keep this short so [ Cancel ]
                // still fits the 80-col popup (inner 62).
                crate::ui::popups::file_browser::BrowserMode::Recent => "[ Browse ]",
            };
            let first = match self.browser_mode {
                crate::ui::popups::file_browser::BrowserMode::Dir => "[ Up ]",
                crate::ui::popups::file_browser::BrowserMode::Recent => "[ Clear ]",
            };
            [first, mode_btn, hidden_btn, "[ Cancel ]"]
        }
    }

    /// Shared logic for Quit (menu or Ctrl+Q): show confirm if unsaved, else set flag.
    pub fn request_quit(&mut self) {
        let has_unsaved = self.buffers.iter().any(|b| b.is_modified);
        if has_unsaved {
            self.show_confirm_dialog("Quit with unsaved changes?", "quit");
        } else {
            self.should_quit = true;
        }
    }

    /// Undo last edit (Ctrl+Z). Also refresh find matches if active.
    pub fn undo(&mut self) {
        self.active_buffer_mut().undo();
        if self.is_find_active() {
            self.update_find_matches();
        }
    }

    /// Toggle comments for the active buffer's language.
    /// BASIC inserts `REM` after a leading line number. KickAss uses `//`.
    /// Other line-prefix languages (`//`, `#`, `--`, `;`, `%`, Batch `REM`)
    /// keep that path. Markdown wraps a single line as `<!-- text -->`, or a
    /// multi-line selection as one `<!--` / `-->` block. Files with neither
    /// leave the text alone and say so on the status bar.
    pub fn toggle_line_comment(&mut self) {
        let lang = self.active_buffer().language;
        let changed = if lang == crate::buffer::Language::Basic {
            self.active_buffer_mut().toggle_basic_line_comment()
        } else if let Some(prefix) = lang.line_comment_prefix() {
            self.active_buffer_mut().toggle_line_comment(prefix)
        } else if let Some((open, close)) = lang.block_comment_pair() {
            self.active_buffer_mut().toggle_block_comment(open, close)
        } else {
            self.format_status = Some("No comment for this file".to_string());
            return;
        };
        if changed && self.is_find_active() {
            self.update_find_matches();
        }
    }

    /// Redo last undone edit (Ctrl+Y). Also refresh find matches if active.
    pub fn redo(&mut self) {
        self.active_buffer_mut().redo();
        if self.is_find_active() {
            self.update_find_matches();
        }
    }
}

/// The find bar's query as a regex. Plain mode escapes the text. The case
/// toggle applies to both modes, so Find and Replace All see the same matches.
fn find_regex(query: &str, case_sensitive: bool, use_regex: bool) -> Option<regex::Regex> {
    if query.is_empty() {
        return None;
    }
    let body = if use_regex {
        query.to_string()
    } else {
        regex::escape(query)
    };
    let pattern = if case_sensitive {
        body
    } else {
        format!("(?i){body}")
    };
    regex::Regex::new(&pattern).ok()
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Byte ranges of each match. Whole word applies to a plain search only; a
/// regex can say `\b` itself. `_` counts as part of a word, so whole-word
/// `foo` skips `foo_bar`.
fn find_matches_in_text(
    text: &str,
    query: &str,
    case_sensitive: bool,
    use_regex: bool,
    whole_word: bool,
) -> Vec<std::ops::Range<usize>> {
    let Some(re) = find_regex(query, case_sensitive, use_regex) else {
        return Vec::new();
    };
    if !whole_word || use_regex {
        return re
            .find_iter(text)
            .filter(|m| !m.is_empty())
            .map(|m| m.range())
            .collect();
    }
    // A match rejected for touching a word can hide one that starts inside
    // it (`a-a` in `xa-a-a`), so the search resumes one char later.
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(m) = re.find_at(text, at) {
        if m.is_empty() {
            break;
        }
        let before = text[..m.start()].chars().next_back();
        let after = text[m.end()..].chars().next();
        if before.is_some_and(is_word_char) || after.is_some_and(is_word_char) {
            at = m.start() + text[m.start()..].chars().next().map_or(1, char::len_utf8);
        } else {
            found.push(m.range());
            at = m.end();
        }
    }
    found
}

fn file_display_name(path: &Path) -> String {
    let raw = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    ellipsize_name(&raw, 40)
}

fn restart_message(version: &str) -> String {
    format!("rust-edit {version} is installed. Quit and start rust-edit again to use it.")
}

fn ellipsize_name(name: &str, max_chars: usize) -> String {
    let count = name.chars().count();
    if count <= max_chars {
        return name.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = name.chars().take(keep).collect();
    out.push('…');
    out
}

fn reload_prompt_message(buf: &Buffer) -> String {
    let name = buf
        .path
        .as_ref()
        .map(|p| file_display_name(p))
        .unwrap_or_else(|| "untitled".to_string());
    if buf.is_modified {
        format!("{name} changed on disk and you have unsaved edits. Reload and discard them?")
    } else {
        format!("{name} changed on disk. Reload?")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::CommandRunner;
    use std::fs;
    use std::path::Path;
    use std::time::Instant;

    fn idun_app_with_builtin_palette() -> App {
        let builtin = IdunPalette::builtin();
        let mut app = App::new(&[], true);
        app.idun_palette = builtin;
        app.config.idun_colors = IdunColors::from_palette(builtin);
        app
    }

    #[test]
    fn whole_word_finds_a_match_inside_a_rejected_one() {
        assert_eq!(
            find_matches_in_text("xa-a-a", "a-a", false, false, true),
            vec![3..6]
        );
    }

    #[test]
    fn idun_copy_does_not_require_a_display() {
        let mut app = App::new(&[], true);
        app.active_buffer_mut().insert_char('a');
        app.active_buffer_mut().select_all();
        app.copy_selection_or_line();
        app.active_buffer_mut().move_end(false);
        app.paste();
        let text = app.active_buffer().rope.to_string();
        assert_eq!(text.matches('a').count(), 2);
    }

    fn unique_temp_file(contents: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "rust-edit-open-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(&p, contents).unwrap();
        p
    }

    fn project_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rust-edit-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn one_function() -> Vec<crate::symbols::Symbol> {
        use crate::symbols::{Symbol, SymbolKind};
        vec![Symbol {
            name: "main".into(),
            kind: SymbolKind::Function,
            line: 0,
            byte: 3,
        }]
    }

    fn many_functions(count: usize) -> Vec<crate::symbols::Symbol> {
        use crate::symbols::{Symbol, SymbolKind};
        (0..count)
            .map(|line| Symbol {
                name: format!("fn{line}"),
                kind: SymbolKind::Function,
                line,
                byte: 0,
            })
            .collect()
    }

    #[test]
    fn resize_changes_the_focused_kind_and_survives_a_move() {
        use crate::ui::side_panel::{PanelKind, Side, PANEL_COLS};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(one_function());
        app.header_width.set(100);
        app.toggle_symbol_list(PanelKind::Functions);
        app.toggle_symbol_list(PanelKind::Variables);
        app.panel_focus = Some(Side::Left);
        app.resize_focused_panel(4);
        assert_eq!(app.panel_widths.get(PanelKind::Functions), PANEL_COLS + 4);
        assert_eq!(app.panel_widths.get(PanelKind::Variables), PANEL_COLS);
        app.move_panel(Side::Left, Side::Right);
        assert_eq!(app.panel_widths.get(PanelKind::Functions), PANEL_COLS + 4);
        assert_eq!(app.right_panel, Some(PanelKind::Functions));
    }

    #[test]
    fn resize_does_nothing_without_focus_or_past_the_editor_floor() {
        use crate::ui::side_panel::{PanelKind, PANEL_COLS};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(one_function());
        app.header_width.set(80);
        app.toggle_symbol_list(PanelKind::Functions);
        app.panel_focus = None;
        app.resize_focused_panel(1);
        assert_eq!(app.panel_widths.get(PanelKind::Functions), PANEL_COLS);
        app.panel_focus = Some(crate::ui::side_panel::Side::Left);
        app.panel_widths.set(PanelKind::Functions, 56);
        app.resize_focused_panel(1);
        assert_eq!(app.panel_widths.get(PanelKind::Functions), 56);
    }

    #[test]
    fn drag_sets_the_panel_width_from_the_pointer() {
        use crate::ui::side_panel::{PanelKind, Side, PANEL_COLS};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(one_function());
        app.header_width.set(80);
        app.toggle_symbol_list(PanelKind::Functions);
        app.left_panel_area
            .set(ratatui::layout::Rect::new(0, 1, PANEL_COLS, 10));
        app.resize_panel_to_pointer(Side::Left, 29);
        assert_eq!(app.panel_widths.get(PanelKind::Functions), 30);
        app.resize_panel_to_pointer(Side::Left, 70);
        assert_eq!(app.panel_widths.get(PanelKind::Functions), 56);
    }

    #[test]
    fn drag_at_the_cap_keeps_a_wider_saved_width() {
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(one_function());
        app.header_width.set(80);
        app.toggle_symbol_list(PanelKind::Functions);
        app.panel_widths.set(PanelKind::Functions, 60);
        app.left_panel_area
            .set(ratatui::layout::Rect::new(0, 1, 56, 10));
        app.resize_panel_to_pointer(Side::Left, 90);
        assert_eq!(app.panel_widths.get(PanelKind::Functions), 60);
    }

    #[test]
    fn opening_another_folder_keeps_a_list_that_is_still_on_screen() {
        use crate::ui::side_panel::PanelKind;
        let first = project_dir("projkeep-a");
        let second = project_dir("projkeep-b");
        let mut app = App::new(&[], false);
        app.symbol_override = Some(one_function());
        app.header_width.set(120);
        app.open_project_at(&first).unwrap();
        app.toggle_symbol_list(PanelKind::Variables);
        assert_eq!(app.left_panel, Some(PanelKind::Project));
        assert_eq!(app.right_panel, Some(PanelKind::Variables));
        app.header_width.set(80);
        app.open_project_at(&second).unwrap();
        assert_eq!(app.left_panel, Some(PanelKind::Project));
        assert_eq!(app.right_panel, Some(PanelKind::Variables));
        assert_eq!(app.panel_widths.project, 36);
        let _ = fs::remove_dir_all(&first);
        let _ = fs::remove_dir_all(&second);
    }

    fn panel_rect() -> ratatui::layout::Rect {
        // header row + 10 list rows. list_viewport() reads this cell.
        ratatui::layout::Rect::new(0, 2, 36, 11)
    }

    #[test]
    fn project_wheel_reaches_the_bottom_and_returns_to_the_top() {
        use crate::ui::side_panel::{self, PanelKind, Side};
        let root = project_dir("projscroll");
        for index in 0..40 {
            fs::write(root.join(format!("f{index}.txt")), "x\n").unwrap();
        }
        let mut app = App::new(&[], false);
        app.header_width.set(120);
        app.open_project_at(&root).unwrap();
        app.left_panel_area.set(panel_rect());
        let len = app.project_flat_rows().len();
        assert!(len >= 40, "{len}");
        let viewport = 10;
        assert_eq!(app.project_nav.selected, 0);

        app.scroll_panel(Side::Left, 30);
        side_panel::settle(&mut app.project_nav, len, viewport);
        assert_eq!(app.project_nav.scroll, 30);
        assert_eq!(app.project_nav.selected, 0);

        app.project_nav.selected = len - 1;
        app.project_nav.free_scroll = false;
        side_panel::settle(&mut app.project_nav, len, viewport);
        let pinned = app.project_nav.scroll;
        assert!(pinned > 0, "{pinned}");

        app.scroll_panel(Side::Left, -100);
        side_panel::settle(&mut app.project_nav, len, viewport);
        assert_eq!(app.project_nav.scroll, 0);
        assert_eq!(app.project_nav.selected, len - 1);
        assert_eq!(app.left_panel, Some(PanelKind::Project));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn project_scrollbar_drag_is_not_pulled_back_to_the_highlight() {
        use crate::ui::side_panel::{self, Side};
        let root = project_dir("projbar");
        for index in 0..40 {
            fs::write(root.join(format!("f{index}.txt")), "x\n").unwrap();
        }
        let mut app = App::new(&[], false);
        app.header_width.set(120);
        app.open_project_at(&root).unwrap();
        let area = panel_rect();
        app.left_panel_area.set(area);
        let len = app.project_flat_rows().len();
        // Scrollbar occupies the list column. The bottom cell is the ↓ cap and
        // maps to max scroll. See OverflowBar::target_for_row.
        let bottom = area.y + area.height - 1;
        app.scroll_panel_to_row(Side::Left, bottom);
        side_panel::settle(&mut app.project_nav, len, 10);
        assert_eq!(app.project_nav.scroll, len - 10);
        assert_eq!(app.project_nav.selected, 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn symbol_wheel_sticks_until_the_caret_changes_symbol() {
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(many_functions(30));
        let source = (0..30)
            .map(|i| format!("fn fn{i}() {{}}\n"))
            .collect::<String>();
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&source, None);
        app.header_width.set(120);
        app.toggle_symbol_list(PanelKind::Functions);
        app.panel_focus = None;
        app.left_panel_area.set(panel_rect());
        app.function_nav.selected = 0;
        app.function_nav.scroll = 0;

        app.scroll_panel(Side::Left, 12);
        app.sync_open_list(PanelKind::Functions, 10);
        assert_eq!(app.function_nav.scroll, 12);
        assert_eq!(app.function_nav.selected, 0);

        app.active_buffer_mut().cursor = app.active_buffer().rope.len_bytes();
        app.sync_open_list(PanelKind::Functions, 10);
        assert_eq!(app.function_nav.selected, 29);
        assert!(app.function_nav.scroll > 12);
    }

    #[test]
    fn symbol_scroll_resets_when_the_active_buffer_changes() {
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(many_functions(30));
        let source = (0..30)
            .map(|i| format!("fn fn{i}() {{}}\n"))
            .collect::<String>();
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&source, None);
        app.header_width.set(120);
        app.toggle_symbol_list(PanelKind::Functions);
        app.panel_focus = None;
        app.left_panel_area.set(panel_rect());
        app.scroll_panel(Side::Left, 12);
        app.sync_open_list(PanelKind::Functions, 10);
        assert_eq!(app.function_nav.scroll, 12);

        app.buffers
            .push(crate::buffer::Buffer::from_str("fn other() {}\n", None));
        app.switch_tab(1);
        app.sync_open_list(PanelKind::Functions, 10);
        assert_eq!(app.function_nav.selected, 0);
        assert_eq!(app.function_nav.scroll, 0);
        assert!(!app.function_nav.free_scroll);
    }

    #[test]
    fn enter_brings_the_wheeled_highlight_on_screen_before_activating() {
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], false);
        app.symbol_override = Some(many_functions(30));
        let source = (0..30)
            .map(|i| format!("fn fn{i}() {{}}\n"))
            .collect::<String>();
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&source, None);
        app.header_width.set(120);
        app.toggle_symbol_list(PanelKind::Functions);
        app.left_panel_area.set(panel_rect());
        app.scroll_panel(Side::Left, 12);
        assert_eq!(app.function_nav.scroll, 12);
        app.activate_focused_list();
        assert_eq!(app.function_nav.scroll, 0);
        assert!(!app.function_nav.free_scroll);
        assert_eq!(app.panel_focus, None);
    }

    #[test]
    fn opening_the_project_replaces_the_left_list_and_keeps_a_wide_right_list() {
        use crate::ui::side_panel::{PanelKind, Side};
        let root = project_dir("projwide");
        fs::write(root.join("README.md"), "hi\n").unwrap();
        let mut app = App::new(&[], false);
        app.symbol_override = Some(one_function());
        app.header_width.set(120);
        app.toggle_symbol_list(PanelKind::Functions);
        app.toggle_symbol_list(PanelKind::Variables);
        app.open_project_at(&root).unwrap();
        assert_eq!(app.left_panel, Some(PanelKind::Project));
        assert_eq!(app.right_panel, Some(PanelKind::Variables));
        assert_eq!(app.panel_focus, Some(Side::Left));
        assert_eq!(
            app.project_root.as_deref(),
            Some(fs::canonicalize(&root).unwrap().as_path())
        );
        assert!(app.config.recent_projects[0].contains("projwide"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn opening_the_project_on_80_columns_drops_the_right_list() {
        use crate::ui::side_panel::PanelKind;
        let root = project_dir("proj80");
        fs::write(root.join("README.md"), "hi\n").unwrap();
        let mut app = App::new(&[], false);
        app.symbol_override = Some(one_function());
        app.header_width.set(80);
        app.toggle_symbol_list(PanelKind::Functions);
        app.toggle_symbol_list(PanelKind::Variables);
        app.open_project_at(&root).unwrap();
        assert_eq!(app.left_panel, Some(PanelKind::Project));
        assert_eq!(app.right_panel, None);
        assert_eq!(
            app.format_status.as_deref(),
            Some("Window is too narrow for both panels")
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn hiding_the_project_keeps_the_folder_for_the_next_show() {
        use crate::ui::side_panel::{PanelKind, Side};
        let root = project_dir("projhide");
        fs::write(root.join("README.md"), "hi\n").unwrap();
        let mut app = App::new(&[], false);
        app.header_width.set(80);
        app.open_project_at(&root).unwrap();
        app.close_side(Side::Left);
        assert!(app.left_panel.is_none());
        assert!(app.project_root.is_some());
        app.toggle_project_browser();
        assert_eq!(app.left_panel, Some(PanelKind::Project));
        assert!(app.project_picker.is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn project_browser_with_no_folder_opens_the_picker() {
        let mut app = App::new(&[], false);
        app.toggle_project_browser();
        assert!(app.project_picker.is_some());
        assert_eq!(app.popup_focus(), Some(PopupFocus::ProjectFolder));
        assert!(app.left_panel.is_none());
    }

    #[test]
    fn project_picker_prunes_missing_folders_and_blocks_on_help() {
        let kept = project_dir("projkeep");
        let mut app = App::new(&[], false);
        app.config
            .recent_projects
            .push("/tmp/rust-edit-proj-gone".into());
        app.config.record_recent_project(&kept);
        app.show_project_picker();
        let names: Vec<_> = app
            .project_picker
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .map(|e| e.name.clone())
            .collect();
        assert!(names.iter().any(|n| n.contains("projkeep")));
        assert!(!names.iter().any(|n| n.contains("gone")));
        app.project_picker_cancel();
        app.open_help();
        app.show_project_picker();
        assert!(app.project_picker.is_none());
        assert_eq!(app.popup_focus(), Some(PopupFocus::Help));
        let _ = fs::remove_dir_all(&kept);
    }

    #[test]
    fn project_picker_enter_opens_and_delete_removes_one_recent() {
        use crossterm::event::KeyCode;
        let first = project_dir("projfirst");
        let second = project_dir("projsecond");
        fs::write(first.join("README.md"), "a\n").unwrap();
        let mut app = App::new(&[], false);
        app.header_width.set(80);
        // App::new loads the real config. Start from an empty list so Delete
        // is checked against the two folders this test records.
        app.config.recent_projects.clear();
        app.config.record_recent_project(&first);
        app.config.record_recent_project(&second);
        app.show_project_picker();
        app.project_picker_key(KeyCode::Delete);
        assert!(app.project_picker.is_some());
        assert_eq!(app.project_picker.as_ref().unwrap().entries.len(), 1);
        app.project_picker_key(KeyCode::Enter);
        assert!(app.project_picker.is_none());
        assert_eq!(
            app.left_panel,
            Some(crate::ui::side_panel::PanelKind::Project)
        );
        assert!(app
            .project_root
            .as_ref()
            .unwrap()
            .ends_with(app.project_root.as_ref().unwrap().file_name().unwrap()));
        let _ = fs::remove_dir_all(&first);
        let _ = fs::remove_dir_all(&second);
    }

    #[test]
    fn project_picker_escape_keeps_the_current_root() {
        use crossterm::event::KeyCode;
        let root = project_dir("projstay");
        let mut app = App::new(&[], false);
        app.header_width.set(80);
        app.open_project_at(&root).unwrap();
        app.show_project_picker();
        app.project_picker_key(KeyCode::Esc);
        assert!(app.project_picker.is_none());
        assert!(app
            .project_root
            .as_ref()
            .unwrap()
            .ends_with(std::fs::canonicalize(&root).unwrap().file_name().unwrap()));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn project_picker_browse_steps_into_dirs_and_use_folder_confirms() {
        use crate::ui::popups::project_folder::{PickerMode, FOCUS_LIST};
        use crossterm::event::KeyCode;
        let root = project_dir("projbrowse");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(root.join(".secret"), "").unwrap();
        let mut app = App::new(&[], false);
        app.header_width.set(100);
        app.open_project_at(&root).unwrap();
        app.close_side(crate::ui::side_panel::Side::Left);
        app.show_project_picker();
        assert_eq!(
            app.project_picker.as_ref().unwrap().cwd,
            fs::canonicalize(&root).unwrap()
        );
        app.project_picker_key(KeyCode::Tab);
        app.project_picker_key(KeyCode::Enter);
        {
            let state = app.project_picker.as_ref().unwrap();
            assert_eq!(state.mode, PickerMode::Browse);
            assert!(state.entries.iter().any(|e| e.name == "src"));
            assert!(!state.entries.iter().any(|e| e.name == ".secret"));
        }
        app.project_picker_toggle_hidden();
        assert!(app
            .project_picker
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .any(|e| e.name == ".secret"));
        app.project_picker_toggle_hidden();
        let src = app
            .project_picker
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .position(|e| e.name == "src")
            .unwrap();
        app.project_picker.as_mut().unwrap().selected = src;
        app.project_picker.as_mut().unwrap().button = FOCUS_LIST;
        app.project_picker_key(KeyCode::Enter);
        assert!(app.project_picker.as_ref().unwrap().cwd.ends_with("src"));
        let file = app
            .project_picker
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .position(|e| e.name == "main.rs")
            .unwrap();
        app.project_picker.as_mut().unwrap().selected = file;
        app.project_picker_key(KeyCode::Enter);
        assert!(app.project_picker.as_ref().unwrap().cwd.ends_with("src"));
        app.project_picker_key(KeyCode::Char('h'));
        assert_eq!(
            app.project_picker.as_ref().unwrap().cwd,
            fs::canonicalize(&root).unwrap()
        );
        app.project_picker_key(KeyCode::Tab);
        app.project_picker_key(KeyCode::Tab);
        app.project_picker_key(KeyCode::Enter);
        assert!(app.project_picker.is_none());
        assert_eq!(
            app.left_panel,
            Some(crate::ui::side_panel::PanelKind::Project)
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn project_picker_click_outside_cancels() {
        let root = project_dir("projclick");
        let mut app = App::new(&[], false);
        app.header_width.set(80);
        app.open_project_at(&root).unwrap();
        let root_name = app.project_root.clone();
        app.show_project_picker();
        app.project_picker_click(0, 0, ratatui::layout::Rect::new(0, 0, 80, 24));
        assert!(app.project_picker.is_none());
        assert_eq!(app.project_root, root_name);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn project_picker_recent_x_click_removes_the_clicked_row() {
        let first = project_dir("projx-a");
        let second = project_dir("projx-b");
        let third = project_dir("projx-c");
        let mut app = App::new(&[], false);
        app.config.recent_projects.clear();
        app.config.record_recent_project(&first);
        app.config.record_recent_project(&second);
        app.config.record_recent_project(&third);
        app.show_project_picker();
        // Newest is index 0. Leave the keyboard on the oldest row.
        app.project_picker.as_mut().unwrap().selected = 2;

        let area = ratatui::layout::Rect::new(0, 0, 80, 24);
        let popup = crate::ui::popups::file_browser::file_browser_rect(area, app.idun);
        let (start, _) = crate::ui::popups::file_browser::list_area(popup, false);
        let (x0, _) = crate::ui::popups::file_browser::recent_clear_x_range(popup);

        app.project_picker_click(x0 as usize, start, area);
        {
            let state = app.project_picker.as_ref().expect("picker stays open");
            assert!(
                state.entries.iter().all(|e| !e.name.contains("projx-c")),
                "the clicked row is the one that goes: {:?}",
                state.entries.iter().map(|e| &e.name).collect::<Vec<_>>()
            );
            assert!(
                state.entries[state.selected].name.contains("projx-a"),
                "keyboard selection stays on the same folder, got {}",
                state.entries[state.selected].name
            );
        }
        assert!(app.project_root.is_none());

        let selected = app.project_picker.as_ref().unwrap().selected;
        app.project_picker_click(x0 as usize, start + selected, area);
        {
            let state = app.project_picker.as_ref().unwrap();
            assert_eq!(state.entries.len(), 1);
            assert!(state.entries[0].name.contains("projx-b"));
            assert_eq!(state.selected, 0);
        }

        app.project_picker_click(x0 as usize, start + 5, area);
        {
            let state = app.project_picker.as_ref().unwrap();
            assert_eq!(state.entries.len(), 1);
            assert!(state.entries[0].name.contains("projx-b"));
        }
        assert!(app.project_root.is_none());

        let _ = fs::remove_dir_all(&first);
        let _ = fs::remove_dir_all(&second);
        let _ = fs::remove_dir_all(&third);
    }

    #[test]
    fn project_picker_arrows_move_recent_footer_buttons() {
        use crate::ui::popups::project_folder::FOCUS_LIST;
        use crossterm::event::KeyCode;
        let root = project_dir("projbtns");
        let other = project_dir("projbtns2");
        for idun in [false, true] {
            let mut app = App::new(&[], false);
            app.idun = idun;
            app.config.recent_projects.clear();
            app.config.record_recent_project(&root);
            app.config.record_recent_project(&other);
            app.show_project_picker();
            assert_eq!(app.project_picker.as_ref().unwrap().button, FOCUS_LIST);
            let selected = app.project_picker.as_ref().unwrap().selected;
            app.project_picker_key(KeyCode::Down);
            {
                let state = app.project_picker.as_ref().unwrap();
                assert_eq!(state.button, FOCUS_LIST);
                assert_ne!(state.selected, selected);
            }
            app.project_picker_key(KeyCode::Tab);
            assert_eq!(app.project_picker.as_ref().unwrap().button, 0);
            let selected = app.project_picker.as_ref().unwrap().selected;
            // Recent labels: 0 Browse, 1 Clear, 2 Cancel.
            for (key, expect) in [
                (KeyCode::Right, 1usize),
                (KeyCode::Right, 2),
                (KeyCode::Right, 0),
                (KeyCode::Left, 2),
                (KeyCode::Up, 1),
                (KeyCode::Down, 2),
                (KeyCode::Char('k'), 1),
                (KeyCode::Char('j'), 2),
            ] {
                app.project_picker_key(key);
                let state = app.project_picker.as_ref().unwrap();
                assert_eq!(state.button, expect, "{key:?} idun={idun}");
                assert_eq!(state.selected, selected, "list row stays put");
            }
            app.project_picker_key(KeyCode::BackTab);
            assert_eq!(app.project_picker.as_ref().unwrap().button, 1);
            app.project_picker_key(KeyCode::BackTab);
            assert_eq!(app.project_picker.as_ref().unwrap().button, 0);
            app.project_picker_key(KeyCode::BackTab);
            assert_eq!(app.project_picker.as_ref().unwrap().button, FOCUS_LIST);
            app.project_picker_key(KeyCode::BackTab);
            assert_eq!(app.project_picker.as_ref().unwrap().button, 2);
        }
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&other);
    }

    #[test]
    fn project_picker_browse_button_arrows_do_not_go_up() {
        use crate::ui::popups::project_folder::{PickerMode, FOCUS_LIST};
        use crossterm::event::KeyCode;
        let root = project_dir("projbtnup");
        fs::create_dir_all(root.join("src")).unwrap();
        for idun in [false, true] {
            let mut app = App::new(&[], false);
            app.idun = idun;
            app.header_width.set(100);
            app.open_project_at(&root).unwrap();
            app.show_project_picker();
            app.project_picker_key(KeyCode::Tab);
            app.project_picker_key(KeyCode::Enter);
            assert_eq!(
                app.project_picker.as_ref().unwrap().mode,
                PickerMode::Browse
            );
            assert_eq!(app.project_picker.as_ref().unwrap().button, FOCUS_LIST);
            let cwd = app.project_picker.as_ref().unwrap().cwd.clone();
            app.project_picker_key(KeyCode::Left);
            assert_eq!(
                app.project_picker.as_ref().unwrap().cwd,
                cwd.parent().unwrap()
            );
            assert_eq!(app.project_picker.as_ref().unwrap().button, FOCUS_LIST);
            app.project_picker_key(KeyCode::Tab);
            let parked = app.project_picker.as_ref().unwrap().cwd.clone();
            assert_eq!(app.project_picker.as_ref().unwrap().button, 0);
            // Browse labels: 0 Up, 1 Use folder, 2 Hidden, 3 Recent, 4 Cancel.
            app.project_picker_key(KeyCode::Left);
            {
                let state = app.project_picker.as_ref().unwrap();
                assert_eq!(state.cwd, parked, "Left on a button stays in the directory");
                assert_eq!(state.button, 4);
            }
            app.project_picker_key(KeyCode::Right);
            assert_eq!(app.project_picker.as_ref().unwrap().button, 0);
            app.project_picker_key(KeyCode::Down);
            assert_eq!(app.project_picker.as_ref().unwrap().button, 1);
            app.project_picker_key(KeyCode::Up);
            assert_eq!(app.project_picker.as_ref().unwrap().button, 0);
            app.project_picker_key(KeyCode::Char('h'));
            {
                let state = app.project_picker.as_ref().unwrap();
                assert_eq!(state.cwd, parked.parent().unwrap());
                assert_eq!(state.button, 0);
            }
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn project_picker_clear_empties_recents_and_stays_open() {
        use crossterm::event::KeyCode;
        let root = project_dir("projclear");
        let mut app = App::new(&[], false);
        app.config.record_recent_project(&root);
        app.show_project_picker();
        app.project_picker_key(KeyCode::Tab);
        app.project_picker_key(KeyCode::Tab);
        app.project_picker_key(KeyCode::Enter);
        assert!(app.project_picker.is_some());
        assert!(app.config.recent_projects.is_empty());
        assert!(app.project_picker.as_ref().unwrap().entries.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn enter_on_a_directory_expands_and_enter_on_a_file_opens_a_tab() {
        use crate::ui::side_panel::PanelKind;
        let root = project_dir("projopen");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        let mut app = App::new(&[], false);
        app.header_width.set(80);
        app.open_project_at(&root).unwrap();
        let src = app
            .project_flat_rows()
            .iter()
            .position(|row| row.name == "src")
            .unwrap();
        app.activate_project_index(src);
        assert!(app
            .project_flat_rows()
            .iter()
            .any(|row| row.name == "main.rs"));
        let main_at = app
            .project_flat_rows()
            .iter()
            .position(|row| row.name == "main.rs")
            .unwrap();
        app.activate_project_index(main_at);
        assert!(app.active_buffer().text().contains("fn main"));
        assert!(app
            .active_buffer()
            .path
            .as_ref()
            .unwrap()
            .ends_with("main.rs"));
        assert!(app.panel_focus.is_none());
        assert_eq!(app.left_panel, Some(PanelKind::Project));
        let src = app
            .project_flat_rows()
            .iter()
            .position(|row| row.name == "src")
            .unwrap();
        app.activate_project_index(src);
        assert!(!app
            .project_flat_rows()
            .iter()
            .any(|row| row.name == "main.rs"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_link_outside_the_project_does_not_expand() {
        let root = project_dir("projout");
        std::os::unix::fs::symlink("/tmp", root.join("out")).unwrap();
        let mut app = App::new(&[], false);
        app.header_width.set(80);
        app.open_project_at(&root).unwrap();
        let index = app
            .project_flat_rows()
            .iter()
            .position(|row| row.name == "out")
            .unwrap();
        app.activate_project_index(index);
        assert_eq!(
            app.format_status.as_deref(),
            Some("That link leaves the project folder")
        );
        assert!(
            !app.project_flat_rows()
                .iter()
                .find(|row| row.name == "out")
                .unwrap()
                .expanded
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn function_list_does_not_replace_the_project_on_a_narrow_window() {
        use crate::ui::side_panel::PanelKind;
        let root = project_dir("projfn");
        fs::write(root.join("README.md"), "hi\n").unwrap();
        let mut app = App::new(&[], false);
        app.symbol_override = Some(one_function());
        app.header_width.set(80);
        app.open_project_at(&root).unwrap();
        app.toggle_symbol_list(PanelKind::Functions);
        assert_eq!(app.left_panel, Some(PanelKind::Project));
        assert!(app.right_panel.is_none());
        assert_eq!(
            app.format_status.as_deref(),
            Some("Window is too narrow for both panels")
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn search_case_sensitive_default() {
        // Default (case-insensitive) matches both cases.
        let m = find_matches_in_text("Hello hello HELLO", "hello", false, false, false);
        assert_eq!(m.len(), 3, "case-insensitive should match all three");
        // First match is at byte 0.
        assert_eq!(m[0], 0..5);
    }

    #[test]
    fn search_case_sensitive_on() {
        let m = find_matches_in_text("Hello hello", "Hello", true, false, false);
        assert_eq!(m.len(), 1, "case-sensitive matches only exact case");
        assert_eq!(m[0], 0..5);
    }

    #[test]
    fn search_whole_word_excludes_substring() {
        // 'foo' inside 'foobar' must be excluded when whole_word is on.
        let m = find_matches_in_text("foo foobar foo", "foo", false, false, true);
        assert_eq!(m.len(), 2, "whole-word excludes embedded matches");
        assert_eq!(m[0], 0..3);
        assert_eq!(m[1], 11..14);
    }

    #[test]
    fn search_whole_word_off_includes_substring() {
        let m = find_matches_in_text("foobar", "foo", false, false, false);
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn search_regex_basic() {
        let m = find_matches_in_text("a1 b2 c3", r"\d", false, true, false);
        assert_eq!(m.len(), 3, "regex \\d matches all digits");
    }

    #[test]
    fn search_regex_case_insensitive() {
        // Regex mode honoring the case toggle via (?i).
        let m = find_matches_in_text("Cat cat CAT", "cat", false, true, false);
        assert_eq!(m.len(), 3, "case-insensitive regex matches all");
    }

    #[test]
    fn search_byte_offsets_valid_for_multibyte() {
        // Ensure returned byte offsets correctly index the original text even when
        // earlier characters are multi-byte (the old lowercase-haystack bug).
        let text = "ééHello"; // é is 2 bytes
        let m = find_matches_in_text(text, "hello", false, false, false);
        assert_eq!(m.len(), 1);
        let r = &m[0];
        assert_eq!(
            &text[r.start..r.end],
            "Hello",
            "byte range must slice the original"
        );
    }

    // ----- Empty-replace no-op regressions -----

    /// Build an App with one buffer holding `text` and a find state carrying
    /// `query`/`replace`, with matches already computed. Lets us exercise the
    /// replace paths without a live event loop.
    fn app_with_find(text: &str, query: &str, replace: &str) -> App {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().rope = ropey::Rope::from_str(text);
        let mut fs = FindState::new();
        fs.query = query.to_string();
        fs.replace = replace.to_string();
        app.find_state = Some(fs);
        app.update_find_matches();
        app
    }

    #[test]
    fn whole_word_treats_underscore_as_part_of_the_word() {
        let m = find_matches_in_text("foo_bar foo", "foo", true, false, true);
        assert_eq!(m, vec![8..11]);
    }

    #[test]
    fn replace_all_after_non_ascii_text_hits_the_match() {
        let mut app = app_with_find("é foo foo\n", "foo", "bar");
        app.replace_all();
        assert_eq!(app.active_buffer().text(), "é bar bar\n");
    }

    #[test]
    fn regex_replace_all_follows_the_case_toggle() {
        let mut app = app_with_find("Cat cat\n", "c(a)t", "d${1}g");
        if let Some(fs) = app.find_state.as_mut() {
            fs.use_regex = true;
            fs.case_sensitive = false;
        }
        app.update_find_matches();
        assert_eq!(app.find_state.as_ref().unwrap().matches.len(), 2);
        app.replace_all();
        assert_eq!(app.active_buffer().text(), "dag dag\n");
    }

    #[test]
    fn save_as_onto_another_file_asks_first() {
        let dir = std::env::temp_dir().join(format!("rust-edit-replace-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("other.txt");
        fs::write(&target, "keep\n").unwrap();
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("new");
        app.show_file_dialog(true);
        app.file_path_input = target.to_string_lossy().into_owned();
        app.close_file_dialog(0);
        assert!(app.show_confirm);
        assert_eq!(fs::read_to_string(&target).unwrap(), "keep\n");
        app.close_confirm(true);
        assert_eq!(fs::read_to_string(&target).unwrap(), "new");
        assert!(!app.show_file_dialog);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_current_empty_replace_is_noop() {
        // Regression: an empty Replace field used to delete the matched word.
        let mut app = app_with_find("Test Testing", "Test", "");
        let before = app.active_buffer().text();
        app.replace_current();
        assert_eq!(
            app.active_buffer().text(),
            before,
            "empty replace must not alter the buffer"
        );
    }

    #[test]
    fn replace_all_empty_replace_is_noop() {
        // Regression: empty Replace + replace-all used to delete every match.
        let mut app = app_with_find("Test Testing", "Test", "");
        let before = app.active_buffer().text();
        app.replace_all();
        assert_eq!(
            app.active_buffer().text(),
            before,
            "empty replace-all must not alter the buffer"
        );
    }

    #[test]
    fn replace_current_nonempty_replace_still_works() {
        // Sanity: a non-empty replacement still performs the replace.
        let mut app = app_with_find("Test Testing", "Test", "Hello");
        app.replace_current();
        // First match ("Test") is replaced; "Testing" is untouched (substring).
        assert_eq!(app.active_buffer().text(), "Hello Testing");
    }

    #[test]
    fn replace_all_bumps_generation_and_invalidates_highlights() {
        // Regression: replace-all used to assign a new rope without bumping
        // generation, so HighlightCache treated the fill as a hit and kept
        // painting pre-replace Span content.
        let mut app = app_with_find("foo foo", "foo", "bar");
        let gen_before = app.active_buffer().generation;
        app.refresh_highlight_cache(0, 5);
        let old = app.highlight_cache.line_spans(0).map(|s| {
            s.iter()
                .map(|sp| sp.content.to_string())
                .collect::<String>()
        });
        app.replace_all();
        assert_ne!(app.active_buffer().generation, gen_before);
        app.refresh_highlight_cache(0, 5);
        let new = app.highlight_cache.line_spans(0).map(|s| {
            s.iter()
                .map(|sp| sp.content.to_string())
                .collect::<String>()
        });
        assert!(
            new.as_ref().is_some_and(|s| s.contains("bar")),
            "highlight cache must show replaced text, got {new:?}"
        );
        assert!(
            old.as_ref().is_some_and(|s| s.contains("foo")),
            "pre-replace spans must still contain the original query, got {old:?}"
        );
    }

    #[test]
    fn highlight_cache_covers_wrapped_lines_after_width_change() {
        // Repro: wrap on, long lines, scrolled, then the editor gets narrower
        // (terminal resize). After applying the new viewport, every logical
        // line the wrapped renderer would visit must be in the cache.
        let text = (0..80)
            .map(|_| "x".repeat(80))
            .collect::<Vec<_>>()
            .join("\n");
        let mut app = App::new(&[], false);
        app.config.word_wrap = true;
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&text, None);
        app.editor_visible_lines.set(20);
        app.editor_visible_width.set(80);
        let b = app.active_buffer_mut();
        b.visible_lines = 20;
        b.visible_width = 80;
        b.word_wrap = true;
        b.tab_size = 4;
        b.scroll_offset = (100, 0);

        // Previous frame filled the cache at width 80 (logical start ≈ 100,
        // overscan → cache starts at line 36).
        app.refresh_highlight_cache(100, 20);
        assert!(
            app.highlight_cache.line_spans(35).is_none(),
            "precondition: wide fill must miss line 35 (overscan edge)"
        );

        // Resize: apply current frame size.
        app.apply_editor_viewport(20, 20);

        let buf = app.active_buffer();
        let vis = buf.visible_lines.max(1);
        let width = buf.visible_width.max(1);
        let (start, count) = crate::wrap::logical_window(
            &crate::wrap::compute_layout(&buf.rope, 0, buf.rope.len_lines(), width, buf.tab_size),
            buf.scroll_offset.0,
            vis,
        );
        let layout =
            crate::wrap::compute_layout(&buf.rope, 0, buf.line_count(), width, buf.tab_size);
        assert_eq!(
            start,
            crate::wrap::first_logical_line_for_screen_row(&layout, buf.scroll_offset.0),
            "cache window must start at the same logical line render_wrapped would paint"
        );
        for i in start..start + count {
            if i >= buf.line_count() {
                break;
            }
            assert!(
                app.highlight_cache.line_spans(i).is_some(),
                "after resize, cache must cover visible logical line {i} (window {start}+{count})"
            );
        }
    }

    // ----- File browser navigation regressions -----

    /// Helper: build an App whose active buffer carries the given path, with no
    /// real file IO needed for the buffer itself.
    fn app_with_buffer_path(path: &str) -> App {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().set_path(PathBuf::from(path));
        app
    }

    #[test]
    fn open_file_browser_canonicalizes_relative_buffer_path() {
        // Regression: launching with a relative file path used to seed a
        // relative `browser_cwd`, which broke `browser_go_up` (empty parent)
        // and left the browser stuck on an ENOENT error.
        // Use Cargo.toml at the crate root as the "buffer's file" so the
        // canonicalize call has a real, existing parent directory to resolve.
        let mut app = app_with_buffer_path("Cargo.toml");
        app.show_file_dialog = true;
        app.open_file_browser();

        assert!(
            app.browser_cwd.is_absolute(),
            "browser_cwd must be absolute after open_file_browser, got {:?}",
            app.browser_cwd
        );
        assert!(
            !app.browser_cwd.as_os_str().is_empty(),
            "browser_cwd must not be empty"
        );
        assert!(
            app.browser_error.is_none(),
            "initial listing must succeed, got error: {:?}",
            app.browser_error
        );
    }

    #[test]
    fn browser_go_up_never_yields_empty_cwd() {
        // Regression: `Path::new("src").parent()` returns `Some("")`, and
        // reading "" fails with ENOENT. After canonicalization + the
        // empty-parent guard, repeated ups must converge at the root without
        // ever producing an empty or relative cwd.
        let mut app = app_with_buffer_path("Cargo.toml");
        app.show_file_dialog = true;
        app.open_file_browser();
        assert!(app.browser_cwd.is_absolute());

        // Hammer "go up" far past any plausible depth — must stay valid.
        for _ in 0..64 {
            app.browser_go_up();
            assert!(
                !app.browser_cwd.as_os_str().is_empty(),
                "browser_cwd became empty after browser_go_up"
            );
            assert!(
                app.browser_cwd.is_absolute(),
                "browser_cwd must remain absolute, got {:?}",
                app.browser_cwd
            );
        }
        // We should have converged at the filesystem root.
        assert_eq!(app.browser_cwd.parent(), None);
    }

    #[test]
    fn empty_launch_creates_placeholder() {
        let app = App::new(&[], false);
        assert_eq!(app.buffers.len(), 1);
        assert!(app.buffers[0].is_initial);
        assert!(app.buffers[0].path.is_none());
        assert!(!app.buffers[0].is_modified);
    }

    #[test]
    fn new_tab_is_not_a_placeholder() {
        let mut app = App::new(&[], false);
        app.new_tab();
        assert_eq!(app.buffers.len(), 2);
        assert!(
            app.buffers[0].is_initial,
            "original startup tab stays initial"
        );
        assert!(
            !app.buffers[1].is_initial,
            "[+] tab must never be marked initial"
        );
    }

    #[test]
    fn closing_last_tab_creates_a_fresh_placeholder() {
        let mut app = App::new(&[], false);
        app.buffers[0].is_initial = false; // pretend it was a user tab
        app.close_current_tab();
        assert_eq!(app.buffers.len(), 1);
        assert!(app.buffers[0].is_initial);
        assert!(app.buffers[0].path.is_none());
        assert!(!app.buffers[0].is_modified);
    }

    #[test]
    fn confirming_close_of_last_modified_tab_creates_placeholder() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("x");
        app.show_confirm_dialog("Close tab with unsaved changes?", "close_tab");
        app.close_confirm(true);
        assert_eq!(app.buffers.len(), 1);
        assert!(app.buffers[0].is_initial);
        assert_eq!(app.buffers[0].text(), "");
    }

    #[test]
    fn close_tab_removes_the_specified_buffer_and_decrements_active() {
        let mut app = App::new(&[], false);
        app.new_tab();
        app.new_tab();
        assert_eq!(app.buffers.len(), 3);
        app.active = 2;
        // Close the middle tab (index 1), which sits before the active tab.
        app.close_tab(1);
        assert_eq!(app.buffers.len(), 2);
        assert_eq!(app.active, 1);
    }

    #[test]
    fn close_tab_before_active_decrements_active() {
        let mut app = App::new(&[], false);
        app.new_tab();
        app.new_tab();
        assert_eq!(app.buffers.len(), 3);
        app.active = 2;
        // Close index 0 (before active); active should shift down by one.
        app.close_tab(0);
        assert_eq!(app.buffers.len(), 2);
        assert_eq!(app.active, 1);
    }

    #[test]
    fn close_tab_after_active_leaves_active_unchanged() {
        let mut app = App::new(&[], false);
        app.new_tab();
        app.new_tab();
        assert_eq!(app.buffers.len(), 3);
        app.active = 0;
        // Close index 2 (after active); active stays put.
        app.close_tab(2);
        assert_eq!(app.buffers.len(), 2);
        assert_eq!(app.active, 0);
    }

    #[test]
    fn close_tab_out_of_range_is_noop() {
        let mut app = App::new(&[], false);
        let before = app.buffers.len();
        app.close_tab(99);
        assert_eq!(app.buffers.len(), before);
    }

    #[test]
    fn close_tab_modified_routes_to_confirm_dialog() {
        let mut app = App::new(&[], false);
        app.new_tab();
        app.active = 1;
        app.buffers[0].insert("dirty");
        app.close_tab(0);
        assert!(app.show_confirm);
        assert_eq!(app.confirm_action.as_deref(), Some("close_tab_index"));
        assert_eq!(app.confirm_index, Some(0));
    }

    #[test]
    fn close_tab_index_confirm_removes_the_stored_tab() {
        let mut app = App::new(&[], false);
        app.new_tab();
        app.new_tab();
        app.active = 2;
        app.buffers[1].insert("dirty");
        app.close_tab(1);
        assert!(app.show_confirm);
        app.close_confirm(true);
        assert_eq!(app.buffers.len(), 2);
        // index 1 removed; active was 2 and the removed tab preceded it.
        assert_eq!(app.active, 1);
    }

    #[test]
    fn close_tab_index_confirm_cancel_keeps_tab() {
        let mut app = App::new(&[], false);
        app.new_tab();
        app.buffers[0].insert("dirty");
        app.close_tab(0);
        assert!(app.show_confirm);
        app.close_confirm(false);
        assert_eq!(app.buffers.len(), 2);
        assert!(!app.show_confirm);
    }

    #[test]
    fn open_replaces_initial_placeholder() {
        let mut app = App::new(&[], false);
        let path = unique_temp_file("hello from disk");
        app.open_file_in_tab(&path).expect("open");
        assert_eq!(
            app.buffers.len(),
            1,
            "placeholder must be replaced, not appended"
        );
        assert_eq!(app.active, 0);
        assert_eq!(app.buffers[0].text(), "hello from disk");
        assert_eq!(app.buffers[0].path.as_deref(), Some(path.as_path()));
        assert!(!app.buffers[0].is_initial);
        assert!(!app.buffers[0].is_modified);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn open_keeps_modified_placeholder_and_appends() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("typed");
        let path = unique_temp_file("file");
        app.open_file_in_tab(&path).expect("open");
        assert_eq!(app.buffers.len(), 2);
        assert_eq!(app.buffers[0].text(), "typed");
        assert!(app.buffers[0].is_initial, "modified placeholder is kept");
        assert_eq!(app.buffers[1].path.as_deref(), Some(path.as_path()));
        assert_eq!(app.active, 1);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn open_read_error_changes_nothing() {
        let mut app = App::new(&[], false);
        let err = app
            .open_file_in_tab(Path::new("/this/does/not/exist/rust-edit-nope.txt"))
            .unwrap_err();
        assert!(!err.is_empty());
        assert_eq!(app.buffers.len(), 1);
        assert!(app.buffers[0].is_initial);
        assert_eq!(app.active, 0);
    }

    #[test]
    fn undone_typing_in_placeholder_is_still_replaced() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().insert("hello");
        app.active_buffer_mut().undo();
        assert!(!app.buffers[0].is_modified);
        let path = unique_temp_file("replaced");
        app.open_file_in_tab(&path).expect("open");
        assert_eq!(app.buffers.len(), 1);
        assert_eq!(app.buffers[0].text(), "replaced");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn inactive_placeholder_is_still_replaced_and_activated() {
        let mut app = App::new(&[], false);
        app.new_tab(); // active = 1, placeholder remains at 0
        assert_eq!(app.active, 1);
        let path = unique_temp_file("now-active");
        app.open_file_in_tab(&path).expect("open");
        assert_eq!(
            app.buffers.len(),
            2,
            "placeholder replaced in place; [+] kept"
        );
        assert_eq!(app.active, 0, "opened file becomes active");
        assert_eq!(app.buffers[0].path.as_deref(), Some(path.as_path()));
        assert!(app.buffers[1].path.is_none());
        assert!(!app.buffers[1].is_initial);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn syntax_off_spell_on_f7_replays_plain_outside_window() {
        let mut text = "// ok\n".repeat(149);
        text.push_str("fn zzzxnotaword() {} // teh\n");
        let misspell_line = 149usize;

        let mut app = App::new(&[], false);
        app.buffers[0].rope = ropey::Rope::from_str(&text);
        app.buffers[0].language = crate::buffer::Language::Rust;
        app.config.syntax_highlighting = false;
        app.config.set_spellcheck(true);
        app.apply_editor_viewport(10, 80);

        let byte =
            app.buffers[0].rope.line_to_byte(misspell_line) + "fn zzzxnotaword() {} // ".len();
        app.active_buffer_mut().cursor = byte;
        assert!(
            !app.spell_cache.covers_line(misspell_line),
            "caret line must sit outside the plain spell window"
        );
        assert!(app.highlight_cache.line_spans(0).is_none());

        app.open_spelling();
        let state = app
            .spelling
            .as_ref()
            .expect("F7 must find teh via plain replay");
        assert_eq!(state.word, "teh");
        assert!(
            state.suggestions.iter().any(|word| word == "the"),
            "{:?}",
            state.suggestions
        );
    }

    #[test]
    fn syntax_off_spell_on_marks_a_rust_comment() {
        let mut app = App::new(&[], false);
        app.buffers[0].rope = ropey::Rope::from_str("fn zzzxnotaword() {} // teh\n");
        app.buffers[0].language = crate::buffer::Language::Rust;
        app.config.syntax_highlighting = false;
        app.config.set_spellcheck(true);
        app.active_buffer_mut().local_edit_from = Some(0);
        app.apply_editor_viewport(10, 80);
        let line = "fn zzzxnotaword() {} // teh";
        let words: Vec<&str> = app
            .spell_cache
            .line_ranges(0)
            .iter()
            .map(|range| &line[range.clone()])
            .collect();
        assert!(words.contains(&"teh"), "{words:?}");
        assert!(!words.iter().any(|word| word.contains("zzzx")));
        assert!(app.highlight_cache.line_spans(0).is_none());
        assert!(app.active_buffer().local_edit_from.is_none());
    }

    #[test]
    fn syntax_off_does_not_parse_and_clears_edit_flags_when_spell_is_off() {
        let mut app = App::new(&[], false);
        app.buffers[0].rope = ropey::Rope::from_str("fn main() {}\n");
        app.buffers[0].language = crate::buffer::Language::Rust;
        app.config.syntax_highlighting = true;
        app.config.spellcheck = false;
        app.apply_editor_viewport(10, 40);
        assert!(app.highlight_cache.line_spans(0).is_some());

        app.config.set_syntax_highlighting(false);
        app.active_buffer_mut().local_edit_from = Some(0);
        app.active_buffer_mut().force_rehighlight = true;
        app.highlight_cache.reset_parse_counter();
        app.apply_editor_viewport(10, 40);
        assert!(app.highlight_cache.line_spans(0).is_none());
        assert_eq!(app.highlight_cache.lines_parsed(), 0);
        assert!(app.active_buffer().local_edit_from.is_none());
        assert!(!app.active_buffer().force_rehighlight);

        app.toggle_syntax_highlighting();
        app.apply_editor_viewport(10, 40);
        assert!(app.highlight_cache.line_spans(0).is_some());
    }

    #[test]
    fn each_tab_keeps_its_own_highlight_cache() {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().is_initial = false;
        app.active_buffer_mut().rope = ropey::Rope::from_str("fn main() {}\n");
        app.active_buffer_mut().language = crate::buffer::Language::Rust;
        app.refresh_highlight_cache(0, 1);
        let first = app.highlight_cache.line_spans(0).map(<[_]>::to_vec);
        let parsed = app.highlight_cache.lines_parsed();
        let path = unique_temp_file("plain text");
        app.open_file_in_tab(&path).expect("open");
        app.refresh_highlight_cache(0, 1);
        let second = app.highlight_cache.line_spans(0).map(<[_]>::to_vec);
        assert_ne!(first, second, "the new tab gets its own spans");
        app.switch_tab(-1);
        app.refresh_highlight_cache(0, 1);
        assert_eq!(app.highlight_cache.line_spans(0).map(<[_]>::to_vec), first);
        assert_eq!(
            app.highlight_cache.lines_parsed(),
            parsed,
            "returning parses nothing new"
        );
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn open_same_file_twice_focuses_existing_tab() {
        let path = unique_temp_file("once");
        let mut app = App::new(&[], false);
        app.open_file_in_tab(&path).unwrap();
        app.new_tab();
        assert_eq!(app.buffers.len(), 2);
        assert_eq!(app.active, 1);
        app.open_file_in_tab(&path).unwrap();
        assert_eq!(app.buffers.len(), 2, "must not duplicate");
        assert_eq!(app.active, 0, "existing tab focused");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn open_relative_and_absolute_path_are_the_same_tab() {
        let rel = PathBuf::from("Cargo.toml");
        let abs = std::fs::canonicalize(&rel).expect("Cargo.toml must exist");
        let mut app = App::new(&[], false);
        app.open_file_in_tab(&rel).unwrap();
        app.open_file_in_tab(&abs).unwrap();
        assert_eq!(
            app.buffers.len(),
            1,
            "relative vs absolute must not duplicate"
        );
        assert_eq!(app.active, 0);
    }

    #[test]
    fn duplicate_check_falls_back_to_raw_path_when_canonicalize_fails() {
        // A buffer whose path no longer exists cannot be canonicalized.
        let mut app = App::new(&[], false);
        let gone = PathBuf::from("/definitely/missing/rust-edit-gone-file.rs");
        app.buffers[0].set_path(gone.clone());
        app.buffers[0].is_initial = false;
        // Directly exercise the matcher (open_file_in_tab would fail at read — rule 1).
        assert_eq!(app.index_of_open_path(&gone), Some(0));
    }

    #[test]
    fn plus_created_empty_tab_is_never_replaced() {
        // Start with a real file so the only empty tab is the [+] one.
        let first = unique_temp_file("first");
        let mut app = App::new(&[first.to_string_lossy().to_string()], false);
        assert_eq!(app.buffers.len(), 1);
        assert!(!app.buffers[0].is_initial);
        app.new_tab();
        assert!(!app.buffers[1].is_initial);
        let second = unique_temp_file("second");
        app.open_file_in_tab(&second).unwrap();
        assert_eq!(
            app.buffers.len(),
            3,
            "[+] empty tab must be kept; file appended"
        );
        assert!(app.buffers[1].path.is_none());
        assert!(!app.buffers[1].is_initial);
        assert_eq!(app.buffers[2].path.as_deref(), Some(second.as_path()));
        assert_eq!(app.active, 2);
        let _ = fs::remove_file(&first);
        let _ = fs::remove_file(&second);
    }

    #[test]
    fn open_appends_when_app_started_with_a_file() {
        let first = unique_temp_file("one");
        let mut app = App::new(&[first.to_string_lossy().to_string()], false);
        let second = unique_temp_file("two");
        app.open_file_in_tab(&second).unwrap();
        assert_eq!(app.buffers.len(), 2);
        assert_eq!(app.active, 1);
        assert_eq!(app.buffers[0].path.as_deref(), Some(first.as_path()));
        assert_eq!(app.buffers[1].path.as_deref(), Some(second.as_path()));
        let _ = fs::remove_file(&first);
        let _ = fs::remove_file(&second);
    }

    #[test]
    fn placeholder_after_closing_last_tab_is_replaceable() {
        let first = unique_temp_file("closing");
        let mut app = App::new(&[first.to_string_lossy().to_string()], false);
        app.close_current_tab(); // unmodified → reset to placeholder
        assert_eq!(app.buffers.len(), 1);
        assert!(app.buffers[0].is_initial);
        let second = unique_temp_file("after-close");
        app.open_file_in_tab(&second).unwrap();
        assert_eq!(app.buffers.len(), 1, "reset placeholder must be replaced");
        assert_eq!(app.buffers[0].path.as_deref(), Some(second.as_path()));
        assert_eq!(app.active, 0);
        let _ = fs::remove_file(&first);
        let _ = fs::remove_file(&second);
    }

    #[test]
    fn file_dialog_open_replaces_placeholder() {
        let mut app = App::new(&[], false);
        let path = unique_temp_file("from-dialog");
        app.show_file_dialog(false);
        app.file_path_input = path.to_string_lossy().to_string();
        app.close_file_dialog(0); // Open
        assert!(!app.show_file_dialog, "success must dismiss the dialog");
        assert_eq!(app.buffers.len(), 1, "dialog must use open_file_in_tab");
        assert_eq!(app.buffers[0].text(), "from-dialog");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn file_dialog_open_error_keeps_dialog_and_buffers() {
        let mut app = App::new(&[], false);
        app.show_file_dialog(false);
        app.file_path_input = "/this/does/not/exist/rust-edit-nope.txt".into();
        app.close_file_dialog(0);
        assert!(app.show_file_dialog, "error must keep the dialog open");
        assert!(
            app.file_dialog_message.starts_with("Open error:"),
            "got {:?}",
            app.file_dialog_message
        );
        assert_eq!(app.buffers.len(), 1);
        assert!(app.buffers[0].is_initial);
    }

    #[test]
    fn popup_focus_prefers_confirm_over_other_popups() {
        let mut app = App::new(&[], false);
        app.show_help = true;
        app.show_file_dialog = true;
        app.show_file_browser = true;
        assert_eq!(app.popup_focus(), Some(PopupFocus::FileBrowser));
        app.show_confirm_dialog("Quit with unsaved changes?", "quit");
        assert_eq!(app.popup_focus(), Some(PopupFocus::Confirm));
    }

    #[test]
    fn popup_focus_file_browser_over_file_dialog() {
        let mut app = App::new(&[], false);
        app.show_file_dialog = true;
        assert_eq!(app.popup_focus(), Some(PopupFocus::FileDialog));
        app.show_file_browser = true;
        assert_eq!(app.popup_focus(), Some(PopupFocus::FileBrowser));
    }

    #[test]
    fn opening_a_second_popup_is_a_noop() {
        let mut app = App::new(&[], false);
        app.open_configure();
        app.open_themes();
        app.show_file_dialog(false);
        app.compute_and_show_word_count();
        app.open_help();
        assert!(app.show_configure);
        assert!(!app.show_themes);
        assert!(!app.show_file_dialog);
        assert!(!app.show_word_count);
        assert!(!app.show_help);
        assert_eq!(app.popup_focus(), Some(PopupFocus::Configure));
    }

    #[test]
    fn word_count_sets_info_popup_title() {
        let mut app = App::new(&[], false);
        app.compute_and_show_word_count();
        assert_eq!(app.info_popup_title, "Word Count");
        assert_eq!(app.popup_focus(), Some(PopupFocus::WordCount));
    }

    #[test]
    fn idun_word_count_is_a_status_line() {
        let mut app = App::new(&[], true);
        app.active_buffer_mut().insert("one two");
        app.compute_and_show_word_count();
        assert!(!app.show_word_count);
        assert_eq!(app.format_status.as_deref(), Some("2 words, 7 chars"));
        let status = crate::ui::status::status_line(&app, 80);
        assert!(status.contains("2 words, 7 chars"), "{status}");
        assert!(status.chars().count() <= 80, "{status}");

        app.active_buffer_mut().selection = Some(0..3);
        app.compute_and_show_word_count();
        assert_eq!(
            app.format_status.as_deref(),
            Some("2 words, 7 chars, 1 word")
        );
    }

    fn app_with_update_result(outcome: update::Outcome) -> App {
        let mut app = App::with_config(&[], false, Config::default(), None);
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(outcome).unwrap();
        app.update_job = Some(rx);
        app
    }

    fn release(version: &str) -> update::Release {
        update::Release {
            version: version.into(),
            bundle: String::new(),
        }
    }

    #[test]
    fn a_new_release_waits_until_nobody_is_typing_and_nothing_is_open() {
        let mut app = app_with_update_result(update::Outcome::Checked(Ok(Some(release("9.0.0")))));
        assert!(!app.poll_update(false));
        app.open_help();
        assert!(!app.poll_update(true));
        assert_eq!(app.popup_focus(), Some(PopupFocus::Help));
        app.close_help();
        assert!(app.poll_update(true));
        assert_eq!(app.popup_focus(), Some(PopupFocus::Update));
        assert!(app.update_job.is_none());
    }

    #[test]
    fn a_skipped_release_returns_only_when_asked_for() {
        let mut app = app_with_update_result(update::Outcome::Checked(Ok(Some(release("9.0.0")))));
        app.poll_update(true);
        app.update_prompt_choose(2);
        assert!(app.update_prompt.is_none());
        assert_eq!(app.config.skipped_version, "9.0.0");

        for (version, asked, shown) in [
            ("9.0.0", false, false),
            ("9.0.0", true, true),
            ("9.0.1", false, true),
        ] {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(update::Outcome::Checked(Ok(Some(release(version)))))
                .unwrap();
            app.update_job = Some(rx);
            app.update_asked = asked;
            app.poll_update(true);
            assert_eq!(app.update_prompt.take().is_some(), shown, "{version}");
        }
    }

    #[test]
    fn a_failed_check_is_quiet_at_startup_and_reported_when_asked_for() {
        let failed = || update::Outcome::Checked(Err("no network".into()));
        let mut app = app_with_update_result(failed());
        assert!(!app.poll_update(true));
        assert_eq!(app.format_status, None);

        let mut app = app_with_update_result(failed());
        app.update_asked = true;
        assert!(app.poll_update(true));
        assert!(app.word_count_text.contains("no network"));
    }

    #[test]
    fn an_install_reports_when_it_is_done_and_is_not_offered_again() {
        let mut app = app_with_update_result(update::Outcome::Installed(Err("disk full".into())));
        app.update_prompt = Some(UpdatePrompt::new(release("9.0.0")));
        assert!(app.poll_update(false));
        assert!(app.update_prompt.is_none());
        assert!(app.word_count_text.contains("disk full"));

        let mut app = app_with_update_result(update::Outcome::Installed(Ok(release("9.0.0"))));
        assert!(!app.poll_update(false), "hidden, and the user is typing");
        assert!(app.poll_update(true));
        assert!(app.word_count_text.contains("9.0.0 is installed"));
        app.close_word_count();
        app.can_update = true;
        app.check_for_updates();
        assert!(app.update_job.is_none());
        assert!(app.word_count_text.contains("9.0.0 is installed"));
    }

    #[test]
    fn a_copy_without_the_installer_points_at_the_releases_page() {
        let mut app = App::with_config(&[], false, Config::default(), None);
        app.check_for_updates();
        assert!(app.update_job.is_none());
        assert!(app.word_count_text.contains("/releases"));
    }

    #[test]
    fn show_info_popup_reuses_word_count_focus() {
        let mut app = App::new(&[], false);
        app.show_info_popup("Format Document", "rustfmt failed".into());
        assert_eq!(app.info_popup_title, "Format Document");
        assert_eq!(app.word_count_text, "rustfmt failed");
        assert_eq!(app.popup_focus(), Some(PopupFocus::WordCount));
    }

    #[test]
    fn show_info_popup_does_not_steal_other_popups() {
        let mut app = App::new(&[], false);
        app.open_configure();
        app.show_info_popup("Format Document", "nope".into());
        assert!(app.show_configure);
        assert!(!app.show_word_count);
        assert_eq!(app.popup_focus(), Some(PopupFocus::Configure));
    }

    #[test]
    fn quit_confirm_opens_on_top_without_closing_underlying_popup() {
        let mut app = App::new(&[], false);
        app.open_configure();
        app.active_buffer_mut().insert("unsaved");
        app.request_quit();
        assert!(app.show_configure);
        assert!(app.show_confirm);
        assert_eq!(app.confirm_action.as_deref(), Some("quit"));
        assert_eq!(app.popup_focus(), Some(PopupFocus::Confirm));
        app.close_confirm(false);
        assert!(!app.show_confirm);
        assert!(app.show_configure);
        assert_eq!(app.popup_focus(), Some(PopupFocus::Configure));
    }

    #[test]
    fn file_browser_may_open_over_file_dialog_only() {
        let mut app = App::new(&[], false);
        app.open_configure();
        app.open_file_browser();
        assert!(
            !app.show_file_browser,
            "browser must not stack on configure"
        );
        app.close_configure();
        app.show_file_dialog(false);
        app.open_file_browser();
        assert!(app.show_file_dialog);
        assert!(app.show_file_browser);
        assert_eq!(app.popup_focus(), Some(PopupFocus::FileBrowser));
    }

    #[test]
    fn open_menu_is_blocked_while_a_popup_is_focused() {
        let mut app = App::new(&[], false);
        app.open_configure();
        app.open_menu("File");
        assert!(app.active_menu.is_none());
    }

    #[test]
    fn cycle_open_menu_wraps_and_resets_selection() {
        let mut app = App::new(&[], false);
        app.cycle_open_menu(true);
        assert!(app.active_menu.is_none());

        app.open_menu("File");
        app.menu_selected = 3;
        app.cycle_open_menu(true);
        assert_eq!(app.active_menu.as_deref(), Some("Edit"));
        assert_eq!(app.menu_selected, 0);

        app.cycle_open_menu(true);
        assert_eq!(app.active_menu.as_deref(), Some("Tools"));
        app.cycle_open_menu(true);
        assert_eq!(app.active_menu.as_deref(), Some("Settings"));
        app.cycle_open_menu(true);
        assert_eq!(app.active_menu.as_deref(), Some("File"));

        app.cycle_open_menu(false);
        assert_eq!(app.active_menu.as_deref(), Some("Settings"));
        app.cycle_open_menu(false);
        assert_eq!(app.active_menu.as_deref(), Some("Tools"));
        app.cycle_open_menu(false);
        assert_eq!(app.active_menu.as_deref(), Some("Edit"));
        app.cycle_open_menu(false);
        assert_eq!(app.active_menu.as_deref(), Some("File"));
    }

    #[test]
    fn open_menu_still_toggles_the_same_name_closed() {
        let mut app = App::new(&[], false);
        app.open_menu("File");
        assert_eq!(app.active_menu.as_deref(), Some("File"));
        app.open_menu("File");
        assert!(app.active_menu.is_none());
    }

    #[test]
    fn save_browser_use_folder_fills_cwd_plus_basename() {
        let mut app = App::new(&[], false);
        app.show_file_dialog = true;
        app.file_dialog_is_save = true;
        app.browser_origin_is_save = true;
        app.browser_cwd = PathBuf::from("/tmp/outdir");
        app.browser_filename = "widget.rs".into();
        app.show_file_browser = true;

        app.browser_use_current_folder();

        assert!(!app.show_file_browser);
        assert_eq!(app.file_path_input, "/tmp/outdir/widget.rs");
        assert_eq!(app.file_dialog_selected, 0);
    }

    #[test]
    fn save_browser_use_folder_empty_name_stays_open_without_untitled() {
        let mut app = App::new(&[], false);
        app.show_file_dialog = true;
        app.file_dialog_is_save = true;
        app.file_path_input.clear();
        app.browser_origin_is_save = true;
        app.browser_cwd = PathBuf::from("/tmp/outdir");
        app.browser_filename.clear();
        app.show_file_browser = true;

        app.browser_use_current_folder();

        assert!(
            app.show_file_browser,
            "empty Name field must not confirm the folder"
        );
        assert!(
            !app.file_path_input.contains("untitled"),
            "must not invent untitled; got {:?}",
            app.file_path_input
        );
        assert_eq!(
            app.browser_button_selected,
            crate::ui::popups::file_browser::FOCUS_FILENAME
        );
        assert!(app
            .browser_error
            .as_deref()
            .is_some_and(|e| e.contains("filename")));
    }

    #[test]
    fn save_browser_open_seeds_filename_from_path_input() {
        let mut app = App::new(&[], false);
        app.show_file_dialog(true);
        app.file_path_input = "/old/path/widget.rs".into();
        app.open_file_browser();
        assert_eq!(app.browser_filename, "widget.rs");
    }

    #[test]
    fn save_browser_open_seeds_empty_filename_for_untitled_buffer() {
        let mut app = App::new(&[], false);
        app.show_file_dialog(true);
        assert!(app.active_buffer().path.is_none());
        // file_path_input is now pre-filled with last_save_directory + untitled.txt
        // for Save As dialogs, and browser_filename is seeded from it
        app.open_file_browser();
        assert_eq!(
            app.browser_filename, "untitled.txt",
            "new buffers should seed untitled.txt; got {:?}",
            app.browser_filename
        );
    }

    #[test]
    fn open_browser_confirm_still_ignores_directories() {
        let mut app = App::new(&[], false);
        app.show_file_dialog = true;
        app.file_dialog_is_save = false;
        app.file_path_input.clear();
        app.browser_origin_is_save = false;
        app.browser_selected = 0;
        app.browser_entries = vec![crate::ui::popups::file_browser::BrowserEntry {
            name: "src".into(),
            is_dir: true,
            path: PathBuf::from("/tmp/src"),
        }];
        app.show_file_browser = true;

        app.close_file_browser(true);

        assert!(
            app.file_path_input.is_empty(),
            "Open must not confirm a directory"
        );
        assert!(!app.show_file_browser);
    }

    #[test]
    fn open_browser_footer_unchanged() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = false;
        // Dir mode: index 1 is the toggle *to* Recent, labelled "[ Recent ]".
        assert_eq!(
            app.browser_footer_labels(),
            ["[ Up ]", "[ Recent ]", "[ Hidden: off ]", "[ Cancel ]"]
        );
    }

    #[test]
    fn open_browser_recent_footer_is_clear_mode_hidden_cancel() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = false;
        app.browser_mode = crate::ui::popups::file_browser::BrowserMode::Recent;
        assert_eq!(
            app.browser_footer_labels(),
            ["[ Clear ]", "[ Browse ]", "[ Hidden: off ]", "[ Cancel ]"]
        );
    }

    fn seed_recent_files(app: &mut App, paths: &[PathBuf]) {
        app.config.recent_files = paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
    }

    #[test]
    fn remove_recent_at_drops_that_entry_and_keeps_the_browser_open() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = false;
        app.browser_mode = crate::ui::popups::file_browser::BrowserMode::Recent;
        app.show_file_browser = true;
        let a = unique_temp_file("a");
        let b = unique_temp_file("b");
        let c = unique_temp_file("c");
        seed_recent_files(&mut app, &[a.clone(), b.clone(), c.clone()]);
        app.refresh_recent();
        app.browser_selected = 1;
        app.remove_recent_at(1);
        assert_eq!(
            app.config.recent_files,
            vec![
                a.to_string_lossy().into_owned(),
                c.to_string_lossy().into_owned(),
            ]
        );
        assert_eq!(app.browser_entries.len(), 2);
        assert_eq!(app.browser_selected, 1, "selection stays on the next row");
        assert!(app.show_file_browser);
    }

    #[test]
    fn remove_recent_at_last_row_clamps_selection() {
        let mut app = App::new(&[], false);
        app.browser_mode = crate::ui::popups::file_browser::BrowserMode::Recent;
        let a = unique_temp_file("last-a");
        let b = unique_temp_file("last-b");
        seed_recent_files(&mut app, &[a, b]);
        app.refresh_recent();
        app.browser_selected = 1;
        app.remove_recent_at(1);
        assert_eq!(app.config.recent_files.len(), 1);
        assert_eq!(app.browser_selected, 0);
    }

    #[test]
    fn clear_recent_files_empties_browser_and_stays_open() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = false;
        app.browser_mode = crate::ui::popups::file_browser::BrowserMode::Recent;
        app.show_file_browser = true;
        let a = unique_temp_file("clr");
        seed_recent_files(&mut app, &[a]);
        app.refresh_recent();
        app.clear_recent_files();
        assert!(app.config.recent_files.is_empty());
        assert!(app.browser_entries.is_empty());
        assert!(app.show_file_browser);
    }

    #[test]
    fn open_browser_recent_footer_zero_clears_recents() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = false;
        app.browser_mode = crate::ui::popups::file_browser::BrowserMode::Recent;
        app.show_file_browser = true;
        let a = unique_temp_file("footer-clr");
        seed_recent_files(&mut app, &[a]);
        app.refresh_recent();
        app.browser_activate_footer(0);
        assert!(app.config.recent_files.is_empty());
        assert!(app.show_file_browser);
    }

    #[test]
    fn refresh_recent_prunes_missing_files_from_config_and_list() {
        let mut app = App::new(&[], false);
        app.browser_mode = crate::ui::popups::file_browser::BrowserMode::Recent;
        let keep = unique_temp_file("prune-keep");
        let gone = unique_temp_file("prune-gone");
        seed_recent_files(&mut app, &[keep.clone(), gone.clone()]);
        fs::remove_file(&gone).unwrap();
        app.refresh_recent();
        assert_eq!(
            app.config.recent_files,
            vec![keep.to_string_lossy().into_owned()]
        );
        assert_eq!(app.browser_entries.len(), 1);
        assert_eq!(app.browser_entries[0].path, keep);
    }

    #[test]
    fn save_browser_footer_is_use_folder_up_hidden_cancel() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = true;
        assert_eq!(
            app.browser_footer_labels(),
            ["[ Use folder ]", "[ Up ]", "[ Hidden: off ]", "[ Cancel ]"]
        );
    }

    #[test]
    fn browser_use_current_folder_is_noop_for_open() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = false;
        app.file_path_input = "keep-me".into();
        app.browser_cwd = PathBuf::from("/tmp");
        app.show_file_browser = true;
        app.browser_use_current_folder();
        assert!(app.show_file_browser);
        assert_eq!(app.file_path_input, "keep-me");
    }

    #[test]
    fn save_browser_activate_footer_zero_uses_folder() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = true;
        app.browser_filename = "notes.md".into();
        app.browser_cwd = PathBuf::from("/tmp/outdir");
        app.show_file_browser = true;
        app.browser_activate_footer(0);
        assert!(!app.show_file_browser);
        assert_eq!(app.file_path_input, "/tmp/outdir/notes.md");
    }

    #[test]
    fn open_browser_activate_footer_zero_goes_up() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = false;
        app.browser_cwd = PathBuf::from("/tmp/outdir");
        app.browser_activate_footer(0);
        assert_eq!(app.browser_cwd, PathBuf::from("/tmp"));
    }

    #[test]
    fn open_browser_activate_footer_one_toggles_recent() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = false;
        assert_eq!(
            app.browser_mode,
            crate::ui::popups::file_browser::BrowserMode::Dir
        );
        app.browser_activate_footer(1);
        assert_eq!(
            app.browser_mode,
            crate::ui::popups::file_browser::BrowserMode::Recent
        );
    }

    #[test]
    fn open_browser_activate_footer_three_cancels() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = false;
        app.show_file_browser = true;
        app.file_path_input = "keep".into();
        app.browser_activate_footer(3);
        assert!(!app.show_file_browser);
        assert_eq!(app.file_path_input, "keep");
    }

    #[test]
    fn save_browser_activate_footer_one_goes_up() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = true;
        app.browser_cwd = PathBuf::from("/tmp/outdir");
        app.browser_activate_footer(1);
        assert_eq!(app.browser_cwd, PathBuf::from("/tmp"));
    }

    #[test]
    fn save_browser_activate_footer_three_cancels() {
        let mut app = App::new(&[], false);
        app.browser_origin_is_save = true;
        app.show_file_browser = true;
        app.file_path_input = "keep".into();
        app.browser_activate_footer(3);
        assert!(!app.show_file_browser);
        assert_eq!(app.file_path_input, "keep");
    }

    #[test]
    fn close_file_browser_file_confirm_focuses_action_button() {
        let mut app = App::new(&[], false);
        app.file_dialog_selected = 2;
        app.browser_entries = vec![crate::ui::popups::file_browser::BrowserEntry {
            name: "a.rs".into(),
            is_dir: false,
            path: PathBuf::from("/tmp/a.rs"),
        }];
        app.browser_selected = 0;
        app.show_file_browser = true;
        app.close_file_browser(true);
        assert_eq!(app.file_path_input, "/tmp/a.rs");
        assert_eq!(app.file_dialog_selected, 0);
    }

    #[test]
    fn sync_tab_strip_reveals_active_and_clamps() {
        let mut app = App::new(&[], false);
        while app.buffers.len() < 8 {
            app.new_tab();
        }
        app.active = 7;
        app.tab_scroll = 0;
        app.clamp_tab_strip(80);
        app.ensure_active_tab_visible();
        let names = app.tab_names();
        let layout = crate::ui::header::layout_tab_strip(&names, 80, app.tab_scroll);
        assert!(layout.tabs.iter().any(|t| t.index == 7));
    }

    #[test]
    fn clamp_tab_strip_does_not_snap_active_into_view() {
        let mut app = App::new(&[], false);
        while app.buffers.len() < 8 {
            app.new_tab();
        }
        app.active = 0;
        app.clamp_tab_strip(80);
        app.scroll_tab_strip(1);
        app.clamp_tab_strip(80);
        assert!(app.tab_scroll > 0);
    }

    #[test]
    fn gutter_width_is_six_when_line_numbers_shown() {
        let mut app = App::new(&[], false);
        app.config.show_line_numbers = true;
        assert_eq!(app.gutter_width(), Buffer::GUTTER_WIDTH);
        assert_eq!(app.gutter_width(), 6);
    }

    #[test]
    fn gutter_width_is_zero_when_line_numbers_hidden() {
        let mut app = App::new(&[], false);
        app.config.show_line_numbers = false;
        assert_eq!(app.gutter_width(), 0);
    }

    #[test]
    fn toggle_comment_markdown_wraps_html_and_json_notices() {
        let mut md = App::new(&[], false);
        md.buffers[0] = Buffer::from_str("hello\n", Some(PathBuf::from("note.md")));
        md.toggle_line_comment();
        assert_eq!(md.active_buffer().text(), "<!-- hello -->\n");
        assert!(md.format_status.is_none());

        let mut json = App::new(&[], false);
        json.buffers[0] = Buffer::from_str("{}", Some(PathBuf::from("a.json")));
        json.toggle_line_comment();
        assert_eq!(json.active_buffer().text(), "{}");
        assert_eq!(
            json.format_status.as_deref(),
            Some("No comment for this file")
        );
    }

    #[test]
    fn toggle_comment_basic_keeps_the_line_number() {
        let mut app = App::new(&[], false);
        app.buffers[0] = Buffer::from_str("10 PRINT \"HI\"\n", Some(PathBuf::from("main.bas")));
        app.toggle_line_comment();
        assert_eq!(app.active_buffer().text(), "10 REM PRINT \"HI\"\n");
        assert!(app.format_status.is_none());
        app.toggle_line_comment();
        assert_eq!(app.active_buffer().text(), "10 PRINT \"HI\"\n");

        let mut kick = App::new(&[], false);
        kick.buffers[0] = Buffer::from_str("    lda #$02\n", Some(PathBuf::from("basic-ide.asm")));
        kick.toggle_line_comment();
        assert_eq!(kick.active_buffer().text(), "    // lda #$02\n");
    }

    #[test]
    fn format_plain_buffer_applies_builtin_and_is_undoable() {
        let mut app = App::new(&[], false);
        app.config.tab_size = 4;
        {
            let buf = app.active_buffer_mut();
            buf.insert("hello  \n\tworld");
        }
        let id = app.active_buffer().id;
        app.format_current_document();
        let buf = app.active_buffer();
        assert_eq!(buf.text(), "hello\n    world\n");
        assert_eq!(buf.id, id);
        assert!(buf.is_modified);
        assert_eq!(
            app.format_status.as_deref(),
            Some("Formatted with editor preferences")
        );
        app.undo();
        assert_eq!(app.active_buffer().text(), "hello  \n\tworld");
    }

    #[test]
    fn format_already_clean_plain_sets_unchanged_status() {
        let mut app = App::new(&[], false);
        app.buffers[0] = Buffer::from_str("hello\n", None);
        app.format_current_document();
        assert_eq!(app.active_buffer().text(), "hello\n");
        assert!(!app.active_buffer().is_modified);
        assert_eq!(
            app.format_status.as_deref(),
            Some("Already formatted (editor preferences)")
        );
        assert!(
            !app.show_word_count,
            "success must not open the error popup"
        );
    }

    #[test]
    fn format_rust_uses_rustfmt_when_present() {
        if crate::format::SystemRunner
            .run(
                &crate::format::CommandSpec {
                    program: "rustfmt",
                    args: vec!["--version".into()],
                    cwd: None,
                },
                "",
            )
            .is_err()
        {
            return;
        }
        let mut app = App::new(&[], false);
        app.buffers[0] = Buffer::from_str("fn main(){println!(\"x\");}\n", None);
        app.buffers[0].language = crate::buffer::Language::Rust;
        app.format_current_document();
        let text = app.active_buffer().text();
        assert!(text.contains("fn main() {\n"), "{text}");
        assert!(
            app.format_status
                .as_deref()
                .is_some_and(|s| s.contains("rustfmt")),
            "{:?}",
            app.format_status
        );
        assert!(!app.show_word_count);
    }

    #[test]
    fn format_rust_syntax_error_opens_info_popup_and_keeps_text() {
        if crate::format::SystemRunner
            .run(
                &crate::format::CommandSpec {
                    program: "rustfmt",
                    args: vec!["--version".into()],
                    cwd: None,
                },
                "",
            )
            .is_err()
        {
            return;
        }
        let mut app = App::new(&[], false);
        let src = "fn main() {\n";
        app.buffers[0] = Buffer::from_str(src, None);
        app.buffers[0].language = crate::buffer::Language::Rust;
        app.format_current_document();
        assert_eq!(app.active_buffer().text(), src);
        assert!(app.show_word_count);
        assert_eq!(app.info_popup_title, "Format Document");
        assert!(
            app.word_count_text.to_lowercase().contains("rustfmt")
                || app.word_count_text.contains("error")
                || !app.word_count_text.is_empty()
        );
        assert!(app.format_status.is_none());
    }

    fn watch_tmp(name: &str, contents: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "rust-edit-watch-{}-{}-{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(&p, contents).unwrap();
        p
    }

    fn watch_app() -> App {
        let mut app = App::new(&[], false);
        app.config.auto_reload_all = false;
        app
    }

    #[test]
    fn external_edit_of_clean_buffer_opens_reload_prompt() {
        let path = watch_tmp("clean", "one\n");
        let mut app = watch_app();
        app.open_file_in_tab(&path).unwrap();
        fs::write(&path, "two\n").unwrap();
        app.check_external_changes();
        assert!(app.show_reload);
        assert_eq!(app.reload_index, Some(0));
        assert!(app.reload_message.to_lowercase().contains("changed"));
        assert_eq!(app.active_buffer().text(), "one\n");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn reload_confirm_replaces_text_and_clears_prompt() {
        let path = watch_tmp("confirm", "one\n");
        let mut app = watch_app();
        app.open_file_in_tab(&path).unwrap();
        fs::write(&path, "two\n").unwrap();
        app.check_external_changes();
        app.close_reload(ReloadChoice::Reload);
        assert!(!app.show_reload);
        assert_eq!(app.active_buffer().text(), "two\n");
        assert!(!app.active_buffer().is_modified);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn keep_adopts_stamp_so_same_bytes_do_not_reprompt() {
        let path = watch_tmp("keep", "one\n");
        let mut app = watch_app();
        app.open_file_in_tab(&path).unwrap();
        fs::write(&path, "two\n").unwrap();
        app.check_external_changes();
        app.close_reload(ReloadChoice::Keep);
        assert!(!app.show_reload);
        assert_eq!(app.active_buffer().text(), "one\n");
        app.check_external_changes();
        assert!(!app.show_reload, "same disk identity must not prompt again");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn always_sets_buffer_flag_and_future_clean_edits_auto_reload() {
        let path = watch_tmp("always", "one\n");
        let mut app = watch_app();
        app.open_file_in_tab(&path).unwrap();
        fs::write(&path, "two\n").unwrap();
        app.check_external_changes();
        app.close_reload(ReloadChoice::Always);
        assert!(app.active_buffer().auto_reload);
        assert_eq!(app.active_buffer().text(), "two\n");
        fs::write(&path, "three\n").unwrap();
        app.check_external_changes();
        assert!(!app.show_reload);
        assert_eq!(app.active_buffer().text(), "three\n");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn auto_reload_all_skips_prompt_for_clean_buffer() {
        let path = watch_tmp("all", "one\n");
        let mut app = watch_app();
        app.config.set_auto_reload_all(true);
        app.open_file_in_tab(&path).unwrap();
        fs::write(&path, "two\n").unwrap();
        app.check_external_changes();
        assert!(!app.show_reload);
        assert_eq!(app.active_buffer().text(), "two\n");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn dirty_buffer_never_auto_reloads() {
        let path = watch_tmp("dirty", "one\n");
        let mut app = watch_app();
        app.config.set_auto_reload_all(true);
        app.open_file_in_tab(&path).unwrap();
        app.active_buffer_mut().insert("x");
        fs::write(&path, "two\n").unwrap();
        app.check_external_changes();
        assert!(app.show_reload);
        assert!(app.reload_message.to_lowercase().contains("unsaved"));
        assert!(app.active_buffer().text().contains('x'));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn own_save_does_not_prompt() {
        let path = watch_tmp("save", "one\n");
        let mut app = watch_app();
        app.open_file_in_tab(&path).unwrap();
        app.active_buffer_mut().insert("x");
        assert!(app.save_current().is_ok());
        app.check_external_changes();
        assert!(!app.show_reload);
        let _ = fs::remove_file(&path);
    }

    fn set_mode(path: &std::path::Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(path).unwrap().permissions();
        perms.set_mode(mode);
        fs::set_permissions(path, perms).unwrap();
    }

    fn euid_is_root() -> bool {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|text| {
                text.lines()
                    .find(|line| line.starts_with("Uid:"))
                    .and_then(|line| line.split_whitespace().nth(1))
                    .and_then(|n| n.parse::<u32>().ok())
            })
            == Some(0)
    }

    #[test]
    fn save_current_permission_denied_keeps_edits_and_opens_notice() {
        if euid_is_root() {
            return;
        }
        let path = watch_tmp("locked-save", "secret\n");
        set_mode(&path, 0o444);
        let mut app = watch_app();
        let opened = app.open_file_in_tab(&path).unwrap();
        assert!(opened.read_only);
        assert!(opened.loaded);
        assert!(app.active_buffer().read_only);
        app.active_buffer_mut().insert("x");
        assert!(app.active_buffer().is_modified);
        let err = app.save_current().unwrap_err();
        assert!(err.to_lowercase().contains("permission") || err.contains("Permission denied"));
        assert!(app.show_word_count);
        assert_eq!(app.info_popup_title, "Cannot Save");
        assert!(app.word_count_text.contains("sudo "));
        assert!(app.active_buffer().is_modified);
        assert_eq!(fs::read_to_string(&path).unwrap(), "secret\n");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn save_without_a_path_opens_save_as() {
        let mut app = watch_app();
        assert!(app.save_current().is_ok());
        assert!(app.show_file_dialog);
        assert!(app.file_dialog_is_save);
        assert!(!app.show_word_count);
    }

    #[test]
    fn open_unreadable_file_does_not_create_an_empty_tab() {
        if euid_is_root() {
            return;
        }
        let path = watch_tmp("locked-read", "secret\n");
        set_mode(&path, 0o000);
        let mut app = watch_app();
        let before = app.buffers.len();
        let err = app.open_file_in_tab(&path).unwrap_err();
        assert!(err.contains("Permission denied") || err.to_lowercase().contains("permission"));
        assert_eq!(app.buffers.len(), before);
        assert!(app.buffers[0].is_initial);
        set_mode(&path, 0o644);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn startup_permission_denied_shows_notice_without_empty_tab() {
        if euid_is_root() {
            return;
        }
        let path = watch_tmp("locked-cli", "secret\n");
        set_mode(&path, 0o000);
        let app = App::new(&[path.to_string_lossy().to_string()], false);
        assert_eq!(app.buffers.len(), 1);
        assert!(app.buffers[0].is_initial);
        assert!(app.buffers[0].path.is_none());
        assert!(app.show_word_count);
        assert_eq!(app.info_popup_title, "Cannot Open");
        assert!(app.word_count_text.contains("sudo "));
        set_mode(&path, 0o644);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn startup_missing_file_opens_an_empty_tab_for_that_path() {
        let path = std::env::temp_dir().join(format!(
            "rust-edit-missing-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_file(&path);
        let app = App::new(&[path.to_string_lossy().to_string()], false);
        assert_eq!(app.buffers.len(), 1);
        assert_eq!(app.buffers[0].path.as_deref(), Some(path.as_path()));
        assert_eq!(app.buffers[0].text(), "");
        assert!(!app.show_word_count);
    }

    #[test]
    fn startup_existing_non_utf8_does_not_open_an_empty_overwrite_tab() {
        let path = watch_tmp("binary", "");
        fs::write(&path, [0xff, 0xfe, 0xfd]).unwrap();
        let app = App::new(&[path.to_string_lossy().to_string()], false);
        assert_eq!(app.buffers.len(), 1);
        assert!(app.buffers[0].is_initial);
        assert!(app.buffers[0].path.is_none());
        assert!(app.show_word_count);
        assert_eq!(app.info_popup_title, "Cannot Open");
        assert_eq!(fs::read(&path).unwrap(), vec![0xff, 0xfe, 0xfd]);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn startup_read_only_file_loads_text_and_warns() {
        if euid_is_root() {
            return;
        }
        let path = watch_tmp("ro-cli", "hello\n");
        set_mode(&path, 0o444);
        let app = App::new(&[path.to_string_lossy().to_string()], false);
        assert_eq!(app.buffers.len(), 1);
        assert_eq!(app.active_buffer().text(), "hello\n");
        assert!(app.active_buffer().read_only);
        assert!(app.show_word_count);
        assert_eq!(app.info_popup_title, "Read-only");
        assert!(app.word_count_text.contains(path.to_str().unwrap()));
        set_mode(&path, 0o644);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn save_as_permission_denied_stays_in_the_dialog() {
        if euid_is_root() {
            return;
        }
        let path = watch_tmp("save-as-locked", "secret\n");
        set_mode(&path, 0o444);
        let mut app = watch_app();
        app.active_buffer_mut().insert("x");
        app.show_file_dialog(true);
        app.file_path_input = path.to_string_lossy().to_string();
        app.close_file_dialog(0);
        assert!(app.show_confirm, "Save As asks before replacing the file");
        app.close_confirm(true);
        assert!(app.show_file_dialog, "dialog stays open on save failure");
        assert!(
            app.file_dialog_message.contains("Permission denied")
                || app
                    .file_dialog_message
                    .to_lowercase()
                    .contains("permission"),
            "{:?}",
            app.file_dialog_message
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "secret\n");
        set_mode(&path, 0o644);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn untitled_buffer_is_ignored() {
        let mut app = watch_app();
        app.check_external_changes();
        assert!(!app.show_reload);
    }

    #[test]
    fn deleted_file_notifies_once_and_keeps_buffer() {
        let path = watch_tmp("gone", "one\n");
        let mut app = watch_app();
        app.open_file_in_tab(&path).unwrap();
        fs::remove_file(&path).unwrap();
        app.check_external_changes();
        assert!(!app.show_reload);
        assert_eq!(app.active_buffer().text(), "one\n");
        assert!(app
            .format_status
            .as_deref()
            .unwrap()
            .to_lowercase()
            .contains("deleted"));
        app.format_status = None;
        app.check_external_changes();
        assert!(app.format_status.is_none(), "must not spam");
    }

    #[test]
    fn reload_prompt_does_not_open_over_unsaved_confirm() {
        let path = watch_tmp("over", "one\n");
        let mut app = watch_app();
        app.open_file_in_tab(&path).unwrap();
        app.show_confirm_dialog("Quit with unsaved changes?", "quit");
        fs::write(&path, "two\n").unwrap();
        app.check_external_changes();
        assert!(app.show_confirm);
        assert!(!app.show_reload);
        app.close_confirm(false);
        assert!(app.show_reload);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn second_file_queues_until_first_prompt_closes() {
        let a = watch_tmp("qa", "a\n");
        let b = watch_tmp("qb", "b\n");
        let mut app = watch_app();
        app.open_file_in_tab(&a).unwrap();
        app.open_file_in_tab(&b).unwrap();
        fs::write(&a, "A\n").unwrap();
        fs::write(&b, "B\n").unwrap();
        app.check_external_changes();
        assert!(app.show_reload);
        let first = app.reload_index;
        app.close_reload(ReloadChoice::Keep);
        assert!(app.show_reload);
        assert_ne!(app.reload_index, first);
        let _ = fs::remove_file(&a);
        let _ = fs::remove_file(&b);
    }

    #[test]
    fn configure_toggle_auto_reload_all_flushes_clean_files() {
        let path = watch_tmp("cfg", "one\n");
        let mut app = watch_app();
        app.open_file_in_tab(&path).unwrap();
        fs::write(&path, "two!\n").unwrap();
        app.check_external_changes();
        assert!(app.show_reload);
        app.close_reload(ReloadChoice::Keep);
        app.configure_adjust(crate::ui::popups::configure::ROW_AUTO_RELOAD, 0);
        assert!(app.config.auto_reload_all);
        fs::write(&path, "three\n").unwrap();
        app.check_external_changes();
        assert!(!app.show_reload);
        assert_eq!(app.active_buffer().text(), "three\n");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn reload_refreshes_find_matches_for_active_buffer() {
        let path = watch_tmp("find", "foo bar foo\n");
        let mut app = watch_app();
        app.open_file_in_tab(&path).unwrap();
        app.toggle_find();
        if let Some(fs) = &mut app.find_state {
            fs.query = "foo".into();
        }
        app.update_find_matches();
        let before = app.find_state.as_ref().unwrap().matches.clone();
        assert_eq!(before.len(), 2);
        fs::write(&path, "foo foo foo\n").unwrap();
        app.check_external_changes();
        app.close_reload(ReloadChoice::Reload);
        let after = app.find_state.as_ref().unwrap().matches.clone();
        assert_eq!(
            after.len(),
            3,
            "find ranges must be recomputed after reload"
        );
        assert_ne!(after, before);
        let _ = fs::remove_file(&path);
    }

    fn plain_spell_app(text: &str) -> App {
        let mut app = App::new(&[], false);
        app.active_buffer_mut().rope = ropey::Rope::from(text);
        app.active_buffer_mut().language = crate::buffer::Language::Plain;
        app.active_buffer_mut().bump_generation();
        app.config.set_spellcheck(true);
        app.apply_editor_viewport(24, 80);
        app
    }

    #[test]
    fn spelling_popup_replaces_adds_ignores_and_respects_read_only() {
        let mut app = plain_spell_app("teh\n");
        app.open_spelling();
        let index = app
            .spelling
            .as_ref()
            .expect("popup")
            .suggestions
            .iter()
            .position(|word| word == "the")
            .expect("suggestion the");
        app.accept_spelling(index);
        assert!(app.spelling.is_none());
        assert_eq!(app.active_buffer().text(), "the\n");
        app.undo();
        assert_eq!(app.active_buffer().text(), "teh\n");

        app.open_spelling();
        app.close_spelling();
        assert!(app.spelling.is_none());

        let mut app = plain_spell_app("teh\n");
        app.open_spelling();
        let index = app
            .spelling
            .as_ref()
            .unwrap()
            .suggestions
            .iter()
            .position(|word| word == "the")
            .unwrap();
        app.active_buffer_mut().rope = ropey::Rope::from("hello\n");
        app.accept_spelling(index);
        assert!(app.spelling.is_none());
        assert_eq!(app.active_buffer().text(), "hello\n");
        assert_eq!(app.format_status.as_deref(), Some("The word changed"));

        let mut app = plain_spell_app("zzzxnotaword\n");
        app.open_spelling();
        assert!(app.spelling.is_some(), "unknown word opens the popup");
        app.spelling_add_word();
        assert!(app.spelling.is_none());
        app.apply_editor_viewport(24, 80);
        assert!(
            app.spell_cache.line_ranges(0).is_empty(),
            "added word is no longer marked"
        );

        let mut app = plain_spell_app("qqqnotaword\n");
        app.open_spelling();
        app.spelling_ignore();
        app.apply_editor_viewport(24, 80);
        assert!(app.spell_cache.line_ranges(0).is_empty());

        let mut app = plain_spell_app("teh\n");
        app.active_buffer_mut().read_only = true;
        app.open_spelling();
        let index = app
            .spelling
            .as_ref()
            .unwrap()
            .suggestions
            .iter()
            .position(|word| word == "the")
            .unwrap();
        app.accept_spelling(index);
        assert!(app.spelling.is_some());
        assert_eq!(app.active_buffer().text(), "teh\n");
        assert_eq!(app.format_status.as_deref(), Some("Read-only"));

        app.close_spelling();
        app.config.set_spellcheck(false);
        app.open_spelling();
        assert!(app.spelling.is_none());
        assert_eq!(app.format_status.as_deref(), Some("Spellcheck is off"));
    }

    #[test]
    fn opened_file_shows_a_misspelling_without_holding_it() {
        let app = plain_spell_app("zzzxnotaword\n");
        assert!(app.spell_hold.is_none(), "first viewport must not arm");
        assert!(app.spell_seen.is_some());
        let painted = app.spell_ranges_for_line(0);
        assert!(!painted.is_empty());
        assert_eq!(painted.as_ref(), app.spell_cache.line_ranges(0));
    }

    #[test]
    fn typed_word_stays_hidden_until_pause_or_space_and_f7_still_sees_it() {
        let mut app = plain_spell_app("zzzxnotaword\n");
        app.active_buffer_mut().cursor = "zzzxnotaword".len();
        app.active_buffer_mut().insert("x");
        app.apply_editor_viewport(24, 80);

        let cached = app.spell_cache.line_ranges(0).to_vec();
        assert_eq!(cached.len(), 1, "cache keeps the composing misspelling");
        assert_eq!(
            app.spell_hold.as_ref().map(|hold| hold.range.clone()),
            Some(cached[0].clone())
        );
        assert!(
            app.spell_ranges_for_line(0).is_empty(),
            "paint omits the word being typed"
        );
        assert_eq!(app.misspelling_ranges_on_line(0), cached);
        app.spell_hold.as_mut().unwrap().since = Instant::now();
        assert!(app.spell_settle_timeout(Instant::now()).is_some());
        app.open_spelling();
        assert!(
            app.spelling.is_some(),
            "F7 reads the unfiltered cache during the hold"
        );
        app.close_spelling();

        app.spell_hold.as_mut().unwrap().since = Instant::now() - crate::spellcheck::SPELL_SETTLE;
        assert!(
            !app.spell_ranges_for_line(0).is_empty(),
            "the pause reveals the held word without another edit"
        );
        assert!(app.spell_settle_timeout(Instant::now()).is_none());
        assert!(app.spell_hold.is_some());

        app.active_buffer_mut().insert("y");
        app.apply_editor_viewport(24, 80);
        assert!(app.spell_ranges_for_line(0).is_empty());
        app.active_buffer_mut().insert(" ");
        app.apply_editor_viewport(24, 80);
        assert!(app.spell_hold.is_none(), "a space leaves the word");
        assert_eq!(app.spell_ranges_for_line(0).len(), 1);
    }

    #[test]
    fn finished_typo_stays_marked_while_the_caret_composes_another() {
        let mut app = plain_spell_app("zzzxnotaword qqqnotaword\n");
        assert!(app.spell_hold.is_none());
        assert_eq!(app.spell_cache.line_ranges(0).len(), 2);
        let finished = app.spell_cache.line_ranges(0)[0].clone();
        app.active_buffer_mut().cursor = "zzzxnotaword qqqnotaword".len();
        app.active_buffer_mut().insert("z");
        app.apply_editor_viewport(24, 80);
        assert!(app.spell_hold.is_some());
        assert_eq!(app.spell_cache.line_ranges(0).len(), 2);
        assert_eq!(app.spell_ranges_for_line(0).as_ref(), &[finished]);
    }

    #[test]
    fn moving_the_caret_off_the_word_clears_the_hold() {
        let mut app = plain_spell_app("zzzxnotaword qqqnotaword\n");
        app.active_buffer_mut().cursor = "zzzxnotaword qqqnotaword".len();
        app.active_buffer_mut().insert("z");
        app.apply_editor_viewport(24, 80);
        assert!(app.spell_hold.is_some());
        app.active_buffer_mut().cursor = 0;
        app.apply_editor_viewport(24, 80);
        assert!(app.spell_hold.is_none());
        assert_eq!(app.spell_ranges_for_line(0).len(), 2);
        app.apply_editor_viewport(24, 80);
        assert!(
            app.spell_hold.is_none(),
            "landing on a word without an edit does not arm"
        );
    }

    #[test]
    fn a_different_buffer_clears_the_previous_hold() {
        let mut app = plain_spell_app("zzzxnotaword\n");
        app.active_buffer_mut().cursor = "zzzxnotaword".len();
        app.active_buffer_mut().insert("x");
        app.apply_editor_viewport(24, 80);
        assert!(app.spell_hold.is_some());
        let generation = app.active_buffer().generation;
        app.spell_seen = Some((app.active_buffer().id.wrapping_add(1), generation));
        app.apply_editor_viewport(24, 80);
        assert!(app.spell_hold.is_none());
        assert!(!app.spell_ranges_for_line(0).is_empty());
        app.apply_editor_viewport(24, 80);
        assert!(app.spell_hold.is_none());
    }

    fn dictionary_fixture(text: &str) -> (App, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "rust-edit-dict-app-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("dictionary.txt");
        fs::write(&path, text).unwrap();
        let mut app = App::new(&[], false);
        app.dictionary_path_override = Some(path);
        app.spell_engine = Some(crate::spellcheck::SpellEngine::load().expect("dict"));
        (app, dir)
    }

    #[test]
    fn dictionary_lists_adds_edits_removes_and_rejects() {
        let (mut app, dir) = dictionary_fixture("# note\n\nZzzxnotaword\n");
        app.open_help();
        app.open_dictionary();
        assert!(app.dictionary.is_none(), "another popup owns input");
        app.close_help();
        // App::new reads the real config, which may already have spellcheck on.
        app.config.set_spellcheck(false);
        assert!(!app.config.spellcheck);
        app.open_dictionary();
        let words = app.dictionary.as_ref().unwrap().words.clone();
        assert_eq!(words, vec!["Zzzxnotaword".to_string()]);

        app.dictionary_begin_add();
        {
            let editor = app.dictionary.as_mut().unwrap().editor.as_mut().unwrap();
            editor.draft = "a".into();
        }
        app.dictionary_commit_editor(12);
        assert!(app.dictionary.as_ref().unwrap().editor.is_some());
        assert_eq!(
            app.format_status.as_deref(),
            Some("That word is not checked")
        );
        assert_eq!(app.dictionary.as_ref().unwrap().words.len(), 1);

        {
            let editor = app.dictionary.as_mut().unwrap().editor.as_mut().unwrap();
            editor.draft = "Qqqnotaword".into();
        }
        app.dictionary_commit_editor(12);
        assert!(app.dictionary.as_ref().unwrap().editor.is_none());
        assert_eq!(
            app.dictionary.as_ref().unwrap().words,
            vec!["Qqqnotaword".to_string(), "Zzzxnotaword".to_string()]
        );
        assert!(!app
            .spell_engine
            .as_ref()
            .unwrap()
            .is_misspelled("qqqnotaword"));

        app.dictionary_begin_add();
        {
            let editor = app.dictionary.as_mut().unwrap().editor.as_mut().unwrap();
            editor.draft = "qqqnotaword".into();
        }
        app.dictionary_commit_editor(12);
        assert_eq!(
            app.format_status.as_deref(),
            Some("Already in your dictionary")
        );
        assert_eq!(app.dictionary.as_ref().unwrap().words.len(), 2);
        let saved = fs::read_to_string(dir.join("dictionary.txt")).unwrap();
        assert_eq!(saved.matches("Qqqnotaword").count(), 1);

        app.dictionary.as_mut().unwrap().selected = 0;
        app.dictionary_begin_edit();
        {
            let editor = app.dictionary.as_mut().unwrap().editor.as_mut().unwrap();
            assert_eq!(editor.draft, "Qqqnotaword");
            editor.draft = "Rrrnotaword".into();
        }
        app.dictionary_commit_editor(12);
        assert_eq!(
            app.format_status.as_deref(),
            Some("Updated \"Qqqnotaword\" to \"Rrrnotaword\"")
        );
        assert!(app
            .spell_engine
            .as_ref()
            .unwrap()
            .is_misspelled("Qqqnotaword"));
        assert!(!app
            .spell_engine
            .as_ref()
            .unwrap()
            .is_misspelled("Rrrnotaword"));

        let index = app
            .dictionary
            .as_ref()
            .unwrap()
            .words
            .iter()
            .position(|word| word == "Rrrnotaword")
            .unwrap();
        app.dictionary_remove_at(index, 12);
        assert!(app
            .spell_engine
            .as_ref()
            .unwrap()
            .is_misspelled("Rrrnotaword"));
        assert!(!app
            .dictionary
            .as_ref()
            .unwrap()
            .words
            .iter()
            .any(|word| word == "Rrrnotaword"));
        let saved = fs::read_to_string(dir.join("dictionary.txt")).unwrap();
        assert!(saved.contains("# note"));
        assert!(!saved.contains("Rrrnotaword"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dictionary_write_failure_keeps_the_word() {
        let (mut app, dir) = dictionary_fixture("Zzzxnotaword\n");
        app.spell_engine
            .as_mut()
            .unwrap()
            .remember_personal("Zzzxnotaword");
        app.open_dictionary();
        let blocker = dir.join("not-a-directory");
        fs::write(&blocker, "x").unwrap();
        app.dictionary_path_override = Some(blocker.join("dictionary.txt"));
        app.dictionary_remove_at(0, 12);
        assert_eq!(
            app.format_status.as_deref(),
            Some("Could not read dictionary.txt")
        );
        assert_eq!(
            app.dictionary.as_ref().unwrap().words,
            vec!["Zzzxnotaword".to_string()]
        );
        assert!(!app
            .spell_engine
            .as_ref()
            .unwrap()
            .is_misspelled("Zzzxnotaword"));
        let saved = fs::read_to_string(dir.join("dictionary.txt")).unwrap();
        assert_eq!(saved, "Zzzxnotaword\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dictionary_edit_keeps_case_only_and_rejects_a_clash() {
        let (mut app, dir) = dictionary_fixture("Foo\nBar\n");
        app.spell_engine.as_mut().unwrap().remember_personal("Foo");
        app.spell_engine.as_mut().unwrap().remember_personal("Bar");
        app.open_dictionary();
        app.dictionary.as_mut().unwrap().selected = 1;
        app.dictionary_begin_edit();
        {
            let editor = app.dictionary.as_mut().unwrap().editor.as_mut().unwrap();
            editor.draft = "foo".into();
        }
        app.dictionary_commit_editor(2);
        assert!(app.dictionary.as_ref().unwrap().editor.is_none());
        assert_eq!(
            fs::read_to_string(dir.join("dictionary.txt")).unwrap(),
            "foo\nBar\n"
        );
        assert!(!app.spell_engine.as_ref().unwrap().is_misspelled("FOO"));
        assert_eq!(app.dictionary.as_ref().unwrap().scroll, 0);

        app.dictionary.as_mut().unwrap().selected = app
            .dictionary
            .as_ref()
            .unwrap()
            .words
            .iter()
            .position(|word| word == "foo")
            .unwrap();
        app.dictionary_begin_edit();
        {
            let editor = app.dictionary.as_mut().unwrap().editor.as_mut().unwrap();
            editor.draft = "Bar".into();
        }
        app.dictionary_commit_editor(2);
        assert!(app.dictionary.as_ref().unwrap().editor.is_some());
        assert_eq!(
            app.format_status.as_deref(),
            Some("Already in your dictionary")
        );
        assert_eq!(
            fs::read_to_string(dir.join("dictionary.txt")).unwrap(),
            "foo\nBar\n"
        );

        use std::os::unix::fs::PermissionsExt;
        let mut locked = fs::metadata(&dir).unwrap().permissions();
        locked.set_mode(0o555);
        fs::set_permissions(&dir, locked).unwrap();
        {
            let editor = app.dictionary.as_mut().unwrap().editor.as_mut().unwrap();
            editor.draft = "Qqqnotaword".into();
        }
        app.dictionary_commit_editor(2);
        let mut unlocked = fs::metadata(&dir).unwrap().permissions();
        unlocked.set_mode(0o755);
        fs::set_permissions(&dir, unlocked).unwrap();
        assert!(app.dictionary.as_ref().unwrap().editor.is_some());
        assert_eq!(
            app.format_status.as_deref(),
            Some("Could not write dictionary.txt")
        );
        assert!(app
            .spell_engine
            .as_ref()
            .unwrap()
            .is_misspelled("Qqqnotaword"));
        assert_eq!(
            fs::read_to_string(dir.join("dictionary.txt")).unwrap(),
            "foo\nBar\n"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn idun_colors_left_changes_one_row_and_wraps() {
        use crate::idun::{parse_idun_color, IdunRole};
        use crossterm::event::KeyCode;

        let mut app = idun_app_with_builtin_palette();
        app.open_idun_colors();
        assert!(app.show_idun_colors);
        app.idun_color_row = IdunRole::Comment as usize;
        app.idun_colors_key(KeyCode::Left);
        assert_eq!(app.idun_palette.get(IdunRole::Comment).label, "light blue");
        assert_eq!(app.idun_palette.get(IdunRole::Text).label, "green");
        app.idun_colors_key(KeyCode::Right);
        assert_eq!(app.idun_palette.get(IdunRole::Comment).label, "blue");
        app.idun_palette
            .set(IdunRole::Text, parse_idun_color("white").unwrap());
        app.idun_color_row = IdunRole::Text as usize;
        app.idun_colors_key(KeyCode::Left);
        assert_eq!(app.idun_palette.get(IdunRole::Text).label, "purple");
    }

    #[test]
    fn idun_colors_reset_does_not_write_and_esc_restores_the_open_palette() {
        use crate::config::IdunColors;
        use crate::idun::{parse_idun_color, IdunRole};
        use crossterm::event::KeyCode;

        let mut app = idun_app_with_builtin_palette();
        app.idun_palette
            .set(IdunRole::Text, parse_idun_color("yellow").unwrap());
        app.config.idun_colors = IdunColors::from_palette(app.idun_palette);
        app.open_idun_colors();
        app.idun_colors_key(KeyCode::Right);
        assert_ne!(app.idun_palette.get(IdunRole::Text).label, "yellow");
        app.idun_color_footer = Some(1);
        app.idun_colors_key(KeyCode::Enter);
        assert_eq!(app.idun_palette.get(IdunRole::Text).label, "green");
        assert!(app.show_idun_colors);
        assert_eq!(app.config.idun_colors.text, "yellow");
        app.idun_colors_key(KeyCode::Esc);
        assert!(!app.show_idun_colors);
        assert_eq!(app.idun_palette.get(IdunRole::Text).label, "yellow");
    }

    #[test]
    fn idun_colors_save_sets_the_in_memory_table_and_leaves_the_theme_key() {
        use crossterm::event::KeyCode;

        let mut app = idun_app_with_builtin_palette();
        let theme = app.config.theme.clone();
        app.open_idun_colors();
        app.idun_colors_key(KeyCode::Right);
        app.idun_color_footer = Some(0);
        app.idun_colors_key(KeyCode::Enter);
        assert!(!app.show_idun_colors);
        assert_eq!(app.config.idun_colors.text, "light blue");
        assert_eq!(app.config.theme, theme);
        let raw = toml::to_string(&app.config.idun_colors).unwrap();
        assert!(raw.contains("text = \"light blue\""));
    }

    #[test]
    fn quitting_does_not_write_idun_colors() {
        use crossterm::event::KeyCode;

        let mut app = idun_app_with_builtin_palette();
        app.open_idun_colors();
        app.idun_colors_key(KeyCode::Right);
        app.request_quit();
        assert_eq!(app.config.idun_colors.text, "green");
        assert!(app.show_idun_colors);
    }

    #[test]
    fn idun_colors_enter_on_a_row_does_not_close() {
        use crossterm::event::KeyCode;

        let mut app = idun_app_with_builtin_palette();
        app.open_idun_colors();
        app.idun_colors_key(KeyCode::Enter);
        assert!(app.show_idun_colors);
    }

    #[test]
    fn save_idun_colors_does_not_persist_forced_word_wrap() {
        let mut app = idun_app_with_builtin_palette();
        app.idun_disk_word_wrap = false;
        assert!(app.config.word_wrap);
        app.save_idun_colors();
        assert!(app.config.word_wrap);
        let mut on_disk = app.config.clone();
        on_disk.word_wrap = app.idun_disk_word_wrap;
        let raw = toml::to_string(&on_disk).unwrap();
        assert!(raw.contains("word_wrap = false"));
    }

    #[test]
    fn normal_terminal_does_not_open_idun_colors() {
        let mut app = App::new(&[], false);
        app.open_idun_colors();
        assert!(!app.show_idun_colors);
    }

    #[test]
    fn goto_jumps_to_the_start_of_the_line_and_rejects_a_missing_one() {
        use crate::ui::side_panel::{PanelKind, Side};
        let mut app = App::new(&[], false);
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str("a\nb\nc\nd\ne", None);
        app.active_buffer_mut().selection = Some(0..1);
        let generation = app.active_buffer().generation;
        assert!(!app.active_buffer().can_undo());

        app.goto_state = Some(crate::ui::goto::GotoState {
            input: "5".into(),
            rejected: false,
        });
        app.goto_submit();
        let (cursor, last, generation_after, can_undo, selected) = {
            let buf = app.active_buffer();
            (
                buf.cursor,
                buf.rope.line_to_byte(4),
                buf.generation,
                buf.can_undo(),
                buf.selection.clone(),
            )
        };
        assert_eq!(cursor, last);
        assert!(selected.is_none());
        assert_eq!(generation_after, generation);
        assert!(!can_undo);
        assert!(app.goto_state.is_none());

        app.open_goto();
        app.goto_submit();
        assert!(app.goto_state.as_ref().unwrap().rejected);
        let still = {
            let buf = app.active_buffer();
            buf.rope.line_to_byte(4)
        };
        assert_eq!(app.active_buffer().cursor, still);

        app.goto_state.as_mut().unwrap().input = "0".into();
        app.goto_state.as_mut().unwrap().rejected = false;
        app.goto_submit();
        assert!(app.goto_state.as_ref().unwrap().rejected);

        app.goto_insert_digit('4');
        assert_eq!(app.goto_state.as_ref().unwrap().input, "04");
        assert!(!app.goto_state.as_ref().unwrap().rejected);

        app.goto_state.as_mut().unwrap().input = "4".into();
        app.goto_state.as_mut().unwrap().rejected = true;
        app.goto_backspace();
        assert!(app.goto_state.as_ref().unwrap().input.is_empty());
        assert!(!app.goto_state.as_ref().unwrap().rejected);
        app.goto_state.as_mut().unwrap().rejected = true;
        app.goto_backspace();
        assert!(app.goto_state.as_ref().unwrap().rejected);

        app.goto_paste_digits("a1b2");
        assert_eq!(app.goto_state.as_ref().unwrap().input, "12");
        app.goto_state.as_mut().unwrap().rejected = true;
        app.goto_paste_digits("abc");
        assert_eq!(app.goto_state.as_ref().unwrap().input, "12");
        assert!(app.goto_state.as_ref().unwrap().rejected);

        app.find_state = Some(crate::ui::find::FindState::new());
        app.open_goto();
        assert!(app.find_state.is_none());
        assert_eq!(app.goto_state.as_ref().unwrap().input, "12");
        assert!(!app.goto_state.as_ref().unwrap().rejected);

        app.toggle_find();
        assert!(app.find_state.is_some());
        assert!(app.goto_state.is_none());

        app.symbol_override = Some(vec![crate::symbols::Symbol {
            name: "main".into(),
            kind: crate::symbols::SymbolKind::Function,
            line: 0,
            byte: 0,
        }]);
        app.toggle_symbol_list(PanelKind::Functions);
        app.panel_focus = Some(Side::Left);
        app.open_goto();
        assert_eq!(app.left_panel, Some(PanelKind::Functions));
        assert!(app.panel_focus.is_none());

        let mut idun = App::new(&[], true);
        idun.symbol_override = Some(vec![crate::symbols::Symbol {
            name: "main".into(),
            kind: crate::symbols::SymbolKind::Function,
            line: 0,
            byte: 0,
        }]);
        idun.toggle_symbol_list(PanelKind::Functions);
        assert!(idun.left_panel.is_some());
        idun.open_goto();
        assert!(idun.left_panel.is_none());
        assert!(idun.right_panel.is_none());
        assert!(idun.goto_state.is_some());
    }

    #[test]
    fn goto_submit_resets_hscroll_when_jumping_to_line_one() {
        let mut app = App::new(&[], false);
        app.config.word_wrap = false;
        let long = "x".repeat(120);
        *app.active_buffer_mut() =
            crate::buffer::Buffer::from_str(&format!("{long}\nsecond"), None);
        {
            let buf = app.active_buffer_mut();
            buf.visible_width = 40;
            buf.visible_lines = 10;
            buf.scroll_offset.1 = 50;
            buf.cursor = buf.rope.line_to_byte(0) + 60;
        }
        app.goto_state = Some(crate::ui::goto::GotoState {
            input: "1".into(),
            rejected: false,
        });
        app.goto_submit();
        let buf = app.active_buffer();
        assert_eq!(buf.cursor, 0);
        assert_eq!(buf.scroll_offset.1, 0);
    }

    #[test]
    fn goto_stays_across_tabs_and_wrap_scrolls_to_the_line() {
        let mut app = App::new(&[], false);
        app.open_goto();
        app.goto_insert_digit('1');
        app.new_tab();
        assert_eq!(app.active, 1);
        assert_eq!(app.goto_state.as_ref().unwrap().input, "1");
        app.goto_submit();
        assert!(app.goto_state.is_none());
        assert_eq!(app.active_buffer().cursor, 0);

        let mut app = App::new(&[], false);
        let text: String = (0..30).map(|i| format!("line{i}\n")).collect();
        *app.active_buffer_mut() = crate::buffer::Buffer::from_str(&text, None);
        app.config.word_wrap = true;
        app.active_buffer_mut().visible_lines = 5;
        app.active_buffer_mut().visible_width = 40;
        app.goto_state = Some(crate::ui::goto::GotoState {
            input: "30".into(),
            rejected: false,
        });
        app.goto_submit();
        let (cursor, target, scroll) = {
            let buf = app.active_buffer();
            (buf.cursor, buf.rope.line_to_byte(29), buf.scroll_offset.0)
        };
        assert_eq!(cursor, target);
        assert!(scroll > 0);
        assert!(app.goto_state.is_none());
    }

    #[test]
    fn renumber_dialog_rewrites_the_bas_buffer_as_one_undo() {
        let mut app = App::new(&[], false);
        app.buffers[0].rope = ropey::Rope::from_str("10 PRINT\n20 GOTO 10\n");
        app.buffers[0].language = crate::buffer::Language::Basic;
        app.open_basic_tool(crate::ui::popups::basic_tool::BasicToolKind::Renumber);
        app.basic_tool.as_mut().unwrap().step = "5".into();
        app.basic_tool_submit();
        assert!(app.basic_tool.is_none());
        assert_eq!(app.active_buffer().text(), "5 PRINT\n10 GOTO 5\n");
        assert!(app.active_buffer().is_modified);
        app.undo();
        assert_eq!(app.active_buffer().text(), "10 PRINT\n20 GOTO 10\n");
    }

    #[test]
    fn renumber_refreshes_an_open_find() {
        let mut app = App::new(&[], false);
        app.buffers[0].rope = ropey::Rope::from_str("10 GOTO 100\n100 END\n");
        app.buffers[0].language = crate::buffer::Language::Basic;
        let mut find = crate::ui::find::FindState::new();
        find.query = "100".into();
        find.focus = crate::ui::find::FindFocus::Command;
        app.find_state = Some(find);
        app.update_find_matches();
        assert!(!app.find_state.as_ref().unwrap().matches.is_empty());
        app.open_basic_tool(crate::ui::popups::basic_tool::BasicToolKind::Renumber);
        app.basic_tool_submit();
        app.find_next();
        let text = app.active_buffer().text();
        assert_eq!(text, "10 GOTO 20\n20 END\n");
        let find = app.find_state.as_ref().unwrap();
        assert!(find.matches.is_empty(), "{:?}", find.matches);
        assert!(app.active_buffer().cursor <= app.active_buffer().rope.len_bytes());
    }

    #[test]
    fn renumber_keeps_the_dialog_when_the_step_is_empty() {
        let mut app = App::new(&[], false);
        app.buffers[0].language = crate::buffer::Language::Basic;
        app.open_basic_tool(crate::ui::popups::basic_tool::BasicToolKind::Renumber);
        app.basic_tool.as_mut().unwrap().step.clear();
        app.basic_tool_submit();
        let notice = app.basic_tool.as_ref().unwrap().notice.clone();
        assert!(notice.contains("Step must be 1 to 63999"), "{notice}");
    }

    #[test]
    fn compile_dialog_writes_the_prg_without_editing_the_buffer() {
        let dir =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/basic-tool-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bas = dir.join("dice.bas");
        let mut app = App::new(&[], false);
        app.buffers[0].rope = ropey::Rope::from_str("10 PRINT \"HI\"\n");
        app.buffers[0].language = crate::buffer::Language::Basic;
        app.buffers[0].path = Some(bas);
        let before = app.active_buffer().text();
        app.open_basic_tool(crate::ui::popups::basic_tool::BasicToolKind::Compile);
        app.basic_tool_submit();
        assert!(app.basic_tool.is_none());
        assert_eq!(app.active_buffer().text(), before);
        assert!(!app.active_buffer().is_modified);
        assert_eq!(app.format_status.as_deref(), Some("Wrote dice.prg"));
        assert!(dir.join("dice.prg").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
