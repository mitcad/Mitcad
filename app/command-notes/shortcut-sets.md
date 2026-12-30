<!-- SPDX-License-Identifier: MIT -->
# Shortcut sets (mitcad#7316)

GitHub mitcad/Mitcad#2006. Keyboard Shortcuts has named sets of keys to
switch between: **MitCad Default**, always the built-in keys of this
version, and the user's own. The assignments, the conflict and sequence
rules, the reserved keys and the rows of the window are as they were
([Keyboard Shortcuts](../COMMANDS-3.md), *Key sequences*, *Disabled
shortcuts*).

**Where they are kept** (`framework/ShortcutSets`, Qt Core alone). The
settings' `shortcuts` groups go on holding the keys in use, by the same
names as before, and every reader of them is unchanged. The sets are one
more setting, `shortcutSets/state`, a JSON text:

```json
{"selected": "Travel",
 "active": {"shortcuts/view.fit": "F7"},
 "sets": [{"name": "Travel", "keys": {"shortcuts/view.fit": "F7"}},
          {"name": "Desk", "keys": {"shortcuts/view.fit": "", "shortcuts.sketch/tools.search": "F3"}}]}
```

A set's `keys` are the settings its keys would be: the changed commands
alone, an empty text for a cleared key. A command that is not there has its
default key, also a new default of a later version, and one whose default
gives way (`CommandDef::defaultKeyYields`) none while another key of that
set takes it. `selected` is empty for MitCad Default. One value, so that a
stop in between leaves no half of it. A set is told by its name, unique
without regard to case and spaces, "MitCad Default" included in English and
in the interface's language.

**Local.** `shortcutSets/` is in no group of a settings file
(`framework/SettingsTransfer`) and a computer's own in the catalog of
synced settings (`core/cloud/src/settings/catalogue.rs`). An older MitCad
ignores it and reads the keys in use.

**Keys from elsewhere** (`ShortcutSets::follow`). `active` is what the
`shortcuts` groups had when this MitCad last saw them. When they differ, at
the start (`createActions`), when the window opens, or after an import or a
sync (`CommandRegistry::reloadShortcuts(ShortcutsFrom)`), the keys there
stay in use and the set is found for them:

| The keys | The set in use |
|---|---|
| none changed | MitCad Default |
| those of a set there is | that set |
| from before the sets, or edited in the settings | a new one, Custom |
| from Import Settings | a new one, Imported |
| from settings sync | the set Synced when it is in use and was not changed here since the last sync, else a new one, Synced |

A taken name gets the next number (Custom 2). No other set is changed.

**The organization's locks** (`CommandRegistry::setShortcutLocks`,
`cloud/SettingLocks.hpp`). A command with a locked key keeps the keys the
settings have, with every set and in MitCad Default. Its rows read "F9
(locked)", say "Set by the organization's profile" as a tooltip and cannot
be recorded, cleared or reset. A set keeps its own key for the command
(`changedShortcuts`), which works again once the lock is gone.

**The window** (`framework/ShortcutDialog`). Above the conflicts' message
and the search: **Shortcut set** (`shortcutSetChooser`) and **Save As…**
(`shortcutSetSaveAs`), before the search in the Tab order; the search has
the focus when the window opens, as before. The window holds each set as
edited (`EditedSet`), read when it is first shown. Choosing a set shows its
keys, with the filters and the selected row kept; nothing works or is saved
before Apply or OK. The window is modeless and may be open in several design
windows at once ([the window beside the work](keyboard-shortcuts-open.md)).

- Save As… (`framework/ShortcutSetNameDialog`) copies the keys shown with
  the changes made to them, and shows the copy. The set it was made from
  keeps its own changes too. A blank or taken name says why under the field
  and Save is off.
- A key given, cleared or reset in MitCad Default asks for a name first,
  with the reason above the field, and goes into the copy. Cancel leaves
  the row as it was. The key the row has already asks nothing.
- Restore Defaults is the set's shown; off for MitCad Default, which has
  them.
- Apply and OK check the set shown, then each other one changed here
  (`shortcutConflicts`). The first with a conflict is shown with the row to
  change; for another set than the one shown the message starts "The
  shortcut set “Travel” has a conflict." Nothing is saved until none has.
  Then the changed sets, the one in use and its keys are saved
  (`CommandRegistry::setShortcutSets`), the actions have their keys
  (`refreshShortcuts`), and `MainWindow::shortcutsSaved` updates this
  window's menus and every other open window's keys and menus.

`CommandRegistry::setShortcut` and `setShortcuts` change the set in use, or
make Custom from MitCad Default.

**Log lines.** `Shortcut set in use: Synced` (keys from elsewhere taken),
`Keyboard Shortcuts set: Travel` (shown), `Shortcut set name: free`,
`taken` or `blank`, `Keyboard Shortcuts Save As cancelled`, `Keyboard
Shortcuts locked: view.fit` (a locked key asked for), `Keyboard Shortcuts
set in use: Travel` before `Keyboard Shortcuts saved` (OK) or `Keyboard
Shortcuts applied, still open` (Apply). The Keyboard and
Mouse Overview's search logs its rows when they are six or fewer:
`Shortcut overview found: Fit = F7`, or `none`.

**Tests.** The unit test `shortcut_sets` (names; keys from elsewhere; an
upgrade; a former command id; the window itself: switching between two sets
and MitCad Default with a cleared key and a sequence, read in the actions,
tooltips, hints and the overview after each OK and after a restart; canceled
edits; a change of MitCad Default; refused names; a conflict in a set not
shown; a default that gives way; locks), `settingsTests` of
`shortcut_sequences` (an exported file without the sets, a shortcuts-only
import, a sync), `settings_catalogue` (the sets are never synced), and
through the real UI `tools/ui-shortcut-sets-test.sh` and
`app.ui-macos-shortcut-sets`, with the
input scripts `tools/ui-scripts/shortcut-sets.mitcad-ui` (Floating) and
`tools/ui-scripts/shortcut-sets-restart.mitcad-ui` (Docked, after a
restart), both with the text at 150 % and the window at its smallest size.
