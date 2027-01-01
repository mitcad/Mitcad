<!-- SPDX-License-Identifier: MIT -->
# Measure: Direction (mitcad#8215)

GitHub mitcad/Mitcad#2200: the distance between two picks along a direction
of the user's own, on an angled bracket, a chamfer or a turned
sub-assembly, without a helper plane or sketch. Code:
`app/commands/InspectCommands.cpp` (`measureCommand`, `addAlongDirection`,
`pickedDirection`), `app/framework/MeasureReadout` (`measureAlong`,
`addAlongReadout`).

- **The input.** **Direction** (`direction`, none or one pick) stands after
  the picks of every Selection Filter and before Coordinates; hidden while
  Selection 1 holds several picks, which have no distance. It takes what
  Draft Analysis' Pull Direction takes (`givesPull`): a straight edge (an
  open edge of a surface body too), a sketch line, an origin or
  construction axis, and a plane or planar face, whose normal counts.
- **A reference beside the picks** (`InputDef::standingReference`,
  `withStandingReference()`): it takes picks only once its button is
  clicked. A selection made before the command never goes to it, and after
  Selection 2 the picks stay there, so that a third click replaces
  Selection 2 as without Direction. With its pick made, the picks go back
  to the first selection with room, else to the last one. A click on empty
  space and a Ctrl + click that chains keep it; the x beside it clears it, and it
  takes the next click then, as every cleared selection.
- **The value.** The row **Along direction**, right under Δx, Δy and Δz: how
  far the distance's second point lies from its first along the direction,
  never negative. The two points are those of Δx, Δy and Δz
  (`MeasureReadout::from` and `to`, set by `addDistanceReadout`), so the
  row follows Main Distance. It is the component of the distance, not the
  length of a line in the direction between two faces: between parallel
  faces with the gap g, a direction at the angle α to their normal gives
  g·cos α. Its tooltip says so, with what was picked and the direction, in
  the coordinates that Coordinates chose. When the item gives no direction
  any more, the row reads *unavailable* and its tooltip says why.
- **Where the direction comes from.** The `measure` query of the item alone
  (`line`, `axis` or `plane`), with its occurrence and the explode view
  shown, so that it turns with the component; a sketch line's from its
  shape in the view, as sketch picks are measured.
- **In the view.** A dashed segment from the first point along the direction
  to the foot of the second (`Inspection::guide`) and a callout keyed
  `along`, as the Axis distance's: row and callout light each other, and
  Show Δx Δy Δz in the View does not hide them.
- **History.** The row keeps the value and the Direction: shown again, it is
  measured along it. Measured first without and then with a Direction, the
  two picks stay one row; another Direction makes another row. A single
  pick's row holds no Direction.
- **Not offered:** Make Parameter… and Keep as Dimension of the row.
- **Log.** `Measure Direction: 1 edge […]`; the result's line ends `, along
  direction 40 (0.866, 0.5, 0)` in mm (`, along direction unavailable`);
  `Panel Measure result values: …, Along direction = 40 mm`; `Measure
  readout: … | along: Along direction = 40 mm)`. Nothing of it without a
  Direction.
- **Tests:** `app.unit` (`measure_readout`), `measure_tests` (the query's
  `line`), `tools/ui-measure-direction-test.sh` in both layouts.
