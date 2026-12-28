<!-- SPDX-License-Identifier: MIT -->
# Naming a feature in its panel (mitcad#6699)

GitHub mitcad/Mitcad#1925. The title row of a command's panel has an
editable field with the feature's name after the command's name, and the
title row of the Sketch Palette and the 3D Sketch Palette one with the
sketch's.

- **What it shows** (`FeatureName`, `app/framework/FeatureName.hpp`): for a
  new feature the name it would get (the `default_feature_name` query, asked
  again only when what decides the name changes: a joint's Type, a curve's
  picks, the library rules that Sheet Rules starts from); for an edit or an
  open sketch the name it has. Emptied, it gives
  the default name, which stands there as the placeholder. The tooltip says
  that name; while it is not known (a Projected Curve before its picks) it
  is a text of its own, not one with a translated piece in the name's place
  (`FeatureNameField::tooltipOf`).
- **When it applies**: with OK (also Shift + click on OK, for the feature
  just made) and Finish Sketch, in the same undo step; Cancel and Cancel
  Sketch drop it. `add_feature` and `edit_feature` carry it as `name`. A
  command that runs commands of its own, an edit made by such a command and
  a sketch are renamed by `rename_feature`, merged into their step
  (`CommandSession::giveName`, `MainWindow::giveSketchName`).
- **Which panels** (`CommandSession::namesFeature`): every panel that adds
  one feature by its definition, every edit of a feature, and the commands
  of their own that say what they make (`CommandDef::makesFeature`, while
  `makesOneFeature` holds): Flat Pack, Form, Mesh Section with one section,
  Reconstruct Mesh and Insert SVG into a new sketch. No field in a panel
  that makes no feature (Measure, the inspections). While the inputs make
  several (Points from Coordinates with more than one row), the field stays
  in its place, empty and disabled (`FeatureName::several`): the rows under
  it do not move, and a name typed before is back with one feature. A new
  command with `modelCommand` or `sketchCommand` that makes one feature sets
  `makesFeature`; one whose default name depends on an input sets
  `nameQuery`.
- **The field** (`FeatureNameField`): Tab goes from the title row's settings
  button to it and on to the first input. In a panel, Enter is OK and Esc
  Cancel; in a sketch, Enter keeps the text and Esc puts back the one before,
  and both give the view the keyboard. A sketch that opens leaves the
  keyboard with the view. Esc in the view does not leave a sketch with a
  name typed; Undo there takes the typed name back first.
- **The keyboard**: the field gets it by a click or Tab only. Qt gives the
  keyboard by itself, when the widget that has it is hidden (the rows made
  again after Add Point, a closed drop-down), to the next widget that Tab
  reaches; the field is one only while a press of Tab is handled.
- **Its place** (`TitleRowField`): beside the title while the row has room to
  read `Extrude10`, else on a line of its own under the row (a narrow panel,
  a long command name, a larger text). It asks for no width, so the panel
  stays as wide as it was. The room is counted beside the panel's vertical
  scroll bar whether it is shown or not, so that the field does not change
  its line, and move the rows, when the bar comes or goes.
- **Native macOS form**: the same field in `NativeForms.mm`
  (`AppKitCommandForm::setFeatureName`).
- **No field**: the palette of a drawing's sketch and of a block edited in a
  sketch of its own.

The Sketch Palette logs its rows' places once a sketch has opened, and again
when a later pass of its layout moves them (`SketchPalette::checkRowPlaces`).

Log for the UI tests: `Panel Extrude name: Extrude3`, `Panel Extrude name at
x,y`, `Extrude: named Main block in its panel`; `Palette sketch name:
Sketch1`, `Palette paletteSketchName at x,y`, `Sketch named Base lines in its
palette` (`3D Sketch Palette sketch name: …`, `3D Sketch Palette sketch3dName
at x,y`).

- **Tests:** `tools/ui-feature-name-in-panel-test.sh`,
  `app.ui-windows-feature-name-in-panel` and
  `app.ui-macos-feature-name-in-panel`
  (`tools/ui-scripts/feature-name-in-panel.mitcad-ui`);
  `featureNameFieldTests` (app.unit); `panel_names_6699_tests`
  (`core/model-tests/api`).
