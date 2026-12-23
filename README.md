<div align="center">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/logo.svg">
<source media="(prefers-color-scheme: light)" srcset="docs/logo.svg">
<img alt="rust-edit" src="docs/logo.svg" width="120">
</picture>

<h1>rust-edit</h1>
<p>Edit text and code in a Linux terminal, with tabs, menus, and a mouse.</p>
</div>

<div align="center">

![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)[![Release](https://img.shields.io/github/v/release/RapidFire770/rust-edit)][releases-url]![Platform](https://img.shields.io/badge/platform-Linux-blue?logo=linux&logoColor=white)

</div>

<div align="center">
<a href="#quick-start">Quick Start</a> ·
<a href="#install">Install</a> ·
<a href="#everyday-keys">Everyday keys</a> ·
<a href="https://github.com/RapidFire770/rust-edit/issues/new">Report a bug</a>
</div>

---

## Why rust-edit?

If you edit files in a Linux terminal and want menus, tabs, and a mouse alongside the keyboard, rust-edit is for you.

It keeps the habits of a desktop editor inside the terminal: several files open as tabs, a click to place the cursor, a drag to select text, and Ctrl+S to save.

## Features

- **The mouse and the keyboard both finish the job.** Click tabs, menus, scroll bars, and popup buttons, or use the matching keys.
- **Desktop editing habits.** Tabs, a menu bar, undo and redo, and the system clipboard.
- **A home-folder install and an application menu entry.** The menu item is named Rust-Edit and opens in your desktop's default terminal. An update asks before it replaces the copy you already have.
- **Updates from inside the editor.** When a new version is released, rust-edit offers it at startup and installs it if you say yes.
- **Themes you can switch or design.** Dark Red, Light, High Contrast, Solarized, Monochrome, and Terminal Green apply as soon as you choose them. You can also build, edit, and delete your own themes.
- **Find and replace you can type into.** Match case, a regular expression, or a whole word. You type the search, then Tab to the keys that jump between matches.
- **A prompt when a file changes on disk.** You can reload it, keep your copy, or reload that file quietly for the rest of the session. With **Auto-reload all** turned on, unmodified files reload on their own. rust-edit asks before it replaces a file that has unsaved edits.
- **Format the current file from the Tools menu.** rust-edit runs `rustfmt`, `black`, `prettier`, `clang-format`, `gofmt`, `zig fmt`, `perltidy`, `stylua`, or `xmllint` when that program is already installed. Otherwise it expands tabs to your tab size, strips trailing whitespace, and ends the file with a newline.
- **Jump to a function or a variable.** Tools → Function List and Tools → Variables List open a panel beside the file. Enter or a click moves the cursor to that name.
- **Color for many languages and config files.** Rust, Python, Go, Java, C, C++, C#, JavaScript, TypeScript, HTML, CSS, JSON, JSONC, TOML, YAML, INI, XML, and shell are among them. Help lists every extension. Other files stay plain text.

![Rust-Edit Screenshot](screenshot-rust-edit.png)

## Quick Start

Download the latest `rust-edit-x.x.x-x86_64-unknown-linux-gnu.tar.gz` from [Releases][releases-url], then:

```bash
tar -xzf rust-edit-x.x.x-x86_64-unknown-linux-gnu.tar.gz
cd rust-edit-x.x.x-x86_64-unknown-linux-gnu
./install.sh
rust-edit
```

On a 64-bit Raspberry Pi (Pi 3, 4, 5, 400, 500, or Zero 2 W), download `rust-edit-x.x.x-aarch64-unknown-linux-gnu.tar.gz` and run the same `./install.sh`. The Idun cartridge uses `rust-edit-x.x.x-aarch64-unknown-linux-musl.tar.gz`.

## Install

`./install.sh` installs rust-edit for your user. The release archive already contains the program. Run it from that unpacked folder. A copy that has been moved to the trash refuses to install.

| Piece                  | Where it goes                                              |
|------------------------|------------------------------------------------------------|
| Program                | `~/.local/bin/rust-edit`                                   |
| Uninstaller            | `~/.local/bin/rust-edit-uninstall`                         |
| Application menu entry | Rust-Edit, opened in your default terminal                 |
| Menu icon              | `~/.local/share/icons/hicolor/scalable/apps/rust-edit.svg` |

When a newer release is on GitHub, rust-edit says so at startup. **Update** downloads and installs it while you keep working, and the new version runs the next time you start the editor. **Later** asks again at the next start. **Skip this version** waits for the release after it. **Settings → Check for Updates** looks at any time. The check asks GitHub for the newest release and sends nothing about you or your files. Turn it off with **Check for updates** in Configure. It needs `curl` or `wget`, and it works in the copy `install.sh` put in your home folder.

You can also update by hand: unpack the new release and run `./install.sh`. When a copy is already installed, the script compares versions and asks before replacing it. `./install.sh --yes` answers yes to that prompt, including a reinstall or a downgrade.

The menu entry and icon normally live under `~/.local/share`. When `XDG_DATA_HOME` is set, they go there instead.

When the shell cannot find `rust-edit`, add `~/.local/bin` to your PATH. Put this line in `~/.profile`, then open a new terminal:

```bash
export PATH="$HOME/.local/bin:$PATH"
```

sudo does not look in `~/.local/bin`. The installer asks whether to link `~/.local/bin/rust-edit` into `/usr/local/bin`, which is on sudo's command path. Saying yes asks for your password once. Saying no still leaves the home-folder install in place. The link points at the copy in your home folder, and sudo runs that file as root. `rust-edit-uninstall` removes that link when it points at this copy.

```bash
sudo rust-edit /etc/hosts
```

When the menu entry is missing after install, log out and back in.

Remove the program from any directory with `rust-edit-uninstall`. From an unpacked archive, `./install.sh --uninstall` removes the same files: the program, the menu entry, and the icon. Settings in `~/.config/rust-edit` stay in place.

## Usage

Start on an empty tab, or name the files to open:

```bash
rust-edit
rust-edit notes.md src/main.rs
rust-edit --help
rust-edit --version
```

`-h` and `--help` list the options and exit. `--version` and `-V` print the version and exit. `--idun` and `--no-idun` force the Commodore 64 layout on or off (see [Idun](#commodore-64-through-an-idun-cartridge)). `--` ends option parsing, so a file that is itself named `--help` or `--version` still opens:

```bash
rust-edit -- --help
```

Every other argument is a path to open.

### System files

A file you can read but not write opens with a read-only notice. The status bar says Read-only. Ctrl+S explains why the save failed and leaves the modified mark on the tab. Your edits stay in the tab. Save As (Ctrl+Alt+S) can store a copy in a folder you can write.

If you skipped the `/usr/local/bin` link during install, `sudo rust-edit` is not found. Pass the real program path instead:

```bash
sudo ~/.local/bin/rust-edit /etc/hosts
```

The notice prints that command with the path of the binary you are running.

### Menus

The menu bar is **File**, **Edit**, **Tools**, and **Settings**. Alt+F, Alt+E, Alt+T, and Alt+S open them. A click opens them too. Left, Right, and Tab move between those four menus while one is open.

- **File** creates a tab, opens and saves, closes a tab, and quits. Closing or quitting with unsaved edits asks you to confirm.
- **Edit** is Undo, Redo, Cut, Copy, Paste, and Select All, the same actions as Ctrl+Z, Ctrl+Y, Ctrl+X, Ctrl+C, Ctrl+V, and Ctrl+A. Cut with no selection copies the current line and leaves it in place. Ctrl+C and Ctrl+X use the system clipboard. A terminal paste (Ctrl+Shift+V or Super+V) goes in at the cursor, and one Ctrl+Z takes it back out.
- While Find is open, Ctrl+A replaces every match. While Go to Line is open, Ctrl+A does nothing. Edit → Select All selects the whole file in both cases.
- **Open** and **Save As** start as a path dialog. A path can start with `~` for your home folder. Save As asks before it replaces a file that already exists. **Browse…** opens the folder listing. On Open, that listing can switch to recent files; each recent row shows `name @ directory`, and a long directory is truncated from the left. Click `[x]`, or press Delete or Backspace, to drop one recent; **Clear** empties the list. Paths that no longer exist are removed when you open the list. On Save As, type a file name and choose **Use folder** to save into the folder you are viewing.
- **File → Open Project Folder** lists recent project folders the same way, and **Browse** picks another directory. The recent list is kept between sessions.
- **File → Project Browser** shows or hides that folder's tree. It opens on the left, and Left and Right move it, the same as a symbol list. Enter or a click opens a file or expands a folder. `x` or `[x]` hides the tree and keeps the folder until you quit. `r` reloads the open folders. `[` and `]`, or a drag on the inner edge, resize it. With the tree focused, `n` makes a new folder, `c` copies the selected file, `m` moves or renames the selected file or folder, and `d` or Delete deletes it. A right click on a row offers the same actions. Paths you type start at the project folder, and naming an existing folder puts the item inside it. Nothing is overwritten. Deleting asks first and is permanent. A file you have open follows a move. The tree does not reopen on the next start.
- **Tools → Find & Replace** opens the find bar. Tab moves from the query, to the replacement, to the command keys. On the command keys, `n` and `N` move between matches, and `c`, `x`, and `w` toggle case, regular expression, and whole word. Whole word applies to a plain search. A regular expression is the pattern you type.
- Enter and `r` replace the current match with the replacement as written. While the bar is open, Ctrl+A replaces every match. An empty replacement leaves the text alone. Replace All on a regular expression expands groups such as `$1`, and follows the case toggle like the search does.
- **Tools → Go to Line** opens a one-row bar. Type a line number, counting from 1, and press Enter or click `[ Go ]`. The caret moves to the start of that line and the bar closes. A missing line leaves the bar open and shows `No such line`. Esc closes it. The desktop shortcut is Ctrl+G. On the Idun terminal the Tools item opens it, and Ctrl+G stays help.
- **Tools → Format Document** formats the current file. The status bar names the formatter that ran (`rustfmt`, `black`, `prettier`, `clang-format`, `gofmt`, `zig`, `perltidy`, `stylua`, `xmllint`, or editor preferences). PHP, Ruby, SQL, INI, TOML, shell, and the other languages without one of those tools use the editor-preferences cleanup. When an external formatter runs and fails, the file is left as it was and a message explains why.
- **Tools → Word Count** (Alt+W) reports words, characters, and lines for the file. A selection adds the same word and character counts for that span.
- **Tools → Function List** and **Tools → Variables List** open a panel of names in the current file. There is no shortcut to open one. Enter or a click jumps to the name. Esc leaves the panel open and returns to the editor. Alt+Left and Alt+Right focus the open list on that side. The header of that list uses the accent background while it has the keyboard. `x` or `[x]` closes it. Left and Right move the focused list to that side. With that panel focused, `[` narrows it and `]` widens it by one column. Drag the vertical bar on its inner edge to resize it with the mouse. The two lists stay open together only on opposite sides. Rust, Python, Go, JavaScript, TypeScript, Java, C#, C, and C++ are scanned. Another kind of file says it has no symbol list.
- When the active file is `.bas`, Tools shows **Renumber Lines** and **Compile to PRG**. Renumber asks for a step, filled in as 10. Compile asks for a path, a step filled in as 10, and whether to strip `REM`. The source stays as it is. `rust-edit --bas2prg file.bas` compiles with step 10 and keeps comments. `--step` and `--strip-rem` change that. `-o` sets the output path.
- **Settings → Configure** sets tab size, word wrap, line numbers, syntax highlighting, spellcheck, whether unmodified files reload on their own, and whether to look for updates at startup.
- **Tools → Toggle Syntax Highlighting** is the same switch as in Configure. Turning color off helps on a slow machine or a very large file.
- **Tools → Toggle Spellcheck** is the same switch. While it is on, misspelled words keep their syntax color and gain a red underline, and a word you are still typing is underlined after a brief pause or as soon as you leave it. In code, that mark is limited to comments and strings. Markdown, plain text, and reStructuredText check the writing and skip fenced code. Put the cursor on a marked word and press F7, or choose **Tools → Spelling (F7)**. Pick a suggestion with the keyboard or a click. **Add word** saves it in `dictionary.txt` next to `config.toml`. **Tools → Dictionary** lists those words. **Add** and **Edit** open a text box on top of the list. Delete, Backspace, or `[x]` removes a word. **Ignore** hides that spelling until you quit. Spellcheck uses the SCOWL American English word list.
- **Settings → Themes** applies a built-in theme or edits a custom one. The editor redraws with the new colors immediately.
- **Settings → Check for Updates** looks for a new release (see [Install](#install)).
- **Settings → Help** is the same window as F1: Shortcuts, Languages, and About.

Enter keeps the indentation of the current line, and adds one more level when that line ends in `{`, `[`, `(`, or `:`. Tab inserts spaces at the cursor. The number of spaces is your tab size. A tab character already in a file lines up at the next tab stop, and wide characters such as CJK text and emoji take two columns. A selection indents with Tab and dedents with Shift+Tab.

### Files changed on disk

When another program writes a file you have open, rust-edit offers **Reload**, **Always**, and **Keep**. **Always** reloads that file quietly until you quit. **Auto-reload all** in Configure does that for every unmodified file. A file with unsaved edits still asks. If the file is deleted on disk, your text stays open and the status bar reports the deletion once.

## Everyday keys

F1 lists every shortcut. These are the ones you need on the first day.

| Action                              | Key                                           |
|-------------------------------------|-----------------------------------------------|
| New tab                             | Ctrl+N                                        |
| Open                                | Ctrl+O                                        |
| Save                                | Ctrl+S                                        |
| Save As                             | Ctrl+Alt+S                                    |
| Close tab                           | Ctrl+W                                        |
| Quit                                | Ctrl+Q                                        |
| Undo / redo                         | Ctrl+Z / Ctrl+Y                               |
| Cut / copy / paste                  | Ctrl+X / Ctrl+C / Ctrl+V                      |
| Select all                          | Ctrl+A (while Find and Go to Line are closed) |
| Clear the selection                 | Esc                                           |
| Find                                | Ctrl+F, then Tab to move between fields       |
| Go to line                          | Ctrl+G                                        |
| Help                                | F1                                            |
| Word count                          | Alt+W                                         |
| Word wrap                           | Alt+Z                                         |
| Spelling suggestions                | F7                                            |
| Toggle comment                      | Ctrl+/                                        |
| Switch to tab 1–9                   | Alt+1 … Alt+9                                 |
| Open File / Edit / Tools / Settings | Alt+F / Alt+E / Alt+T / Alt+S                 |
| Focus left / right symbol list      | Alt+Left / Alt+Right                          |
| Narrow / widen focused panel        | `[` / `]`                                     |

Ctrl+/ comments or uncomments the current line, or the selected lines.

- `//` for Rust, C, C++, JavaScript, TypeScript, Java, C#, Go, PHP, Scala, Groovy, D, Objective-C, Objective-C++, Zig, JSONC, and KickAss
- `#` for Python, TOML, YAML, shell, Ruby, Perl, R, Tcl, Java Properties, and Makefiles
- `--` for SQL, Lua, and Haskell
- `;` for INI, Clojure, and Lisp. An INI line that starts with `#` is not treated as a comment, so the toggle inserts `;` in front of it
- `%` for Erlang, LaTeX, and TeX
- `REM` for Batch, in any letter case. A longer word such as `REMote` is not a comment
- `REM` for BASIC, in any letter case, placed after a leading line number. `10 PRINT "HI"` becomes `10 REM PRINT "HI"`. A longer word such as `REMOTE` is not a comment
- Markdown, HTML, and XML wrap one line as `<!-- text -->`, and wrap a multi-line selection as a `<!--` line above and a `-->` line below
- CSS uses `/* */` the same way. OCaml uses `(* *)`

JSON, Diff, reStructuredText, and plain text have no comment syntax. The status bar says so.

Ctrl+Z takes back one word at a time while you type. A run of Backspace or Delete, a paste, and a deleted selection each come back in one step.

Shift with the arrow keys, Home, End, Page Up, or Page Down extends the selection. Page Up and Page Down move by a page. With word wrap on, Up and Down move through each wrapped row of a long line. Alt+H and Alt+L scroll sideways.

## Mouse

Click a tab to switch to it. Middle-click a tab to close it. Right-click a row of the project tree to copy, move, or delete it, or to make a folder. Click `[+]` for a new tab. When the tab strip overflows, click `[<]` and `[>]`, or roll the wheel over the tabs.

Click in the text to place the cursor, and drag to select. The wheel scrolls vertically. Shift and the wheel scroll horizontally. Drag the scroll bars to move through a long file or a long line. The horizontal bar shows up when word wrap is off and a line is wider than the window.

Popup buttons accept a click, including save confirmations, the file browser, Configure, and theme colors.

## Settings

rust-edit starts from these defaults. Changing a setting, or opening a file, writes `~/.config/rust-edit/config.toml`. When `XDG_CONFIG_HOME` is set, that file is `$XDG_CONFIG_HOME/rust-edit/config.toml`.

| Setting             | Default               | In the file            |
|---------------------|-----------------------|------------------------|
| Tab size            | 4 spaces, from 1 to 8 | `tab_size`             |
| Word wrap           | Off                   | `word_wrap`            |
| Line numbers        | On                    | `show_line_numbers`    |
| Auto-reload all     | Off                   | `auto_reload_all`      |
| Spellcheck          | Off                   | `spellcheck`           |
| Syntax highlighting | On                    | `syntax_highlighting`  |
| Check for updates   | On                    | `check_updates`        |
| Theme               | Dark Red              | `theme` = `"dark-red"` |
| Idun layout         | Auto                  | `idun`                 |

Theme names in that file are `dark-red`, `light`, `high-contrast`, `solarized`, `monochrome`, and `terminal-green`, plus the name of any theme you create. `idun` is `"on"`, `"off"`, or `"auto"`. Auto turns the Idun layout on only when `TERM` is `vt100`. The editor also keeps up to 10 recent file paths in the same file. Uninstall leaves this directory alone.

## Languages

Highlighting follows the file extension. A few names are recognized with no extension: `Makefile`, `GNUmakefile`, `Gemfile`, `Rakefile`, `Vagrantfile`, `config.ru`, and the shell startup files `.bashrc`, `.bash_profile`, `.bash_login`, `.bash_logout`, `.profile`, `.zshrc`, and `.zprofile`.

| Language         | Extensions                                                                    |
|------------------|-------------------------------------------------------------------------------|
| Bash / Shell     | `.sh`, `.bash`, `.zsh`, `.fish`, and the shell startup files above            |
| BASIC            | `.bas`                                                                        |
| Batch            | `.bat`, `.cmd`                                                                |
| C                | `.c`, `.h`                                                                    |
| C#               | `.cs`, `.csx`                                                                 |
| C++              | `.cpp`, `.cc`, `.cxx`, `.cp`, `.hpp`, `.hh`, `.hxx`, `.inl`, `.ipp`           |
| Clojure          | `.clj`, `.cljs`, `.cljc`                                                      |
| CSS              | `.css`                                                                        |
| D                | `.d`, `.di`                                                                   |
| Diff             | `.diff`, `.patch`                                                             |
| Erlang           | `.erl`, `.hrl`                                                                |
| Go               | `.go`                                                                         |
| Groovy           | `.groovy`, `.gvy`, `.gradle`                                                  |
| Haskell          | `.hs`                                                                         |
| HTML             | `.html`, `.htm`, `.shtml`, `.xhtml`                                           |
| INI              | `.ini`, `.cfg`                                                                |
| Java             | `.java`                                                                       |
| Java Properties  | `.properties`                                                                 |
| JavaScript       | `.js`, `.mjs`, `.jsx`                                                         |
| JSON             | `.json`                                                                       |
| JSONC            | `.jsonc`                                                                      |
| KickAss          | `.asm`                                                                        |
| LaTeX            | `.tex`, `.ltx`                                                                |
| Lisp             | `.lisp`, `.cl`, `.el`, `.scm`, `.ss`                                          |
| Lua              | `.lua`                                                                        |
| Makefile         | `.mk`, `.mak`, `Makefile`, `GNUmakefile`                                      |
| Markdown         | `.md`, `.markdown`                                                            |
| Objective-C      | `.m`                                                                          |
| Objective-C++    | `.mm`                                                                         |
| OCaml            | `.ml`, `.mli`                                                                 |
| Perl             | `.pl`, `.pm`, `.pod`                                                          |
| PHP              | `.php`, `.phtml`, `.php3`, `.php4`, `.php5`, `.php7`, `.phps`, `.phpt`        |
| Python           | `.py`, `.pyw`, `.pyi`, `.py3`                                                 |
| R                | `.r`                                                                          |
| reStructuredText | `.rst`, `.rest`                                                               |
| Ruby             | `.rb`, `.rake`, `.gemspec`, `Gemfile`, `Rakefile`, `Vagrantfile`, `config.ru` |
| Rust             | `.rs`                                                                         |
| Scala            | `.scala`, `.sbt`                                                              |
| SQL              | `.sql`, `.ddl`, `.dml`                                                        |
| Tcl              | `.tcl`                                                                        |
| TeX              | `.sty`, `.cls`                                                                |
| TOML             | `.toml`                                                                       |
| TypeScript       | `.ts`, `.tsx`                                                                 |
| XML              | `.xml`, `.xsd`, `.xslt`, `.svg`, `.rss`, `.opml`                              |
| YAML             | `.yaml`, `.yml`                                                               |
| Zig              | `.zig`                                                                        |

Markdown is highlighted as Markdown source. `.h` is C. `.conf`, `.t`, and `.pyx` stay plain text.

**Format Document** calls a formatter only when it is installed:

| Files                                                                   | Program                                                              |
|-------------------------------------------------------------------------|----------------------------------------------------------------------|
| Rust                                                                    | `rustfmt`                                                            |
| Python                                                                  | `black`                                                              |
| JavaScript, TypeScript, JSON, JSONC, YAML, Markdown, HTML, CSS          | `prettier`                                                           |
| C, C++, Java, C#, Objective-C, Objective-C++                            | `clang-format`                                                       |
| Go                                                                      | `gofmt`                                                              |
| Zig                                                                     | `zig fmt --stdin`                                                    |
| Perl                                                                    | `perltidy`                                                           |
| Lua                                                                     | `stylua`                                                             |
| XML                                                                     | `xmllint`                                                            |
| Other highlighted files, including PHP, Ruby, SQL, INI, TOML, and shell | editor-preferences cleanup: tabs, trailing whitespace, final newline |

## Prerequisites

The `x86_64-unknown-linux-gnu` archive:

| Requirement | What you need                                    |
|-------------|--------------------------------------------------|
| System      | 64-bit Linux (`x86_64`)                          |
| C library   | glibc 2.39 or newer                              |
| Kernel      | Linux 6.1 or newer                               |
| Terminal    | UTF-8, plus mouse support if you want to click   |
| Color       | True color, so theme colors match their palettes |

Ubuntu 24.04, Debian 13, Fedora 40 and newer, and Arch meet the library and kernel requirement. Debian 12 and Fedora 38 are older than the x86_64 archive.

The `aarch64-unknown-linux-gnu` archive runs on 64-bit Raspberry Pi OS. It needs glibc 2.36, so Bookworm and Trixie both work. The terminal and color rows above apply to that build too.

rust-edit is aimed at common Linux terminals, including kitty, WezTerm, Alacritty, foot, and GNOME Terminal.

### Commodore 64 through an Idun cartridge

On the cartridge's terminal (`TERM=vt100`), rust-edit switches to a 24-row layout by itself. `--idun` turns that layout on in any terminal, and `--no-idun` keeps it off. The `idun` key in `config.toml` sets the default. Download `rust-edit-x.x.x-aarch64-unknown-linux-musl.tar.gz` and run `./install.sh` from the unpacked folder.

To build that binary on a workstation, Zig has to be on `PATH`. Syntax highlighting pulls in a C library, and that build uses Zig instead of `aarch64-linux-musl-gcc`.

```bash
cargo build --release --target aarch64-unknown-linux-musl
```

Copy `target/aarch64-unknown-linux-musl/release/rust-edit` to `~/.local/bin/rust-edit` on the cartridge. F1 through F8 do not reach the program. Help is Ctrl+G. Up and Down scroll it. Ctrl+T and Ctrl+D page it. The menus are Ctrl+P.

## Contributing

Bug reports and changes are welcome on [GitHub][repo-url]. For a display problem, name your terminal and include the output of `rust-edit --version`.

## License

MIT. See [LICENSE](LICENSE).

---

Crafted with [Readme Craft](https://github.com/motiful/readme-craft)

<!-- Reference-style links -->

[releases-url]: https://github.com/RapidFire770/rust-edit/releases
[repo-url]: https://github.com/RapidFire770/rust-edit
