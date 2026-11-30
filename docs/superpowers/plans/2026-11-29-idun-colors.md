# Idun Colors Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a full-screen Idun Settings → Colors screen that recolors the fourteen foreground roles and can reset them to the built-in Idun palette.

**Architecture:** `IdunPalette` in `src/idun.rs` is the session palette. `Config` stores it as `[idun_colors]`. While Idun is on, `apply_idun_palette` copies that palette onto the live `Theme` so existing paint paths follow it. Syntax highlighting reads the palette directly, and the highlight-cache key includes the eight syntax colors. The Colors popup edits the session palette; Save writes config, Reset restores the builtin, and Esc restores the snapshot from open.

**Tech Stack:** Rust 2021, ratatui 0.30, crossterm 0.29, existing `Theme` / `Config` / syntect highlighter. No new crate.

## Global Constraints

- Backgrounds stay black. Black (SGR 30) is not a choice.
- Chosen colors are foreground only. No bold, no underline, no background. SGR 1 flips the low bit of the color on this terminal.
- Names and codes are the spec table: white 97, light grey 37, grey 36, dark grey 90, light green 92, green 32, light blue 94, blue 34, cyan 96, yellow 93, brown 33, orange 35, light red 91, red 31, purple 95. `classic_fg` already emits those codes.
- Stored names are the lowercase table names, spaces included. Match is trim plus case-insensitive. `light_grey` is not a name.
- Defaults: text green, comment blue, variable yellow, function light green, keyword light green, type light green, string grey, number grey, spelling light red, line number green, status white, menu white, selection white, chrome green.
- `[idun_colors]` is its own table. The desktop `theme` key is not written by this screen. A normal terminal ignores the table.
- Reset copies the defaults onto the draft. It does not write and it does not close. Esc after Reset restores the palette from when the popup opened.
- Save writes through the existing `Config::save`, which swallows a failed write. Do not add an error popup.
- Colors... exists only in Idun mode. There is no chord and no mouse path.
- Spec: `docs/superpowers/specs/2026-11-29-idun-colors-design.md`.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` must pass. If `cargo` is the broken zcode proxy, use `$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo`.

---

### Task 1: C64 color table and palette

**Files:**
- Modify: `src/idun.rs`
- Test: `src/idun.rs` (`mod tests`)

**Interfaces:**
- Consumes: `classic_fg(Color) -> &'static str` already in `src/idun.rs`
- Produces:
  - `IdunColor { label: &'static str, color: Color, index: u8 }` (Copy)
  - `IDUN_COLORS: [IdunColor; 15]` in the table order above
  - `parse_idun_color(name: &str) -> Option<IdunColor>`
  - `IdunRole` with discriminants 0..13: `Text, Comment, Variable, Function, Keyword, Type, String, Number, Spelling, LineNumber, Status, Menu, Selection, Chrome`
  - `IdunRole::ALL: [IdunRole; 14]`, `IdunRole::label(self) -> &'static str` (`"Line number"`, `"Status"`, `"Menu"`, the rest the variant name)
  - `IdunPalette` (Copy): `builtin()`, `get(IdunRole) -> IdunColor`, `set(IdunRole, IdunColor)`, `style(IdunRole) -> Style` (fg only), `cycle(IdunRole, delta: i32)` (wraps the 15), `syntax_key() -> u64`

- [ ] **Step 1: Write the failing test**

Add this to the existing `mod tests` in `src/idun.rs`. Import `ratatui::style::{Color, Modifier}`.

```rust
#[test]
fn idun_colors_match_classic_fg_and_skip_black() {
    assert_eq!(IDUN_COLORS.len(), 15);
    assert!(IDUN_COLORS.iter().all(|c| c.color != Color::Black));
    let expected = [
        ("white", "97", Color::White),
        ("light grey", "37", Color::Gray),
        ("grey", "36", Color::Cyan),
        ("dark grey", "90", Color::DarkGray),
        ("light green", "92", Color::LightGreen),
        ("green", "32", Color::Green),
        ("light blue", "94", Color::LightBlue),
        ("blue", "34", Color::Blue),
        ("cyan", "96", Color::LightCyan),
        ("yellow", "93", Color::LightYellow),
        ("brown", "33", Color::Yellow),
        ("orange", "35", Color::Magenta),
        ("light red", "91", Color::LightRed),
        ("red", "31", Color::Red),
        ("purple", "95", Color::LightMagenta),
    ];
    for (i, (label, sgr, color)) in expected.iter().enumerate() {
        assert_eq!(IDUN_COLORS[i].label, *label);
        assert_eq!(IDUN_COLORS[i].color, *color);
        assert_eq!(classic_fg(IDUN_COLORS[i].color), *sgr);
        assert_eq!(parse_idun_color(label), Some(IDUN_COLORS[i]));
    }
    assert_eq!(parse_idun_color("  Light Grey "), Some(IDUN_COLORS[1]));
    assert_eq!(parse_idun_color("light_grey"), None);
    assert_eq!(parse_idun_color("black"), None);
}

#[test]
fn palette_defaults_cycle_and_do_not_use_bold() {
    let palette = IdunPalette::builtin();
    assert_eq!(palette.get(IdunRole::Text).label, "green");
    assert_eq!(palette.get(IdunRole::Comment).label, "blue");
    assert_eq!(palette.get(IdunRole::Variable).label, "yellow");
    assert_eq!(palette.get(IdunRole::Function).label, "light green");
    assert_eq!(palette.get(IdunRole::String).label, "grey");
    assert_eq!(palette.get(IdunRole::Spelling).label, "light red");
    assert_eq!(palette.get(IdunRole::Menu).label, "white");
    assert_eq!(palette.get(IdunRole::Chrome).label, "green");
    let style = palette.style(IdunRole::Keyword);
    assert_eq!(style.fg, Some(Color::LightGreen));
    assert!(style.bg.is_none());
    assert!(style.add_modifier.is_empty());
    assert!(!style.add_modifier.contains(Modifier::BOLD));
    let mut stepped = palette;
    stepped.set(IdunRole::Text, parse_idun_color("white").unwrap());
    stepped.cycle(IdunRole::Text, -1);
    assert_eq!(stepped.get(IdunRole::Text).label, "purple");
    stepped.cycle(IdunRole::Text, 1);
    assert_eq!(stepped.get(IdunRole::Text).label, "white");
    let before = stepped.syntax_key();
    stepped.set(IdunRole::Text, parse_idun_color("yellow").unwrap());
    assert_ne!(before, stepped.syntax_key());
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib idun_colors_match_classic_fg_and_skip_black -- --test-threads=8`

