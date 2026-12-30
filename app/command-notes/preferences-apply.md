<!-- SPDX-License-Identifier: MIT -->
# Apply in Preferences (mitcad#7750)

MitCad Cloud feedback report 2681: see what a setting does without leaving
Preferences. The dialog of Windows and Linux has **Apply**
(`preferencesApply`) in the button row of **OK** and **Cancel**, in the
platform's order; OK stays the default button. The Settings window on macOS
saves each change as it is made and has none of the three.

- **One save** (`ViewController::showPreferences`): the dialog's
  `QDialog::accepted`. Each page's handler is connected to it, the shared
  commit last. OK accepts the dialog; Apply emits the signal with the dialog
  left open. A new setting connected to it, as the others are, is in both.
- **A handler may run several times** while the dialog is open: it saves only
  what differs from what is saved, and a previewed setting's saved value
  (`m_settings`, or the setting's own `saved…()`) is what Cancel puts back.
  So Cancel, Escape and the window's close go back to the last Apply, or to
  the values Preferences opened with.
- **Before the save**, for both (`readyToSave`): the question of a sync that
  is checked but not turned on (`syncNotTurnedOn` in
  [COMMANDS.md](../COMMANDS.md)), then the value typed in the field with the
  keyboard. The keyboard stays in that field.
- **Settings read at a start**: Apply asks nothing. Once the dialog has
  closed, also by Cancel, one question names what waits
  (`startupRestartWanted` from the values Preferences opened with to the
  saved ones, `askStartupRestart`); a change applied back asks nothing.
- **Logs** `Preferences applied` after the pages' own lines.
- **Tests**: `tools/ui-preferences-apply-test.sh` and
  `app.ui-windows-preferences-apply`
  (`tools/ui-scripts/preferences-apply.mitcad-ui`, both layouts, Text size
  130 % on a 1366 x 768 screen); the sync question and a locked setting in
  `tools/ui-settings-sync-test.sh`
  (`tools/ui-scripts/settings-sync-second.mitcad-ui`).
