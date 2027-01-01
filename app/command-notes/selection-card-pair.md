<!-- SPDX-License-Identifier: MIT -->
# The selection card between two picks (mitcad#6968)

With no command open and exactly two items selected that Measure takes, the
selection card (Floating) and the info panel (Docked) show what lies between
them after the items' own blocks and before the totals (MitCad Cloud feedback
report 2527: a quick look at a distance without starting Measure).
`app/framework/SelectionPair.*` says which picks, the heading and the rows;
`MainWindow::updateIdleCard` asks the model.

- **Picks**: faces, edges (a surface body's single open edge too, not a whole
  opening), vertices, sketch curves and points, datum planes, axes and points.
  Three or more picks keep the totals only.
- **Rows**, named and written as Measure's panel does, in the design's unit
  and display of lengths: **Distance** between two parallel planes (with their
  **Minimum distance** where it is longer) and between two points, else
  **Minimum distance**; then **Angle**, **Axis distance** and **Center
  distance**, each where the `measure` query gives it. No Δx, Δy, Δz: the card
  stays compact.
- **Headings**: Between faces, edges, vertices, edge and vertex, face and
  edge, face and vertex, sketch curves, sketch points, sketch curve and point;
  *Between picks* for any other mix.
- **Two faces** keep their Between faces rows (`app/COMMANDS-3.md`), Maximum
  distance included, and add Angle and, for two round walls, Axis distance.
- **One `measure` query** with `a` and `b`, off the UI thread as the card's
  other reads (`cardRead`), kept until the selection or the design changes. The
  query takes sketch curves and points since this ticket
  (`core/model-api/src/reference/construction-measure.md`, "Selections by names
  and as entities"). Measure's panel still measures those on the shapes the
  view shows, so it shows no Angle between a sketch line and a face and no Axis
  distance of two sketch circles, which the card does.
- **No block** for a pair the query refuses, and for a face, edge or vertex of
  a sheet shown as its Flat Pattern, which Measure refuses too. While the
  answer is read the block keeps a line, *Measuring…* once the busy mark shows.
- **Logged**: `Idle card between: Between edges: Minimum distance: 30 mm,
  Angle: 0°` whenever it changes (`none` without a block), once nothing waits.
- **While a sketch is edited** (mitcad#8214, GitHub mitcad/Mitcad#2196) the
  palette is in the card's place, so the palette shows the pair: with no tool
  running and exactly two points of the edited sketch selected, one read-only
  **Distance** row, the first of `pairRows`, from the card's own read of the
  model. `updateIdleCard` gives it to `SketchPalette::showPair` (label
  `palettePair`, in the empty status line's place, above the solve's notices;
  with a status under it) or `Sketch3dPalette::showPair` (`sketch3dPair`, under
  the selection's description and scrolled into sight with it). While the
  answer is read the row keeps its room; a refused pair has no row. It goes
  with a changed or third pick, a tool's or command's start and the sketch's
  end. Other pairs (curves) show nothing there. Logged `Sketch Palette pair:
  Distance: 5 mm` and `3D Sketch Palette pair: …` (`none`) when it changes.
- **Tests**: the unit test `selection_pair`, `cli.measure_sketch_picks_6968`,
  `core/model-tests/analysis/src/measure_sketch_pick_6968_tests.rs`,
  `tools/ui-selection-pair-test.sh` and, in a sketch,
  `tools/ui-sketch-pair-distance-test.sh` (both layouts).
