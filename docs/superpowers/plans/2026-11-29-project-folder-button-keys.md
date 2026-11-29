# Open Project Folder Button Keys Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** While a footer button in the Open Project Folder popup is focused, the arrow keys move among those buttons in both the normal terminal and Idun mode.

**Architecture:** `PickerState.button` is already the focus index, and `project_folder::render` already highlights it. `App::project_picker_key` treats Up/Down as list movement and Browse Left as "parent directory" with no check of that index. Gate the arrow keys on `button < footer_labels(mode).len()` and wrap inside the current mode's labels, the same way `dictionary_cycle_button` wraps its three buttons. Leave the list-focused keys and the existing Tab cycle alone.

**Tech Stack:** Rust 2021, crossterm 0.29 `KeyCode`, existing `App::project_picker_key`. No new crate.

## Global Constraints

- No new dependency.
- Keyboard and mouse stay peers. Mouse hover and click already set and activate `state.button`. This change is the keyboard path.
- Idun has no mouse. Its cursor keys arrive as `KeyCode::Up`, `Down`, `Left`, and `Right`. The same `project_picker_key` arms serve both modes. Do not add an `if self.idun` branch.
- Footer order stays what `footer_labels` returns. Recent: `[ Browse ]`, `[ Clear ]`, `[ Cancel ]` (3). Browse: `[ Up ]`, `[ Use folder ]`, `[ Hidden ]`, `[ Recent ]`, `[ Cancel ]` (5).
- `FOCUS_LIST` is `8`. A focused button is `state.button < footer_labels(mode).len()`, which is the check `render` already uses.
- Enter still activates the focused button through `project_picker_activate_button`. Arrow keys do not activate.
- While the list is focused, Up, Down, `j`, and `k` still move the row. In Browse, Left, Backspace, `h`, and `-` still go to the parent directory.
- Tab still walks list → button 0 → … → last button → list. Do not change that arm.
- The file browser keeps its own keys. Its Right key activates. Do not copy that into the project picker.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` pass.
- Check off `docs/Todo-List.md` line 13 in the same change.

## Root Cause

`App::project_picker_key` (`src/app.rs`, the function that starts with `pub fn project_picker_key`) does this today:

- `Up`, `Down`, `j`, and `k` always call `project_picker_move`. That changes `selected` and leaves `button` alone. The row highlight is drawn only when `button == FOCUS_LIST`, so those keys move an invisible row while a button is highlighted.
- `Tab` already steps `button` through the footer and back to the list.
- `BackTab` falls through to `_ => {}`.
- `Left` is grouped with Backspace, `h`, and `-`, and only in Browse, where it calls `project_picker_up`. Recent mode ignores `Left`.
- `Right` falls through to `_ => {}`.

Dictionary (`handle_dictionary_list_key`) and spelling (`handle_spelling_key`) already do the other thing: when the footer has focus, Left and Up select the previous button, Right and Down select the next, and the index wraps with `rem_euclid`. Confirm, reload, and the file dialog do the same along the button row. The project picker stores the same kind of index and never consults it for arrows.

Paint and hit-testing need no change. `ButtonRow::select` and `idun_button_line` already follow `state.button`.

---

### Task 1: Arrow keys move the focused footer button

**Files:**
- Modify: `src/app.rs` (`project_picker_key`, around the key match; tests beside `project_picker_clear_empties_recents_and_stays_open`)
- Modify: `AGENTS.md` (the project-browser sentence in section 1, and the Open Project Folder manual-checklist item in section 7)
- Modify: `docs/Todo-List.md` (line 13, mark the item done)

**Interfaces:**
- Consumes: `project_folder::footer_labels(PickerMode) -> &'static [&'static str]`, `project_folder::FOCUS_LIST: usize` (`8`), `PickerState.button`, `App::project_picker_key(&mut self, KeyCode)`, `App.idun: bool`
- Produces: no new type. `project_picker_key` gains the behavior below.

Button-focused keys (`state.button < footer_labels(mode).len()`):

| Key | Result |
| --- | --- |
| Left, Up, `k` | Previous button. Index 0 wraps to the last label. |
| Right, Down, `j` | Next button. The last label wraps to 0. |
| BackTab | Reverse of today's Tab cycle: button 0 returns to `FOCUS_LIST`, and `FOCUS_LIST` lands on the last button. |
| Tab, Enter, Esc, Delete | Unchanged. |

List-focused keys stay as they are, including Browse Left going to the parent. `h`, `-`, and Backspace in Browse still go to the parent even when a button is focused. They are the parent-directory chords, not cursor keys.

- [ ] **Step 1: Write the failing tests**

Add these two tests in `src/app.rs` inside the existing `#[cfg(test)]` module, next to `project_picker_clear_empties_recents_and_stays_open`. `project_dir` is already defined in that module.

