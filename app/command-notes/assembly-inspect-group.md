<!-- SPDX-License-Identifier: MIT -->
# The Assembly tab's Inspect group (mitcad#7585)

The Assembly tab's groups are Assemble, Inspect, Insert and Select
(`app/resources/layout/default.json`). Inspect has the commands that check an
assembly, in four sections:

| Commands | |
|---|---|
| Measure, Interference, Motion Study…, Minimum Distance, Tolerance Stack, Manufacturing Check | Measure and Motion Study are buttons |
| Section Analysis | |
| Physical Properties, Center of Mass | |
| Add Comment | |

- **The homes.** The commands are the ones of Solid › Inspect, each entry a
  `"repeat"`: the same definitions, keys and last used values, and their home
  stays Solid › Inspect. Motion Study's home is Assembly › Inspect.
- **Motion Study** (`assemble.motion_study`; the id, the panel, the browser's
  folder and the help page are as they were) left the Assemble group of both
  tabs. Solid › Inspect has it too, a `"repeat"` after Interference without a
  button. The command search finds it with the same words; its place line is
  *Assembly › Inspect, Solid › Inspect*. It is an action without
  `offeredFor`, so no context menu of the view or the browser took it from
  its group, before or now. Animate Joint, Drive Joint, Contact Set and
  Motion Link stay in Assemble: they build or move the assembly.
- **The buttons and the width.** The tab fits a 1024 px wide window with the
  labels under the icons in every language. With Interference or Section
  Analysis as a button most languages do not fit, so the two are in the menu.
  Ten languages were a little too wide with two buttons as well and got
  shorter labels of the tab's buttons (context `RibbonLabel`). Motion Study
  has the short label *Motion Study*, translated by the word for a study or
  for motion where the name is long; no other button of the tab reads the
  same.

**A saved layout** (`CommandLayoutStore::load`, a layer of `version` below 5,
once; the layer is then saved as 5):

- `LayoutUserLayer::moveCommandToGroup` gives the user's changes of Motion
  Study in `ASSEMBLY/ASSEMBLE` and `SOLID/ASSEMBLE` to the same tab's Inspect
  group: a button or a pin goes with it, and a hidden Motion Study stays
  hidden. Logged `Layout: the user's changes of assemble.motion_study in
  ASSEMBLY/ASSEMBLE applied to ASSEMBLY/INSPECT`.
- `LayoutUserLayer::keepGroupOrder` keeps the order the user gave the Assembly
  tab's groups, with Inspect in its default place. Logged `Layout: the user's
  order of ASSEMBLY's groups kept with INSPECT`.

The group is hidden, shown, moved and reset like any other: Customize
Toolbar…'s **Show Inspect group** (`customizeGroup_ASSEMBLY/INSPECT`), Move
Group Left and Right, Reset This Group and Reset Toolbar.

**Logs.** `Ribbon groups of ASSEMBLY: ASSEMBLE, INSPECT, INSERT, SELECT`,
`Ribbon group ASSEMBLY/INSPECT buttons: inspect.measure,
assemble.motion_study`.

**Tests.** `app.unit`: `command_layout.cpp` (the shipped groups, the places
and homes, the saved layouts), `command_search_places.cpp` (the place line),
`ribbon_label_fit.cpp` (the tab's width and Motion Study's label in every
language). The shared script `tools/ui-scripts/assembly-inspect.mitcad-ui`
(Linux `tools/ui-assembly-inspect-test.sh`, Windows
`app.ui-windows-assembly-inspect`, macOS `app.ui-macos-assembly-inspect`):
both layouts in a 1024 px wide window, the commands from the buttons and the
menu, the group moved, hidden and reset. `tools/ui-motion-study-test.sh`,
`tools/ui-solid-menus-test.sh`, `tools/ui-windows-solid-menus-test.ps1` and
`tools/ui-scripts/toolbar-tabs.mitcad-ui` follow the move. Pictures:
`tools/ui-assembly-inspect-look-test.sh`.
