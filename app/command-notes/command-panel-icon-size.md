<!-- SPDX-License-Identifier: MIT -->
# Command panel icon size (mitcad#7665)

Preferences › Appearance › Size and font, under Text size and Icon size: the
icons of a command's panel at a size of their own, so that they can be made
larger without the toolbar. An addition to
[Text size, Icon size and Font](../COMMANDS-3.md#text-size-icon-size-and-font-mitcad1556).

- **The row:** **Same as Icon size** (`preferencesPanelIconSame`, checked by
  default) and a slider with its value (`preferencesPanelIconSize`), 80% to
  200% in steps of 5%. While the box is checked the slider is disabled and
  stands at Icon size.
- **Kept** as `appearance/commandPanelIconSize` (the percent); no key, or a
  value off the steps, is none chosen (`kPanelIconSizeUnset`), as in settings
  from before it. A size chosen stays when Icon size changes, also where the
  two are equal.
- **When it applies:** at the next start (`applyTextAndIconSize`), with the
  question whether to restart (`StartupPreference::PanelIconSize`, logged
  `command panel icon size`). Restore Defaults and checking the box remove the
  key. It goes with Export Settings and the settings' sync, and an
  organization's profile can lock it, as Icon size.
- **What it covers:** it takes Icon size's place in a command's panel, on top
  of Interface size: the command's symbol (24), the rows of icon choices and
  Flip (20), named tiles (24), the buttons beside a row (16), the title row's
  buttons, and what Qt's style sizes there (a value field's fx, step buttons
  and mark, a drop-down's icons, Add's plus). The options' form of Place
  Component and Edit Options follows too. Color swatches (a selection
  button's, a material's), pictures of materials and parts, and the card's own
  collapse and close buttons keep Icon size, and so do the Sketch Palette and
  the selection card, which are no command's panel.
- **In the code:** `panelIconSize(px)` and `panelRoomSize(px)`
  (`framework/UiSizes.hpp`) in the panel's own code; `iconSizeIn(widget, px)`
  (`framework/PanelIcons.hpp`) in a part that is also used elsewhere, which
  asks the nearest mark (`markPanelIcons`) above the widget; `IconSizeStyle`
  asks the same for the icon metrics. New code in a command's panel uses these,
  not `uiIconSize`.
- **Layout:** a button grows with its icon. A row of icons that does not fit
  beside its label goes under it and wraps (`IconFlowLayout`); the panel's
  least width and the width it was dragged to stay. The command's name wraps
  beside a symbol at a size of its own rather than being cut.
- **The AppKit form** (not built at present) keeps its own points while no
  size is chosen, and multiplies them by the size chosen; its rows of icons
  then go on to more lines, as many to a line as the narrowest card holds.
- **Logs:** `Text and icon size: …, Command panel icon size 150%` at the start
  while one is chosen; `Preferences: command panel icon size 200% (at the next
  start)` (or `the Icon size`).
- **Test step:** `expect-text-icon-size <text%> <icon%> <family|system>
  [<panel%>]` also checks the shown panel's icons at `<panel%>` (without it at
  Icon size, none chosen): each button at least as large as its icon, whole
  across the panel, over no other, and no sideways scrolling; it logs `Command
  panel icons: 150%, symbol 36, 10 choices, icons 30`.
- **Tests:** `tools/ui-command-panel-icon-size-test.sh` (Floating; Docked in
  its `-docked` twin), `app.ui-windows-command-panel-icon-size` and
  `app.ui-macos-command-panel-icon-size`, on the shared steps
  `tools/ui-scripts/command-panel-icon-size.mitcad-ui`: Joint's seven Types and
  Play and Extrude's Extent 2 clicked at 150% in a wide panel and at 200% in
  the narrowest with larger text, light and dark, the size kept over a change
  of Icon size and a restart, and taken back. `app.unit`: `ui_sizes.cpp`,
  `icon_size_style.cpp`, `startup_preferences.cpp`.
