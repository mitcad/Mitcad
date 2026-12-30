<!-- SPDX-License-Identifier: MIT -->
# Keyboard Shortcuts beside the work, and the workspaces' keys (mitcad#7828)

GitHub mitcad/Mitcad#2076. The rows, the sets and the lists of the window are
in [Shortcut sets](shortcut-sets.md) and [Keyboard Shortcuts: sorted, grouped,
filtered](keyboard-shortcuts-lists.md).

**One modeless window for each design window**
(`MainWindow::editShortcuts`, `app/MainWindowShortcuts.cpp`). Tools › Keyboard
Shortcuts…, Change Keyboard Shortcut…, the overview's Change Shortcuts…, a
disabled key's Open Keyboard Shortcuts and Ctrl-click share it. Opened again
it is raised as it is, with its search, filters, set, row and edits; only an
entry that names a command or a conflict moves the row. It goes and comes
with its design's tab (`DesignWindows`).

- **Apply** (`shortcutApply`) checks and saves as OK does and leaves the
  window open; it is off with nothing to save. Showing another set counts as
  something to save, as OK puts it to use. **OK** saves and closes. **Cancel**
  and Esc drop what came after the last save.
- **Keys typed in the window** stay in it: the commands' actions are shortcuts
  of the main window (`Qt::WindowShortcut`). On macOS the system's menu bar
  asks first, so the window accepts `QEvent::ShortcutOverride` for keys
  without Command.
- **Another window's save** arrives by `CommandRegistry::shortcutsRefreshed`
  (also an import, a sync and a changed lock). `takeSavedChanges` merges per
  command and context: what is not edited here follows, an edit here stays.
  Both changed: Apply and OK ask which to keep, No by default. A window with
  no edits follows the set in use.
- **Closing the design** with unsaved edits asks Save, Discard or Cancel
  (`settleShortcutEdits`), before the design's own question. Save with a
  conflict keeps both windows open.

**Ctrl-click** (`framework/ShortcutClick`; Command-click on macOS). An
application event filter takes a press and release with Ctrl alone on a
command's tool button or menu row, for a command that is off too, closes the
menus and opens the window at the command. A split button's arrow, a submenu
and what is no command keep their click. The macOS menu bar sends no Qt
events: `mac::takeCommandMenuClick` reads the event its command came from.
`showCommand` keeps the context if the command is listed in it, else shows All
Contexts; it clears the search and Only conflicting shortcuts, shows All
Commands without saving that, and unfolds the headings.

**Switch to Design, Simulate, Make, Render and Drawing**
(`window.workspace_design`, `_simulate`, `_make`, `_render`, `_drawing`): no
default key, on no toolbar tab (`unplaced` in the layout file). They run
`Ribbon::setWorkspace`, the selector's own path; without a selector
`requestWorkspace` closes the drawing or ends Render, and
`Ribbon::showTabOfWorkspace` shows the workspace's last tab. They are off
where the selector is (`Ribbon::offersWorkspace`): in a sketch, on the Start
page and for a workspace whose tabs are all hidden. A workspace command never
shows a hidden tab.

**Fixed by its key from another workspace.** A command starts with its origin
(`CommandOrigin::Key` or `Other`): the registry's filter sees the action's
`QEvent::Shortcut`, and `ShortcutSequenceWait` triggers by `triggerByKey`.
A definition's `placeForKey` is asked first, before anything changes, and
gives the step that shows the command's place. Fixed's takes the study at that
moment (`simulationStudy`), and the step (`showStudyForKey`) makes it the
current one and shows its type's tab. So a drawing or Render that closes on
the way, or the tab Simulate showed last, cannot put another study in its
place. If its tab is hidden, Fixed starts for the same study where you are. If
the study cannot be the current one, Fixed does not start. With no study, or
one that takes no supports, Fixed is off and its key does nothing. No other
command has a `placeForKey`: where a command sits first on the toolbar says
nothing about where it belongs.

**Log lines.** `Keyboard Shortcuts raised`, `Keyboard Shortcuts applied, still
open`, `Keyboard Shortcuts changed in another window: 1 shown`, `Keyboard
Shortcuts changed elsewhere too: Extrude`, `Keyboard Shortcuts set renamed:
…`, `Keyboard Shortcuts: changes discarded with the window`, `Ctrl-click on
solid.extrude: Keyboard Shortcuts`, `Simulation study shown for a key: Modal1
(SIMULATE_MODAL)`, `Simulation study for a key: Modal1 (SIMULATE_MODAL is
hidden)`.

**Tests.** In app.unit `shortcut_dialog` (a command shown in the open window
under folded headings and filters), `shortcut_sets` (Apply and Cancel, another
window's changes, conflicts, locks) and `shortcut_click` (what a Ctrl-click
takes; the origin of a key). Through the real UI
`tools/ui-keyboard-shortcuts-open-test.sh`, its Docked pass,
`app.ui-macos-keyboard-shortcuts-open` and
`app.ui-windows-keyboard-shortcuts-open`, with the scripts
`tools/ui-scripts/keyboard-shortcuts-open.mitcad-ui` and, after a restart in
the other layout, `keyboard-shortcuts-keys.mitcad-ui`. The driver's step
`row-click <command id> [button] [modifiers]` clicks a menu row with the
pointer's own events, and `key` reaches an action as a key does.