```rust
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
        assert_eq!(
            app.project_picker.as_ref().unwrap().button,
            FOCUS_LIST
        );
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
        assert_eq!(
            app.project_picker.as_ref().unwrap().button,
            FOCUS_LIST
        );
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
        assert_eq!(
            app.project_picker.as_ref().unwrap().button,
            FOCUS_LIST
        );
        let cwd = app.project_picker.as_ref().unwrap().cwd.clone();
        app.project_picker_key(KeyCode::Left);
        assert_eq!(
            app.project_picker.as_ref().unwrap().cwd,
            cwd.parent().unwrap()
        );
        assert_eq!(
            app.project_picker.as_ref().unwrap().button,
            FOCUS_LIST
        );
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
```

- [ ] **Step 2: Run the tests to verify they fail**

On this machine the system `cargo` proxy is broken. Use the rustup binary:

`cargo test` takes one name filter. Run the two new tests separately:

```bash
CARGO="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo"
"$CARGO" test --bin rust-edit arrows_move_recent -- --test-threads=8
"$CARGO" test --bin rust-edit browse_button_arrows -- --test-threads=8
```

Expected: both FAIL. Recent Right leaves `button` at 0, so the first `assert_eq!(state.button, 1)` fails. Browse Left from button 0 still changes `cwd`, so `assert_eq!(state.cwd, parked)` fails.

- [ ] **Step 3: Teach `project_picker_key` to move a focused button**

Replace `project_picker_key` with this body. The Tab arm, Enter arm, Delete/Backspace Recent arm, and Esc arm are the current ones. The new pieces are the `on_button` block and the `BackTab` arm. Left stays in the Browse parent arm so it still runs when the list is focused; the `on_button` block returns first when a button is focused.

```rust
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
```

`on_list` is captured before the match, as it is today, so Enter still sees the focus from before the key. `row_hover = None` on Tab is new and keeps a mouse row highlight from sitting beside the keyboard button.

- [ ] **Step 4: Run the tests to verify they pass**

```bash
CARGO="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo"
"$CARGO" test --bin rust-edit project_picker -- --test-threads=8
```

Expected: PASS, including the two new tests and the existing `project_picker_browse_steps_into_dirs_and_use_folder_confirms`, `project_picker_clear_empties_recents_and_stays_open`, `project_picker_enter_opens_and_delete_removes_one_recent`, and `project_picker_escape_keeps_the_current_root`.

- [ ] **Step 5: Record the contract and check off the bug**

In `AGENTS.md` section 1, in the side-panel bullet, replace:

```text
persists up to 10 folders in `recent_projects`. It does not restore itself after quit.
```

with:

```text
persists up to 10 folders in `recent_projects`. In the Open Project Folder popup, Tab and Shift+Tab move between the list and that mode's footer buttons. While a footer button is focused, Left, Right, Up, and Down move among those buttons and wrap; Enter runs the focused button. While the list is focused, Up and Down move the row, and in Browse, Left, Backspace, `h`, and `-` go to the parent directory. It does not restore itself after quit.
```

In `AGENTS.md` section 7, replace the Open Project Folder checklist item with:

```text
- [ ] File → Open Project Folder lists recent folders and Browse. Tab and Shift+Tab move between the list and the footer. While a footer button is focused, the arrow keys move among Browse, Clear, and Cancel, or among Up, Use folder, Hidden, Recent, and Cancel, and Enter runs the highlighted one. Up and Down still move the folder list while the list is focused. Choosing a folder opens a 36-column tree on the left. Enter or a click expands a folder or opens a file. `x` hides the tree and Project Browser shows it again without asking. Left/Right moves it. On 80 columns the other side closes. A wider window can keep a symbol list on the other side. Quitting does not reopen the tree. Recent folders are still in the picker.
```

In `docs/Todo-List.md`, change line 13 from `- [ ]` to `- [x]`.

- [ ] **Step 6: Format, clippy, and commit**

```bash
CARGO="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo"
"$CARGO" fmt
"$CARGO" clippy --all-targets -- -D warnings
"$CARGO" test --bin rust-edit project_picker -- --test-threads=8
```

Expected: fmt prints nothing, clippy exits 0, the project-picker tests pass.

```bash
git add src/app.rs AGENTS.md docs/Todo-List.md docs/superpowers/plans/2026-11-29-project-folder-button-keys.md
git commit -m "$(cat <<'EOF'
fix(project): move Open Project Folder buttons with the arrow keys

The footer already tracked the focused button for Tab and the mouse.
Arrow keys ignored that index, so a highlighted Browse, Clear, Up,
Use folder, Hidden, Recent, or Cancel button could not be reached
from the one beside it.

EOF
)"
```

Manual check, in a normal terminal and with `rust-edit --idun` if a VT100 is handy: File → Open Project Folder, Tab onto Browse, then Left/Right/Up/Down across Browse, Clear, and Cancel. Enter on Browse, Tab onto Up, and the same arrows across Up, Use folder, Hidden, Recent, and Cancel. Left while the list is highlighted still goes to the parent directory. Enter still runs the highlighted button.
