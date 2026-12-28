<!-- SPDX-License-Identifier: MIT -->
# Contour Flange's Measured, Lines and Position (mitcad#7307)

**Contour Flange** (`sheet.contour_flange`, `commands/SheetCommands.cpp`
`sheetContourFlangeCommand`; GitHub mitcad/Mitcad#1996; the model's `length`,
`lines` and `position`,
[Contour Flange by Tangent Length](../../core/model-api/src/reference/sheet-metal.md#contour-flange-by-tangent-length)).
The rest of the panel is in [Contour Flange](../COMMANDS-3.md#contour-flange).

- *Measured* (`length_mode`, Flange's label): *Virtual Sharp*, the default,
  or *Tangent Length*. Shown with and without an edge. It is not remembered:
  a new contour flange starts at Virtual Sharp.
- *Lines* (`lines`, *Add Line*): a row per line of the section with a
  *Measured* of its own (`lines.<n>.line`, `lines.<n>.length_mode`, Tangent
  Length in a new row). A row without a line waits for its pick and is left
  out of the definition. A line that is not in the Section and one listed
  twice are refused at the row (`addSectionLengths`).
- *Position* (`position`), on an edge only: *Section Start*, the default (no
  `position` in the definition), then Flange's positions.
- `load` fills all three (`loadSectionLengths`), so an edit switches the
  reading of a feature made before.
- **The straights in the view.** Under Tangent Length each line's finished
  straight is a dimension on the preview (`sectionStraights`, from the
  report's `flange_sizes.lines`). They are what the feature came out with and
  are changed in the sketch, so they are drawn without a knob or a head and
  take no click: `PreviewMarker::measuredTo` (`framework/Command.hpp`), which
  any command's `previewMarkers` may give. `ManipulatorOverlay` draws the
  line between two short bars and the distance in a box, kept off the other
  value boxes and the panels over the view; a click on the box goes to what
  is under it.
- Logged: `Preview dimension Contour Flange line 1: 40 mm from x,y,z to
  x,y,z at x,y`; after the add's line `, measured tangent`, `, 1 own line(s)`
  and `, position inside`, each only when not the default.
- Tests: `tools/ui-sheet-contour-tangent-test.sh` (Floating and Docked).