Expected: FAIL compiling, `IDUN_COLORS` not found.

- [ ] **Step 3: Write the minimal implementation**

In `src/idun.rs`, after `classic_fg`:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdunColor {
    pub label: &'static str,
    pub color: Color,
    pub index: u8,
}

const fn idun_color(index: u8, label: &'static str, color: Color) -> IdunColor {
    IdunColor { label, color, index }
}

pub const IDUN_COLORS: [IdunColor; 15] = [
    idun_color(0, "white", Color::White),
    idun_color(1, "light grey", Color::Gray),
    idun_color(2, "grey", Color::Cyan),
    idun_color(3, "dark grey", Color::DarkGray),
    idun_color(4, "light green", Color::LightGreen),
    idun_color(5, "green", Color::Green),
    idun_color(6, "light blue", Color::LightBlue),
    idun_color(7, "blue", Color::Blue),
    idun_color(8, "cyan", Color::LightCyan),
    idun_color(9, "yellow", Color::LightYellow),
    idun_color(10, "brown", Color::Yellow),
    idun_color(11, "orange", Color::Magenta),
    idun_color(12, "light red", Color::LightRed),
    idun_color(13, "red", Color::Red),
    idun_color(14, "purple", Color::LightMagenta),
];

pub fn parse_idun_color(name: &str) -> Option<IdunColor> {
    let key = name.trim().to_ascii_lowercase();
    IDUN_COLORS.iter().copied().find(|c| c.label == key)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum IdunRole {
    Text = 0,
    Comment,
    Variable,
    Function,
    Keyword,
    Type,
    String,
    Number,
    Spelling,
    LineNumber,
    Status,
    Menu,
    Selection,
    Chrome,
}

impl IdunRole {
    pub const ALL: [IdunRole; 14] = [
        IdunRole::Text,
        IdunRole::Comment,
        IdunRole::Variable,
        IdunRole::Function,
        IdunRole::Keyword,
        IdunRole::Type,
        IdunRole::String,
        IdunRole::Number,
        IdunRole::Spelling,
        IdunRole::LineNumber,
        IdunRole::Status,
        IdunRole::Menu,
        IdunRole::Selection,
        IdunRole::Chrome,
    ];

    pub fn label(self) -> &'static str {
        match self {
            IdunRole::Text => "Text",
            IdunRole::Comment => "Comment",
            IdunRole::Variable => "Variable",
            IdunRole::Function => "Function",
            IdunRole::Keyword => "Keyword",
            IdunRole::Type => "Type",
            IdunRole::String => "String",
            IdunRole::Number => "Number",
            IdunRole::Spelling => "Spelling",
            IdunRole::LineNumber => "Line number",
            IdunRole::Status => "Status",
            IdunRole::Menu => "Menu",
            IdunRole::Selection => "Selection",
            IdunRole::Chrome => "Chrome",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdunPalette {
    roles: [IdunColor; 14],
}

impl IdunPalette {
    pub fn builtin() -> Self {
        let pick = |label: &str| parse_idun_color(label).expect("builtin idun color");
        Self {
            roles: [
                pick("green"),
                pick("blue"),
                pick("yellow"),
                pick("light green"),
                pick("light green"),
                pick("light green"),
                pick("grey"),
                pick("grey"),
                pick("light red"),
                pick("green"),
                pick("white"),
                pick("white"),
                pick("white"),
                pick("green"),
            ],
        }
    }

    pub fn get(self, role: IdunRole) -> IdunColor {
        self.roles[role as usize]
    }

    pub fn set(&mut self, role: IdunRole, color: IdunColor) {
        self.roles[role as usize] = color;
    }

    pub fn style(self, role: IdunRole) -> Style {
        Style::default().fg(self.get(role).color)
    }

    pub fn cycle(&mut self, role: IdunRole, delta: i32) {
        let current = self.get(role).index as i32;
        let n = IDUN_COLORS.len() as i32;
        let next = (current + delta).rem_euclid(n) as usize;
        self.set(role, IDUN_COLORS[next]);
    }

    /// Eight syntax roles, 4 bits each. UI roles are paint-time and stay out.
    pub fn syntax_key(self) -> u64 {
        const SYNTAX: [IdunRole; 8] = [
            IdunRole::Text,
            IdunRole::Comment,
            IdunRole::Variable,
            IdunRole::Function,
            IdunRole::Keyword,
            IdunRole::Type,
            IdunRole::String,
            IdunRole::Number,
        ];
        let mut key = 0u64;
        for (i, role) in SYNTAX.iter().enumerate() {
            key |= u64::from(self.get(*role).index) << (i * 4);
        }
        key
    }
}
```

`builtin()` is a normal function. `idun_color` is a const fn. Add `use ratatui::style::Style;` next to the existing `Color` import.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --lib idun_colors_match_classic_fg_and_skip_black palette_defaults_cycle_and_do_not_use_bold -- --test-threads=8`

Expected: both PASS.

- [ ] **Step 5: Commit**

```bash
git add src/idun.rs
git commit -m "$(cat <<'EOF'
feat(idun): add the C64 palette the Colors screen will edit

The fifteen names are the colors the cartridge actually shows, and black is left out.
EOF
)"
```

---

### Task 2: `[idun_colors]` in config

**Files:**
- Modify: `src/config.rs`
- Test: `src/config.rs` (`mod tests`)

**Interfaces:**
- Consumes: `IdunPalette::builtin`, `parse_idun_color`, `IdunRole`, `IdunColor::label` from Task 1
- Produces:
  - `IdunColors` with fourteen `String` fields. The Rust field for type is `type_name`, serialized as `type` with `#[serde(rename = "type")]`. The other TOML keys match the field names: `text, comment, variable, function, keyword, string, number, spelling, line_number, status, menu, selection, chrome`.
  - `IdunColors::palette(&self) -> IdunPalette`
  - `IdunColors::from_palette(IdunPalette) -> Self`
  - `IdunColors::normalized(&self) -> Self`
  - `Config.idun_colors: IdunColors` with `#[serde(default)]`
  - `Config::from_toml_str(content: &str) -> Option<Config>` which normalizes after parse
  - `Config::load` uses `from_toml_str`

The popup label stays `Type`. The TOML key is `type`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn missing_idun_colors_use_the_builtin_names() {
    let cfg = Config::from_toml_str("theme = \"light\"\n").unwrap();
    assert_eq!(cfg.theme, "light");
    assert_eq!(cfg.idun_colors.text, "green");
    assert_eq!(cfg.idun_colors.variable, "yellow");
    assert_eq!(cfg.idun_colors.string, "grey");
    assert_eq!(cfg.idun_colors.chrome, "green");
}

#[test]
fn one_bad_idun_color_defaults_that_role_only() {
    let raw = r#"
theme = "dark-red"
[idun_colors]
text = "light_grey"
comment = "Light Blue"
"#;
    let cfg = Config::from_toml_str(raw).unwrap();
    assert_eq!(cfg.theme, "dark-red");
    assert_eq!(cfg.idun_colors.text, "green");
    assert_eq!(cfg.idun_colors.comment, "light blue");
    assert_eq!(cfg.idun_colors.menu, "white");
    let round = toml::to_string(&cfg.idun_colors).unwrap();
    assert!(round.contains("comment = \"light blue\""));
    assert!(!round.contains("light_grey"));
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib missing_idun_colors_use_the_builtin_names -- --test-threads=8`

Expected: FAIL compiling, `from_toml_str` not found.

- [ ] **Step 3: Write the minimal implementation**

Add `IdunColors` in `src/config.rs` and the field on `Config`. `Default` returns `IdunColors::from_palette(IdunPalette::builtin())`.

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IdunColors {
    pub text: String,
    pub comment: String,
    pub variable: String,
    pub function: String,
    pub keyword: String,
    #[serde(rename = "type")]
    pub type_name: String,
    pub string: String,
    pub number: String,
    pub spelling: String,
    pub line_number: String,
    pub status: String,
    pub menu: String,
    pub selection: String,
    pub chrome: String,
}

impl IdunColors {
    pub fn palette(&self) -> IdunPalette {
        let mut palette = IdunPalette::builtin();
        let pairs = [
            (IdunRole::Text, self.text.as_str()),
            (IdunRole::Comment, self.comment.as_str()),
            (IdunRole::Variable, self.variable.as_str()),
            (IdunRole::Function, self.function.as_str()),
            (IdunRole::Keyword, self.keyword.as_str()),
            (IdunRole::Type, self.type_name.as_str()),
            (IdunRole::String, self.string.as_str()),
            (IdunRole::Number, self.number.as_str()),
            (IdunRole::Spelling, self.spelling.as_str()),
            (IdunRole::LineNumber, self.line_number.as_str()),
            (IdunRole::Status, self.status.as_str()),
            (IdunRole::Menu, self.menu.as_str()),
            (IdunRole::Selection, self.selection.as_str()),
            (IdunRole::Chrome, self.chrome.as_str()),
        ];
        for (role, name) in pairs {
            if let Some(color) = parse_idun_color(name) {
                palette.set(role, color);
            }
        }
        palette
    }

    pub fn from_palette(palette: IdunPalette) -> Self {
        let name = |role: IdunRole| palette.get(role).label.to_string();
        Self {
            text: name(IdunRole::Text),
            comment: name(IdunRole::Comment),
            variable: name(IdunRole::Variable),
            function: name(IdunRole::Function),
            keyword: name(IdunRole::Keyword),
            type_name: name(IdunRole::Type),
            string: name(IdunRole::String),
            number: name(IdunRole::Number),
            spelling: name(IdunRole::Spelling),
            line_number: name(IdunRole::LineNumber),
            status: name(IdunRole::Status),
            menu: name(IdunRole::Menu),
            selection: name(IdunRole::Selection),
            chrome: name(IdunRole::Chrome),
        }
    }

    pub fn normalized(&self) -> Self {
        Self::from_palette(self.palette())
    }
}
```

`Config::from_toml_str`:

```rust
pub fn from_toml_str(content: &str) -> Option<Self> {
    let mut cfg = toml::from_str::<Config>(content).ok()?;
    cfg.idun_colors = cfg.idun_colors.normalized();
    Some(cfg)
}
```

`Config::load` replaces `toml::from_str` with `Self::from_toml_str(&content)`.

`Default` for `Config` sets `idun_colors: IdunColors::default()`. `IdunColors::default` is `IdunColors::from_palette(IdunPalette::builtin())`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --lib missing_idun_colors_use_the_builtin_names one_bad_idun_color_defaults_that_role_only -- --test-threads=8`

Expected: both PASS. Then `cargo test --lib config:: -- --test-threads=8` so the older config tests still pass.

- [ ] **Step 5: Commit**

```bash
git add src/config.rs src/idun.rs
git commit -m "$(cat <<'EOF'
feat(idun): store the C64 palette in its own config table

A missing or unknown name falls back to that role's default and leaves the desktop theme alone.
EOF
)"
```

---

### Task 3: Paint the live theme from the palette

**Files:**
- Modify: `src/idun.rs` (`apply_idun_palette`)
- Modify: `src/theme.rs` (`header_style`, `selection_style`, `cursor_style`)
- Modify: `src/ui/button.rs` (`idun_button_line`)
- Test: `src/theme.rs`, `src/ui/button.rs`

**Interfaces:**
- Consumes: `IdunPalette`, `IdunRole`, `IdunColor` from Task 1
- Produces: `apply_idun_palette(theme: &mut Theme, palette: &IdunPalette)`

Mapping onto the existing theme fields:

| Palette role | Theme field |
| --- | --- |
| Chrome | `editor_fg` |
| Menu | `header_fg` |
| Status | `status_fg` |
| Line number | `line_number_fg` |
| Selection | `accent`, `selection_bg`, `cursor_fg` |
| Spelling | `spell_error` |
| Keyword, Type, String, Number, Comment, Function | those fields |

Text is not `editor_fg`. The editor area is wired in Task 5. Popup frames, unfocused labels, and unfocused buttons already read `editor_fg`, so they become chrome. Focused buttons read `accent`, so they become selection.

`ColorDef` for a palette color is `ColorDef::Named` with the ratatui name, not the C64 label. Grey's ratatui name is `"cyan"` because `Color::Cyan` is SGR 36.

- [ ] **Step 1: Write the failing test**

In `src/theme.rs` tests:

```rust
#[test]
fn idun_header_is_not_bold_and_selection_follows_the_field() {
    let theme = Theme::idun();
    let header = theme.header_style();
    assert!(header.add_modifier.is_empty());
    let mut theme = theme;
    theme.selection_bg = ColorDef::Named("lightred".to_string());
    theme.cursor_fg = ColorDef::Named("lightred".to_string());
    assert_eq!(theme.selection_style().fg, Some(Color::LightRed));
    assert_eq!(theme.cursor_style().fg, Some(Color::LightRed));
    assert!(theme.cursor_style().add_modifier.is_empty());
}
```

In `src/ui/button.rs` tests:

```rust
#[test]
fn idun_button_line_uses_accent_and_editor_fg_without_bold() {
    let mut theme = Theme::idun();
    theme.accent = ColorDef::Named("lightred".to_string());
    theme.editor_fg = ColorDef::Named("cyan".to_string());
    let line = idun_button_line(&["[ Save ]", "[ Cancel ]"], Some(0), &theme);
    let save = line.spans.iter().find(|s| s.content == "[ Save ]").unwrap();
    let cancel = line.spans.iter().find(|s| s.content == "[ Cancel ]").unwrap();
    assert_eq!(save.style.fg, Some(Color::LightRed));
    assert_eq!(cancel.style.fg, Some(Color::Cyan));
    assert!(save.style.add_modifier.is_empty());
}
```

In `src/idun.rs` tests:

```rust
#[test]
fn apply_idun_palette_maps_roles_onto_theme_fields() {
    let mut theme = Theme::idun();
    let mut palette = IdunPalette::builtin();
    palette.set(IdunRole::Chrome, parse_idun_color("cyan").unwrap());
    palette.set(IdunRole::Menu, parse_idun_color("yellow").unwrap());
    palette.set(IdunRole::Text, parse_idun_color("red").unwrap());
    palette.set(IdunRole::Selection, parse_idun_color("light red").unwrap());
    apply_idun_palette(&mut theme, &palette);
    assert_eq!(Color::from(&theme.editor_fg), Color::Cyan);
    assert_eq!(Color::from(&theme.header_fg), Color::LightYellow);
    assert_eq!(Color::from(&theme.accent), Color::LightRed);
    assert_eq!(Color::from(&theme.keyword), Color::LightGreen);
}
```

Text stays off `editor_fg` on purpose. The assertion that chrome became cyan while text was set to red locks that split.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib apply_idun_palette_maps_roles_onto_theme_fields idun_header_is_not_bold_and_selection_follows_the_field -- --test-threads=8`

Expected: FAIL. Builtin `header_style` still adds bold, and `apply_idun_palette` does not exist. `selection_style` for Idun returns hardcoded white, so the light-red assertion fails too.

- [ ] **Step 3: Write the minimal implementation**

`header_style`: build the bg/fg style, then add `Modifier::BOLD` only when `self.name != "idun"`.

`selection_style`: the Idun arm returns `Style::default().fg(Color::from(&self.selection_bg))`.

`cursor_style`: the Idun arm returns `Style::default().fg(Color::from(&self.cursor_fg))` with no modifier.

`idun_button_line`: replace the hardcoded `Color::White` with `Color::from(&theme.accent)`. Leave the dim style on `theme.editor_fg`.

```rust
pub fn apply_idun_palette(theme: &mut crate::theme::Theme, palette: &IdunPalette) {
    let named = |role: IdunRole| color_def(palette.get(role).color);
    theme.editor_fg = named(IdunRole::Chrome);
    theme.header_fg = named(IdunRole::Menu);
    theme.status_fg = named(IdunRole::Status);
    theme.line_number_fg = named(IdunRole::LineNumber);
    let selection = named(IdunRole::Selection);
    theme.accent = selection.clone();
    theme.selection_bg = selection.clone();
    theme.cursor_fg = selection;
    theme.spell_error = named(IdunRole::Spelling);
    theme.keyword = named(IdunRole::Keyword);
    theme.type_name = named(IdunRole::Type);
    theme.string = named(IdunRole::String);
    theme.number = named(IdunRole::Number);
    theme.comment = named(IdunRole::Comment);
    theme.function = named(IdunRole::Function);
}

fn color_def(color: Color) -> crate::theme::ColorDef {
    let name = match color {
        Color::White => "white",
        Color::Gray => "gray",
        Color::Cyan => "cyan",
        Color::DarkGray => "darkgray",
        Color::LightGreen => "lightgreen",
        Color::Green => "green",
        Color::LightBlue => "lightblue",
        Color::Blue => "blue",
        Color::LightCyan => "lightcyan",
        Color::LightYellow => "lightyellow",
        Color::Yellow => "yellow",
        Color::Magenta => "magenta",
        Color::LightRed => "lightred",
        Color::Red => "red",
        Color::LightMagenta => "lightmagenta",
        _ => "green",
    };
    crate::theme::ColorDef::Named(name.to_string())
}
```

Check `Color::from` for `"gray"` and `"darkgray"` against the names in `theme.rs` (`"gray" | "grey"`, `"darkgray" | "dark_gray"`). Those match.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --lib apply_idun_palette_maps_roles_onto_theme_fields idun_header_is_not_bold idun_button_line -- --test-threads=8`

Expected: PASS, including the two existing `idun_button_line_marks_*` tests and `idun_theme_uses_named_ansi_colors`.

- [ ] **Step 5: Commit**

```bash
git add src/idun.rs src/theme.rs src/ui/button.rs
git commit -m "$(cat <<'EOF'
feat(idun): map the session palette onto the live theme

Idun chrome stops using bold so the color on the glass matches the name that was picked.
EOF
)"
```

---

### Task 4: Syntax roles and the highlight-cache key

**Files:**
- Modify: `src/syntax.rs` (`idun_scope_role`, `idun_role`, `idun_fg_style`, `idun_line`, `SyntaxHighlighter`)
- Modify: `src/highlight_cache.rs` (cache key)
- Test: `src/syntax.rs`, `src/highlight_cache.rs`

**Interfaces:**
- Consumes: `IdunPalette`, `IdunRole`, `parse_idun_color`
- Produces: `SyntaxHighlighter.palette: IdunPalette`. `idun_line` takes `&IdunPalette`. The cache key is `(Language, generation, source, syntax_key)`. Non-Idun uses `0`.

- [ ] **Step 1: Write the failing test**

In `src/syntax.rs` tests, using `syntect::parsing::Scope`:

```rust
#[test]
fn idun_roles_keep_comment_and_string_ahead_of_names() {
    let scope = |name: &str| Scope::new(name).unwrap();
    assert_eq!(
        idun_role(&[scope("comment.line"), scope("keyword")]),
        IdunRole::Comment
    );
    assert_eq!(
        idun_role(&[scope("string.quoted"), scope("variable.other")]),
        IdunRole::String
    );
    assert_eq!(
        idun_role(&[scope("variable.function")]),
        IdunRole::Function
    );
    assert_eq!(
        idun_role(&[scope("variable.other")]),
        IdunRole::Variable
    );
    assert_eq!(idun_role(&[scope("keyword.control")]), IdunRole::Keyword);
    assert_eq!(
        idun_role(&[scope("entity.name.type")]),
        IdunRole::Type
    );
    assert_eq!(
        idun_role(&[scope("constant.numeric")]),
        IdunRole::Number
    );
    assert_eq!(idun_role(&[]), IdunRole::Text);
}
```

In `src/highlight_cache.rs` tests, use the module's existing `line_at`:

```rust
#[test]
fn a_new_syntax_palette_refills_the_window() {
    let lines: Vec<String> = (0..5).map(|i| format!("let n{i} = {i};\n")).collect();
    let n = lines.len();
    let mut sh = SyntaxHighlighter::new();
    sh.idun = true;
    let mut cache = HighlightCache::new();
    cache.ensure_window(&sh, line_at(&lines), n, 0, 5, Language::Rust, 1, 1);
    cache.reset_parse_counter();
    sh.palette.set(IdunRole::Variable, parse_idun_color("red").unwrap());
    cache.ensure_window(&sh, line_at(&lines), n, 0, 5, Language::Rust, 1, 1);
    assert!(cache.lines_parsed() > 0);
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib idun_roles_keep_comment_and_string_ahead_of_names -- --test-threads=8`

Expected: FAIL compiling. `idun_role` still returns `&'static str`.

- [ ] **Step 3: Write the minimal implementation**

Change `idun_scope_role` to return `Option<IdunRole>`. Keep the existing prefix order. After the `variable.function` arm and before `storage.type.function`, a name that `starts_with("variable")` returns `IdunRole::Variable`. Map the old string returns: `"number"` → `Number`, `"function"` → `Function`, `"keyword"` → `Keyword`, `"type_name"` → `Type`.

`idun_role` returns `IdunRole::Comment` or `IdunRole::String` first, then the innermost `idun_scope_role`, else `IdunRole::Text`.

```rust
fn idun_fg_style(palette: &IdunPalette, role: IdunRole) -> Style {
    palette.style(role)
}
```

`idun_line` takes `palette: &IdunPalette` instead of constructing `Theme::idun()`. Both call sites (`highlight_lines` and `highlight_slice_from_state`) pass `&self.palette`.

`SyntaxHighlighter::new` sets `palette: IdunPalette::builtin()`.

Highlight cache key:

```rust
keys: Option<(Language, u64, u64, u64)>,
```

At the start of `ensure_window`:

```rust
let palette_key = if highlighter.idun {
    highlighter.palette.syntax_key()
} else {
    0
};
```

Every `Some((language, generation, source))` comparison and assignment in that function becomes `Some((language, generation, source, palette_key))`. There are four of each kind in `ensure_window` (the mismatch check, the empty-buffer return, the empty-window return, and the success store). `invalidate` still sets `keys = None`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --lib idun_roles_keep_comment a_new_syntax_palette_refills highlight_cache:: -- --test-threads=8`

Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/syntax.rs src/highlight_cache.rs
git commit -m "$(cat <<'EOF'
feat(idun): color variables from the palette and drop stale spans

A syntax-color change misses the highlight cache, so the next paint cannot reuse the old colors.
EOF
)"
```

---

### Task 5: Editor, scrollbar, menu, and find use the right role

**Files:**
- Modify: `src/ui/editor.rs`
- Modify: `src/ui/scrollbar.rs`
- Modify: `src/ui/header.rs` (`render_dropdown`)
- Modify: `src/ui/find.rs` (`bar_spans` Idun arm)
- Test: those files

**Interfaces:**
- Consumes: `apply_idun_palette`, `IdunPalette::style`, `IdunRole::Text`. After Task 3, `theme.line_number_fg` is the line-number color, `theme.header_fg` is the menu color, `theme.editor_fg` is chrome, and `theme.accent` is selection.
- Produces: editor base fill uses the text color. Scrollbar track and thumb use the line-number color. Dropdown rows and border use the menu color with no bold. Find labels use chrome. The focused find field uses selection.

- [ ] **Step 1: Write the failing test**

`src/ui/editor.rs`:

```rust
fn editor_base_style(app: &App) -> Style {
    if app.idun {
        app.idun_palette.style(IdunRole::Text).bg(Color::Black)
    } else {
        app.current_theme().editor_bg_style()
    }
}

#[test]
fn idun_editor_base_uses_the_text_color() {
    let mut app = App::new(&[], true);
    app.idun_palette.set(IdunRole::Text, parse_idun_color("yellow").unwrap());
    app.idun_palette.set(IdunRole::Chrome, parse_idun_color("green").unwrap());
    let style = editor_base_style(&app);
    assert_eq!(style.fg, Some(Color::LightYellow));
    assert_eq!(style.bg, Some(Color::Black));
}
```

`App` does not own `idun_palette` until Task 6. For this task, read the text color from a parameter instead of `App`, so the test does not depend on Task 6:

```rust
pub(crate) fn editor_base_style(idun: bool, palette: &IdunPalette, theme: &Theme) -> Style {
    if idun {
        palette.style(IdunRole::Text).bg(Color::Black)
    } else {
        theme.editor_bg_style()
    }
}
```

`src/ui/scrollbar.rs`:

```rust
fn bar_fg(theme: &Theme) -> (Style, Style) {
    if theme.name == "idun" {
        let line = Style::default().fg(Color::from(&theme.line_number_fg));
        (line, line)
    } else {
        (
            Style::default().fg(Color::from(&theme.editor_fg)),
            Style::default().fg(Color::from(&theme.accent)),
        )
    }
}

#[test]
fn idun_scrollbar_track_and_thumb_share_the_line_number_color() {
    let mut theme = Theme::idun();
    theme.line_number_fg = ColorDef::Named("lightblue".to_string());
    theme.accent = ColorDef::Named("white".to_string());
    let (track, thumb) = bar_fg(&theme);
    assert_eq!(track.fg, Some(Color::LightBlue));
    assert_eq!(thumb.fg, Some(Color::LightBlue));
}
```

`src/ui/header.rs`:

```rust
fn idun_dropdown_style(theme: &Theme) -> Style {
    Style::default()
        .fg(Color::from(&theme.header_fg))
        .bg(Color::Black)
}

#[test]
fn idun_dropdown_row_is_the_menu_color_without_bold() {
    let mut theme = Theme::idun();
    theme.header_fg = ColorDef::Named("yellow".to_string());
    let style = idun_dropdown_style(&theme);
    assert_eq!(style.fg, Some(Color::LightYellow));
    assert!(style.add_modifier.is_empty());
}
```

`src/ui/find.rs`, change the Idun triple and test the focused field color by extracting:

```rust
fn idun_find_styles(theme: &Theme) -> (Style, Style, Style) {
    let chrome = Style::default().fg(Color::from(&theme.editor_fg));
    let focus = Style::default().fg(Color::from(&theme.accent));
    (chrome, chrome, focus)
}
```

The tuple is `(bar, label, focused field)`.

```rust
#[test]
fn idun_find_label_is_chrome_and_the_focused_field_is_selection() {
    let mut theme = Theme::idun();
    theme.editor_fg = ColorDef::Named("cyan".to_string());
    theme.accent = ColorDef::Named("lightred".to_string());
    theme.status_fg = ColorDef::Named("white".to_string());
    let (bar, label, focused) = idun_find_styles(&theme);
    assert_eq!(bar.fg, Some(Color::Cyan));
    assert_eq!(label.fg, Some(Color::Cyan));
    assert_eq!(focused.fg, Some(Color::LightRed));
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib idun_editor_base_uses_the_text_color idun_scrollbar_track_and_thumb idun_dropdown_row_is_the_menu_color idun_find_label_is_chrome -- --test-threads=8`

Expected: FAIL compiling. The helpers do not exist yet.

- [ ] **Step 3: Write the minimal implementation**

Add the helpers above. Use them:

- `src/ui/editor.rs`: the paragraph at the unwrapped render, the horizontal-bar row fill, and the wrapped `Paragraph::new(lines)` all use `editor_base_style(app.idun, &app.idun_palette, theme)`. Task 6 adds `app.idun_palette`. Until that field exists, this task will not compile against `App`. So this task's editor helper takes `(idun, palette, theme)` and the three call sites pass `app.idun` and a palette argument. Add `pub idun_palette: IdunPalette` on `App` in this task, initialized in `App::new` to `IdunPalette::from` the config colors (`config.idun_colors.palette()`), and call `apply_idun_palette(&mut theme, &palette)` only when `idun` is true, after `theme = Theme::idun()`. Also set `highlighter.palette = palette`. That is the field Task 6 will keep using. Do not open the popup here.

- `render_ex` and `render_horizontal` in `scrollbar.rs`: replace the local `fg` and `accent` styles with `bar_fg(theme)`. Horizontal Idun styles stay foreground-only (no `.bg`). Non-Idun horizontal styles keep their background.

- `render_dropdown`: when `idun`, every row (focused and not) is `Span::styled(format!("{} {s}", if focused { ">" } else { " " }), idun_dropdown_style(theme))` with no `Modifier::BOLD`. The block and the list style use `idun_dropdown_style(theme)` plus `border_set(ASCII_BORDER)`. Non-Idun rows stay as they are.

- `bar_spans`: the Idun arm calls `idun_find_styles(theme)` for `(bg, dim, accent)`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --lib idun_editor_base_uses_the_text_color idun_scrollbar_track_and_thumb idun_dropdown_row_is_the_menu_color idun_find_label_is_chrome idun_app_wraps_and_uses_the_ansi_theme -- --test-threads=8`

Expected: PASS. `idun_app_wraps_and_uses_the_ansi_theme_without_saving` must still pass: `App::new` does not call `Config::save`.

- [ ] **Step 5: Commit**

```bash
git add src/app.rs src/ui/editor.rs src/ui/scrollbar.rs src/ui/header.rs src/ui/find.rs
git commit -m "$(cat <<'EOF'
feat(idun): paint text, scrollbars, menus, and find from their own roles

The editor fill follows the text color, and the scrollbar no longer uses a separate thumb color.
EOF
)"
```

---

### Task 6: Colors popup, keys, menu, and help

**Files:**
- Create: `src/ui/popups/idun_colors.rs`
- Modify: `src/ui/popups/mod.rs`
- Modify: `src/app.rs`
- Modify: `src/main.rs`
- Modify: `src/ui/header.rs`
- Modify: `src/ui/popups/help.rs`
- Test: `src/app.rs`, `src/ui/header.rs`, `src/ui/popups/help.rs`

**Interfaces:**
- Consumes: `IdunPalette`, `IdunRole`, `IdunColors::palette` / `from_palette`, `apply_idun_palette`, `idun_button_line`, `PopupFocus`, `popup_focus`, `open_configure` as the pattern
- Produces: `App::open_idun_colors`, `save_idun_colors`, `cancel_idun_colors`, `reset_idun_colors`, `idun_colors_key(KeyCode)`. Fields `show_idun_colors`, `idun_color_row`, `idun_color_footer: Option<usize>`, `idun_color_snapshot: Option<IdunPalette>`.

`idun_color_footer`: `None` means the list is focused. `Some(0|1|2)` is Save, Reset, Cancel.

- [ ] **Step 1: Write the failing test**

In `src/app.rs` tests:

```rust
#[test]
fn idun_colors_left_changes_one_row_and_wraps() {
    let mut app = App::new(&[], true);
    app.open_idun_colors();
    assert!(app.show_idun_colors);
    app.idun_color_row = IdunRole::Comment as usize;
    app.idun_colors_key(KeyCode::Left);
    assert_eq!(app.idun_palette.get(IdunRole::Comment).label, "light blue");
    assert_eq!(app.idun_palette.get(IdunRole::Text).label, "green");
    app.idun_colors_key(KeyCode::Right);
    assert_eq!(app.idun_palette.get(IdunRole::Comment).label, "blue");
    app.idun_palette.set(IdunRole::Text, parse_idun_color("white").unwrap());
    app.idun_color_row = IdunRole::Text as usize;
    app.idun_colors_key(KeyCode::Left);
    assert_eq!(app.idun_palette.get(IdunRole::Text).label, "purple");
}

#[test]
fn idun_colors_reset_does_not_write_and_esc_restores_the_open_palette() {
    let mut app = App::new(&[], true);
    app.idun_palette.set(IdunRole::Text, parse_idun_color("yellow").unwrap());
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
    let mut app = App::new(&[], true);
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
    let mut app = App::new(&[], true);
    app.open_idun_colors();
    app.idun_colors_key(KeyCode::Right);
    app.request_quit();
    assert_eq!(app.config.idun_colors.text, "green");
    assert!(app.show_idun_colors);
}

#[test]
fn idun_colors_enter_on_a_row_does_not_close() {
    let mut app = App::new(&[], true);
    app.open_idun_colors();
    app.idun_colors_key(KeyCode::Enter);
    assert!(app.show_idun_colors);
}

#[test]
fn normal_terminal_does_not_open_idun_colors() {
    let mut app = App::new(&[], false);
    app.open_idun_colors();
    assert!(!app.show_idun_colors);
}
```

In `src/ui/header.rs` tests, extend `idun_settings_menu_has_no_themes_entry`:

```rust
assert!(items.iter().any(|item| item == "Colors..."));
assert!(!menu_items("Settings", false).iter().any(|item| item == "Colors..."));
```

In `src/ui/popups/help.rs` tests:

```rust
#[test]
fn idun_help_lists_colors() {
    let rows = idun_help_rows();
    assert!(rows.iter().any(|(key, desc)| {
        *key == "Colors" && *desc == "Settings. Recolor text and the UI"
    }));
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib idun_colors_left_changes_one_row -- --test-threads=8`

Expected: FAIL compiling, `open_idun_colors` not found.

- [ ] **Step 3: Write the minimal implementation**

`src/ui/popups/mod.rs`: `pub mod idun_colors;`

`src/ui/popups/idun_colors.rs` draws only. State stays on `App`.

```rust
pub const ROLE_ROWS: usize = IdunRole::ALL.len();

pub fn colors_rect(area: Rect) -> Rect {
    area
}

pub fn visible_roles(area: Rect) -> usize {
    let inner = area.height.saturating_sub(2) as usize;
    inner.saturating_sub(5).max(1)
}

pub fn role_scroll(selected: usize, visible: usize) -> usize {
    selected.saturating_sub(visible.saturating_sub(1))
}

pub fn role_y(popup: Rect, selected: usize, scroll: usize) -> u16 {
    popup.y + 1 + (selected - scroll) as u16
}

pub fn footer_y(popup: Rect) -> u16 {
    let shown = visible_roles(popup).min(ROLE_ROWS);
    // shown role rows, one blank, two sample lines, one blank, then the footer
    popup.y + 1 + shown as u16 + 4
}

pub fn footer_labels() -> [&'static str; 3] {
    ["[ Save ]", "[ Reset ]", "[ Cancel ]"]
}
```

`render(f, area, app)` builds a full-screen `Block` titled `"Colors"`, `border_set(ASCII_BORDER)`, style `theme.editor_bg_style()` (chrome, after apply). Lines:

- one line per visible role: `"> "` or `"  "`, label padded to 14, then the color `label` in `palette.style(role)`. The mark and the role label use `palette.style(Selection)` when that row is focused, else `palette.style(Chrome)`. The color name always uses `palette.style(role)`.
- blank, syntax sample, UI sample, blank, then `idun_button_line` with `app.idun_color_footer`.

Samples, two spaces between tokens:

- `text` Text, `// comment` Comment, `var` Variable, `fn()` Function, `key` Keyword, `Type` Type, `"s"` String, `42` Number
- `menu` Menu, `status` Status, `1234` LineNumber, `spell` Spelling, `select` Selection, `chrome` Chrome

Each token is `palette.style(role)`.

`App` methods:

```rust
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
    self.config.save();
    self.idun_color_snapshot = None;
    self.show_idun_colors = false;
}
```

`idun_colors_key`:

- Esc: `cancel_idun_colors`
- Tab and BackTab: `footer = if footer.is_some() { None } else { Some(0) }`
- Enter on a row (`footer` is `None`): do nothing
- Enter on footer: 0 save, 1 reset, 2 cancel
- List focused: Up/Down wrap `idun_color_row` across `ROLE_ROWS`. Left `cycle(role, -1)`, Right `cycle(role, 1)`, then `sync_idun_palette`
- Footer focused: Left and Up subtract 1, Right and Down add 1, `rem_euclid(3)`

`popup_focus`: `else if self.show_idun_colors { Some(PopupFocus::IdunColors) }` before the configure arm.

`PopupFocus::IdunColors` must be added. Every match the compiler reports gets an arm. The ones with behavior:

- key dispatch (`main.rs` near the configure key arm): `PopupFocus::IdunColors => app.idun_colors_key(key.code)`
- paste and other "do nothing" groups that list `PopupFocus::Configure`: add `IdunColors` beside it
- click dispatch: `PopupFocus::IdunColors => {}`
- `idun_focus_cursor`: if `idun_color_footer` is `Some(i)`, `idun_button_mark(popup.x + 1, &footer_labels(), i, footer_y(popup))`. Otherwise `(popup.x + 1, role_y(popup, app.idun_color_row, role_scroll(...)))`. `popup` is `colors_rect(area)`.
- `compute_cursor_position` and `any_modal_open`: add `|| app.show_idun_colors` next to `show_configure`
- render in `ui()`: after configure, `if app.show_idun_colors { popups::idun_colors::render(f, area, app); }`

Menu: `settings_menu_items(true)` is `Configure...`, `Colors...`, `Help (Ctrl+G)`. Dispatch arm `"Colors" => app.open_idun_colors()`.

Help: insert `("Colors", "Settings. Recolor text and the UI")` in `idun_help_rows` after the Settings-related rows. Place it after `("Save As, lists, spelling", ...)`.

`refresh_highlight_cache` assigns `self.highlighter.palette = self.idun_palette` before `ensure_window`. Do that before the split borrow of `highlighter` and `highlight_cache`.

Quit is unchanged. `request_quit` must not call `save_idun_colors`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --lib idun_colors_ idun_settings_menu_has_no_themes idun_help_lists_colors -- --test-threads=8`

Expected: PASS. Then `cargo test --lib -- --test-threads=8` and `cargo clippy --all-targets -- -D warnings`.

Expected: the library tests pass and clippy is clean. Fix any new exhaustive-match error before calling the task done.

- [ ] **Step 5: Commit**

```bash
git add src/ui/popups/idun_colors.rs src/ui/popups/mod.rs src/app.rs src/main.rs src/ui/header.rs src/ui/popups/help.rs
git commit -m "$(cat <<'EOF'
feat(idun): add the Colors screen for the C64 palette

Save writes the fourteen roles, Reset restores the builtin palette, and Esc puts the opening colors back.
EOF
)"
```

---

### Task 7: Docs

**Files:**
- Modify: `AGENTS.md` (the Idun C64 mode bullet in section 1)
- Modify: `docs/Todo-List.md` (the Colors line)

**Interfaces:**
- Consumes: the behavior from Tasks 1–6. No new code.

- [ ] **Step 1: Update the docs**

Append this to the Idun bullet in `AGENTS.md`:

```text
Settings → Colors... edits the fourteen Idun foregrounds (text, comment, variable, function, keyword, type, string, number, spelling, line number, status, menu, selection, chrome). The color name is drawn in that color. Choices are the fifteen C64 colors from `classic_fg`, black excluded, stored in `[idun_colors]`. Reset restores `Theme::idun()` with variables yellow. Esc restores the palette from open. Save writes the table and does not change `theme`. Line number also colors both scrollbar tracks and thumbs. Menu colors the menu labels, tabs, and dropdown rows, with no bold. Selection colors marked text, the find match, the caret cell, and the focused row or button. Chrome colors popup frames, unfocused labels, and the find bar. The editor fill uses the text color. Design: `docs/superpowers/specs/2026-11-29-idun-colors-design.md`.
```

In `docs/Todo-List.md`, check off the Colors item and add the spec and plan paths the same way the Idun compatibility item does:

```markdown
- [x] Implement a stripped down version of the theming system for the Idun compatible mode. Choose colors for text, comments, variables and functions from the available C64 color pallet.
    Design: `docs/superpowers/specs/2026-11-29-idun-colors-design.md`.
    Plan: `docs/superpowers/plans/2026-11-29-idun-colors.md`.
    The Colors screen also covers keyword, type, string, number, spelling, line number, scrollbar, status, menu, selection, and chrome, and it can reset to the builtin palette.
```

- [ ] **Step 2: Commit**

```bash
git add AGENTS.md docs/Todo-List.md
git commit -m "$(cat <<'EOF'
docs: record the Idun Colors screen and mark it done

EOF
)"
```

Do this commit only after Tasks 1–6 are in the tree. The checkbox means the feature is implemented.
