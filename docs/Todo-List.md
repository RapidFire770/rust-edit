# Fixes & Bugs:

### Minor:

- [x] When a whole line of text gets pasted at one time by the user and they do ctrl+z it should erase the whole pasted line instead of one letter at a time. This appears to be an issue when it is an item pasted from the Operating systems clipboard instead of something copied and pasted from within the rust-edit program.
- [x] Cut, copy and paste shortcuts are not using the Operating systems clipboard correctly. Nothing copied or cut appears in the operating systems clipboard for use outside of the rust-edit program.
- [x] Add better descriptions to the help.rs in the "View & Tools" section for Format Document, Function List and Variables List. Current descriptions do not properly describe to the user what they do or open.
- [x] Esc unfocuses from the Function or Variable list sidebars but there doesn't seem to be a way to refocus on either of the sidebars with the keyboard once you leave focus on them. This leaves the mouse as the only option for using the sidebars which is against our Keyboard and Mouse being first class citizens with every action having to be reachable both ways.
- [x] Project Browser Sidebar has an issue with the scrollbar. When several folders are open with many files the scrollbar stops allowing scrolling to the bottom of the file list. If you do manage to get it to scroll to the bottom of the list by opening and closing several folders it will get stuck not allowing scrolling back to the top of the list. This bug appears to be happening in the variables list and the function list as well. Scrolling appears to work fine when using the keyboard arrows to move up and down the list but not when using the mouse scroll wheel.
- [x] The buttons in the open project folder popup do not highlight when the mouse is over them as it does in our other popup windows.
- [x] Clicking the [x] on a Recent row in the open project folder popup removes the keyboard-selected row instead of the row that was clicked.
- [x] The text cursor does not appear in many of the popup text entry fields making it hard to tell if the text field is selected and able to be typed into.
- [x] The Open project folder popup does not allow the arrow/cursor keys to move between the Browser, Clear, Up, Use Folder, Hidden. Recent and Cancel buttons when they are in focus for both the regular and Idun cartridge compat modes.
- [x] In Idun mode the find bar does not show the options for [c]case [x]regex [w]word so the user does not have any indication they are usable or can be turned on and off. Need a way to display those to the user and when each option is active like in the main mode of the program. Possibly have the find bar take up 2 rows at the bottom of the screen instead of one so that those options are able to display.
- [x] In idun mode the [<] and [>] buttons and cursor key movement option to move a sidebar from one side to the other should be disabled as those sidebars are full screen windows when open so the user cannot actually move them from one side to the other. All the user can see when using the cursor key to move the sidebar is the boarder move from one side of the screen to the other.
- [x] The left sidebar title bar with the [>][x] buttons stops a column short of the separator next to the editor, while the right sidebar title bar sits flush against its separator. The blank column is the sidebar scrollbar column, which the title bar did not cover on either side.
- [x] There is no highlight on which tab is currently selected when running in idun mode on the C64 via the idun cartridge. The cartridge draws foreground only, so the active tab uses the selection color and the other tabs use chrome.
- [x] Check all popup dialog boxes buttons and text for visual consistency and fix them as some do not have correct spacing from the edges of the popup box so text and buttons are running up against the edges and do not have equal spacing on both sides.

### Major:

