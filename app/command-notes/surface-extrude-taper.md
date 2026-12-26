<!-- SPDX-License-Identifier: MIT -->
# Surface Extrude's Taper Angle (mitcad#6980)

`surface.extrude` (GitHub mitcad/Mitcad#1960; the model's [Tapers of curves'
walls](../../core/model-api/src/reference/sweeps-surfaces.md#tapers-of-curves-walls)),
in `app/commands/SurfaceCommands.cpp` (`surfaceExtrudeCommand`,
`sheetTaperInput`, `sheetSide`).

- **Taper Angle** (`taper`) follows Distance and **Taper Angle 2** (`taper2`)
  Distance 2; Taper Angle 2 shows with Two Sides. Both start at 0 deg and
  take what Profiles takes: profiles, sketch curves, edges of a body and a
  curve feature's curve. Symmetric leans both sides by Taper Angle.
- **The side**: positive widens profiles and closed curves, and leans an open
  curve's wall to the curve's left as it was drawn; the tooltip says so. Flip
  does not change the side.
- **Written** as the solid Extrude's: `taper` in the extent, or in `side1` and
  `side2`; a taper of 0 is left out, so an untapered extrusion is stored as
  before.
- **Editing**: tapered surface extrusions open in the panel (before, `canEdit`
  refused them). Up to an object, a start object and a symmetric full length
  still open in no panel.
- **The preview** is the feature's own, with the walls leaning; a wall that
  folds and walls that cross are refused there in words.

Tests: `tools/ui-surface-extrude-taper-test.sh` (Linux) and
`app.ui-windows-surface-extrude-taper` (Windows), both with
`tools/ui-scripts/surface-extrude-taper.mitcad-ui`.
