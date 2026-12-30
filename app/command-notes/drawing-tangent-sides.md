<!-- SPDX-License-Identifier: MIT -->
# Drawing Dimension: the near or far side of each of two rounds (mitcad#7829)

GitHub mitcad/Mitcad#2085, after [Tangent Near and Tangent
Far](../COMMANDS.md#drawing-dimension-tangent-near-and-tangent-far-mitcad4285)
and [the right-click direction
menu](../COMMANDS.md#drawing-dimension-and-re-attach-tangent-near-and-far-in-type-d-middle-click-right-click-direction-mitcad5674).
The drawing's Dimension measures between two circles, arcs or round faces
to **Center**, **Tangent Near** or **Tangent Far** of each, chosen apart and
in either order. The model's side: [Near and far sides of two
rounds](../../core/model-api/src/reference/drawing-annotations.md#near-and-far-sides-of-two-rounds).

- **The first pick.** The right-click menu over a round
  (`openTangentMenu`) offers Tangent Near and Tangent Far before there is
  another pick. The pick keeps its side (`tangent`, `pickSide`), the round
  is marked without its center, and nothing is measured yet: a side alone
  is no dimension.
- **The second pick.**
  - Another round by the menu, or by a click with Type Tangent Near or
    Tangent Far: it keeps its side as well (`drawing_pick`'s `other`). A
    plain click takes its center, as before.
  - A straight edge or a corner: the first round takes its tangent point
    against it (`settleFirstSide`, `replaceFirstPick`), as when the edge
    is picked first.
  - Over the round picked already Near and Far are disabled.
- **While it is placed** (`sidedPair`): the preview is asked at once
  (`placePicks`), so both contact points and the value show before the
  pointer moves. `markContacts` marks the preview's `ends` with the picks.
- **The direction menu** (`openDirectionMenu`) offers **Horizontal**,
  **Vertical**, **Parallel to Edge** and **Perpendicular to Edge** for such
  a pair, with Type Tangent Near and Tangent Far too. Horizontal and
  Vertical hold for this dimension (`m_placingAxis`, sent as the command's
  `along` through the option `placing_axis`); the placing goes on, and a
  click places it. Another Type drops the picks, as after an edge's
  direction. The edge entries ask for the edge, as before.
- **Direction and Re-attach.** The panel's *Direction* keeps the sides and
  finds the points anew. Re-attach has the first menu; as it places
  nothing, a dimension keeps its direction, and an aligned one put on
  concentric circles takes the direction of the first click.
- **Quadrants.** A press held still lists the points along the view's x and
  y: *Rim point of …* for a circle, *Extreme point of …* for an arc or a
  round face, now also of a Circle or an Arc drawn in the view (*Rim point
  of Circle in View*, *Extreme point of Arc in View*). Such a pick keeps its
  own point whatever the direction.
- **Unchanged:** plain clicks, center dimensions, radius and diameter,
  tangent points against an edge or a corner, the sketch's Dimension.
- **Logged:** `Drawing contact points at 200.0,150.0 and 200.0,166.0` (once
  for each new pair of points), `Drawing tool menu: Horizontal | Vertical |
  Parallel to Edge | Perpendicular to Edge | Cancel`, `Drawing tool menu
  chose horizontal`.
- **Tests:** the model's
  `core/model-tests/drawing-views/src/tangent_sides_7829_tests.rs`,
  `tangent_tests.rs` and `circle_dimension_6705_tests.rs`; the unit test of
  `app/tests/drawing_tools.cpp` for the command;
  ui-drawing-tangent-sides (Linux, Floating and Docked,
  `tools/ui-scripts/drawing-tangent-sides.mitcad-ui`).