- [x] In idun mode on the idun cartridge there is some very bad performance issues that are not noticeable on a normal desktop or laptop in the main program mode. It happens when a large document or code file is open such as the main.rs for this project. When on the tab for that file scrolling the file and moving the cursor is very slow and typing any letters takes several seconds to appear. Moving back to another tab with a smaller file of only a few hundred lines returns performance to usable. This issue also shows itself when logged in over ssh to the idun cartridge's pi zero 2 w and using the normal mode of the program. When viewing system resources with btop over ssh the program appears to use 20% of the CPU but 90-100% of a single CPU core of the Pi when the user tries to move around the file or type anything, even just sitting with the file open on the screen and not doing anything appears to keep the single CPU core maxing out. For being a terminal editor it appears to be far to CPU resource intensive for usage on lower end hardware such as arm devices like the Pi. Optimization options will need to be looked into to make the editor properly usable on lower end devices like the Pi Zero 2 W. 
  - As one of the optimizations possibly look at making the program more multithreaded so it doesn’t hit one CPU core with everything.
  - Look into why the program is maxing out a CPU core on lower end hardware when nothing is happening on screen besides sitting at a static screen of text. The program should not be burning heavy CPU cycles to just blink a cursor on the screen while the user just has a document open and reading. Scrolling the document, typing and moving the cursor around needs to feel smooth and instant, this is the case when the file is still small, up to at least 500 lines.
  - Findings, measured on the cartridge: `docs/superpowers/notes/2026-12-01-pi-performance.md`. Design: `docs/superpowers/specs/2026-12-01-pi-performance-design.md`. Plan: `docs/superpowers/plans/2026-12-01-pi-performance.md`. 

- [x] Code review fixes (6 Dec 2026): undo back to the saved text still showed the file as modified; tabs and wide characters put the cursor in the wrong column; plain Replace All landed in the wrong place after non-ASCII text; regex Replace All ignored the case toggle; Save As replaced files without asking; a bad config.toml was overwritten; Help and `--help` text fixes; Pi speedups (per-tab highlight cache, no overscan after an edit, one parse per line on Idun, buffered Idun output, release profile).

---

# Features:

- [x] Tools for code files: Function List and Variables List - when in a code file you can open these side panels on the left or right side of the window to show defined functions or variables in that file and select them to quickly jump to that function in the editor window. They cannot be open at the same time unless they are both on separate sides of the window.
- [x] A project file browser sidebar that can be opened on left or right side for the user to quickly open more files that are within the projects directory. This will require a new option in the file menu to open a project folder. Will need the ability to hide and reopen the sidebar without having to reselect the folder each time you open the sidebar. Cannot overlap an open function list or variable list sidebar. Should remember recent project folders like how we remember recently opened files in the file browser popup so the user can quickly select and reopen a project folder.
- [x] Add an edit menu option to the top bar between file and tools. It should have options for undo, redo, cut, copy, paste, select all.
- [x] Make side panels re-sizable with a keyboard shortcut when in focus. Also add a keyboard shortcut to close them when they are in focus.
- [x] Add BASIC and Assembly as a supported programming language so projects in my ~/Documents/Programming/C64 can be opened and highlighted, commented, etc.
- [x] Implement a compatibility mode for the Idun cartridge’s VT-100 80-column terminal for the C64.
  Design: `docs/superpowers/specs/2026-11-28-idun-compat-design.md`.
  Plan: `docs/superpowers/plans/2026-11-28-idun-compat.md`.
  The editor runs on the cartridge's Pi and the C64 is only the screen and keyboard. This targets the C64 software 80-column mode. The C128 VDC is out of this pass.

  Measured on the live cartridge (192.168.100.39, ssh `idun`, image default password) on 28 Nov 2026:
  - Raspberry Pi Zero 2 W, Alpine Linux 3.24.4, aarch64, musl. 415 MB RAM. `gcompat` is installed and is not the build target. Rust on the Pi is `stable-aarch64-unknown-linux-musl` (rustc 1.100.1). Cross-compile on the workstation. Do not build on the Zero 2.
  - The open Commodore session was `pts/2`: `TERM=vt100`, `LANG=C`, `LC_ALL=C`, 80 columns by 24 rows. `idunio` sets `TERM=vt100`. An SSH login from a PC does not. The `[vdc]` value of 27 lines in `idunrc.toml` is the C128 setting.
  - A cyan window bar (`bash`, free memory, clock) sits above those 24 rows. The editor cannot draw in it.
  - The shell has `ixon` and `isig` on, so Ctrl+S and Ctrl+C are eaten at the prompt. Crossterm raw mode clears both, so they reach the editor once it is running.
  - `ls` color works: green text, blue directory names, black background. The built-in themes are RGB and this terminal ignores truecolor, so the mode needs ANSI foreground colors. `~` draws as a block on `CHRSET-STANDARD`. `^` is the unshifted `↑` key (the one next to RESTORE) and draws correctly. `{ } [ ] | \ _` and backtick survived a typed echo.

  Confirmed from `cbm/cmd/tty.asm` and `cbm/sys/acecon.asm` in `$HOME/C64 and Amiga/C64U/Idun Project/idun-cartridge`:
  - Cursor keys arrive as lowercase `ESC [ a/b/c/d`. Crossterm 0.29 only accepts uppercase and drops the lowercase sequence. The mode needs its own key reader.
  - Shift+cursor is the other arrow direction. There is no Alt, no Ctrl+Shift, and no Ctrl+/. F1–F8 never reach Linux. Commodore+key is consumed by the terminal (`C=+Q` quits it, `C=+Z` pauses output). `←` is Esc. DEL is byte `0x08`. HOME is byte `0x7F`. STOP is Ctrl+C. Ctrl+I is Tab. Shift+CLR blanks the screen and sends nothing.
  - Mouse, bracketed paste, and the alternate screen are ignored. Bytes above 127 are drawn as PETSCII graphics. The VT100 line-drawing charset is a no-op. Borders have to be `+ - |`.

  Hardware:
  - C64 Ultimate: 192.168.100.193
  - Idun cartridge: 192.168.100.39
  - Cartridge source: `$HOME/C64 and Amiga/C64U/Idun Project/idun-cartridge`
