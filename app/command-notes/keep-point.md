<!-- SPDX-License-Identifier: MIT -->
# Keep Point of a curve in several runs (mitcad#6788)

GitHub mitcad/Mitcad#1950: an Intersection Curve or a Projected Curve whose
crossing comes in several separate runs (a tube through a tube) keeps every
run ([Curves in several runs](../../core/model-api/src/reference/sketch-3d.md#curves-in-several-runs)).
Both panels have **Keep Point** (`keep`, the last row, optional), which keeps
only the run nearest a point, so that it can be a path.

- **The pick**: a click on a face, an edge, a vertex, a sketch curve or
  point, or a construction point, kept as the place it hit
  (`fixedPointItem`, as a CAM Contour's Tab Positions), in the coordinates of
  the curve's component (`keepPointItem` in `commands/SweepCommands.cpp`: a
  click on a body of that component is there already, any other goes through
  the design). A second click replaces it. The empty row reads *Every run*.
  An item without a place (picked in the Browser) is an Error: `Click in the
  view near the run to keep.`
- **`build`** writes `"keep": [x, y, z]`; an empty row writes nothing.
  Editing loads the point back into the row, so clearing the row brings
  every run back.
- **The preview** draws every run (logged `Preview curve: N point(s) in 2
  curves from …`), or the one kept (`N point(s) from …`).
- **Log:** `, the run at the keep point` at the end of `Added intersection
  curve …` and `Added projected curve …`.
- **Tests:** ui-curve-keep-point (Linux,
  `tools/ui-scripts/curve-keep-point.mitcad-ui`): a plane's section of two
  boxes opened from the timeline, both loops previewed, the second box
  clicked, its loop only, OK, opened again with the point.
