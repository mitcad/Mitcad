<!-- SPDX-License-Identifier: MIT -->
# Settings over a full-screen design on macOS (mitcad#7289)

GitHub mitcad/Mitcad#2014: Settings opened from a design in the system's full
screen got a Space of its own, and the system switched to it. Qt gives each
`Qt::Window` a full screen of its own
(`NSWindowCollectionBehaviorFullScreenPrimary`); its widget parent changes
nothing there.

- **Over the design:** while the design's window is in full screen, Settings
  is its auxiliary window (`FullScreenAuxiliary`, `MoveToActiveSpace`) and a
  child window above it. It stays modeless: changes apply at once and the
  design stays in use behind it. Every way to `ViewController::showPreferences`
  does the same: MitCad › Settings…, ⌘, (`tools.preferences`), the page
  commands, the command search and the settings buttons.
- **`SettingsFullScreen`** (`app/framework/SettingsFullScreen`) decides when;
  `SettingsWindow` calls it as it is shown and hidden, and the AppKit part is in
  `app/platform/macos/MacChrome.mm` (`inSystemFullScreen`, `shownTogether`,
  `setFullScreenAuxiliary`, `attachAbove`, `detachFromParent`). Only Settings
  uses it; other dialogs are as before.
- **Open already:** Settings opened before the design entered full screen
  stays on the desktop until it is asked for. Then it is hidden and shown
  again over the design, with its page, control and focus; from another
  screen it comes to the middle of the design's.
- **On the way in or out:** asked for during the animation in, it is attached
  at its end. On the way out it is let go first, so that it is not moved
  along with the design's window, and at the end it is an ordinary window
  again, with the collection behavior it had.
- **The design in another window:** the design's window is looked up each
  time. When its tab moves, an attached Settings follows it.
- **Closing** (⌘W) lets it go before it is hidden and gives the keyboard to
  the design under it.
- **Logs** `Settings: over the full-screen design` and `Settings: an ordinary
  window again`.
- **Tests:** app.unit's `settingsFullScreenTests` (every platform, a system of
  the test's own); `app.ui-macos-settings-full-screen`
  (`tools/ui-macos-settings-full-screen-test.sh`, both layouts) on the real
  Spaces, with the driver's steps `system-menu`, `watch-active-space` and
  `expect-settings-placed`.