- [x] Implement a stripped down version of the theming system for the Idun compatible mode. Choose colors for text, comments, variables and functions from the available C64 color pallet.
  Design: `docs/superpowers/specs/2026-11-29-idun-colors-design.md`.
  Plan: `docs/superpowers/plans/2026-11-29-idun-colors.md`.
  The Colors screen also covers keyword, type, string, number, spelling, line number, scrollbar, status, menu, selection, and chrome, and it can reset to the builtin palette.
- [x] Add the ability to disable / toggle the syntax highlighting on and off.
  Design: `docs/superpowers/specs/2026-12-01-syntax-highlighting-toggle-design.md`.
  Plan: `docs/superpowers/plans/2026-12-01-syntax-highlighting-toggle.md`.
- [x] Add a goto line function in the style of our find and replace bottom bar.
  Design: `docs/superpowers/specs/2026-12-02-goto-line-design.md`.
  Plan: `docs/superpowers/plans/2026-12-02-goto-line.md`.
- [x] Tools when editing BASIC files for the C64. 
  - Only appear in tools menu when a .bas file is open.
  - Line Renumbering tool, default renumber step of 10, asks the user what step they want before renumbering.
  - A tool to convert the .bas files open in the program into runnable .prg files for the C64. Needs to work with either numbered lines or written with labels in the way the VS64 extension for vs code works with labels. Examples for label lines are the diceroll program in `$HOME/Documents/Programming/C64/dice-roll` and for file conversion the programs in `$HOME/Documents/Programming/C64/whisper64-extended` 
  - Conversion tool should be runnable from within the program or just from the command line without opening the full program.
- [x] Add an Arm build for standard Raspberry Pi devices and the Idun cartridge build to the package.sh script.
- [x] Make the undo function work more like a proper text and code editor instead of how it currently undoes typed words 1 letter at a time. Currently it feels quicker to just highlight a whole word or multiple words and delete them than it is to use the ctrl+z for undo to try to go back and undo a mistake.
- [x] Design a way to update the installed program to a new release from github. Popup when the program starts and tell the user a new version is available and ask if they want to update.
- [x] Project browser sidebar to allow creation and deletion of folders and moving or copying existing files.
