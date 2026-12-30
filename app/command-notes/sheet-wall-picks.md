<!-- SPDX-License-Identifier: MIT -->
# Walls the sheet metal commands take (mitcad#7820)

Flange, Hem, Extend, Contour Flange, Corner Seam, Swept Flange, Bend, Rip,
Sheet Cut and Perforate take a wall of a sheet: a side face of a flat face,
or an edge on one. Which picks are walls says `takesSheetWalls`
(`commands/SheetWallPicks.cpp`):

- A name with `:sheet_side` is a wall, told without the model.
- Any other face or edge is asked of the model: `sheet_reference` answers
  `flat_face` for a wall that carries an ordinary feature's name. An Extrude
  cut names its walls by itself (`F5:side(c1)`), so does an Extrude Join, and
  they keep those names until a sheet feature builds the body again. The
  answers are kept while the model stays the same (`modelState()`), as the
  view asks for everything under the pointer; while a job computes, the
  answer is no and is not kept.

**One edge, several pieces.** Where the body has one edge along a side the
sheet keeps in pieces (a Join whose side goes on from the panel's), the answer
has all of them in `boundaries` (`wallBoundaries`). Flange and Hem on that one
edge send the piece picked with `run`, so the flange goes along the whole
edge; picked with other edges, and for a Contour Flange as wide as its edge,
every piece goes into the definition. Where the model takes no `run` (Position
At Edge, a profile sketch) the flange is on the piece picked.

**Over a preview.** The preview of a sheet feature names every wall by the
sheet. A side face, an edge or a vertex picked on it is the one at the same
place on the body before (`geometry::item_origin`), logged as `Flange Edge:
face F3:sheet_side0(…) of F3.b0 of the preview taken as F7:side(…)`.

**In an edit** the stored boundaries are loaded as the sheet's names of their
walls. Once the timeline is rolled back to the feature, `wallsRolledBack`
(`SheetCommands.cpp`) takes the names the body has there, the `face` of
`sheet_reference` with the stored `boundary`, and logs `Flange edge where the
feature finds it: face F5:side(…) of F3.b0`. OK without a new pick keeps the
stored boundaries.

Tests: `tools/ui-sheet-ordinary-walls-test.sh` (the picks, one of them over
the preview, and the edit), `tools/ui-sheet-bend-edit-piece-test.sh` (a Bend
edited without a new pick stays on its piece of a side),
`cli.sheet_ordinary_walls` (every edge and face of
such walls, and flanges on them when a Sheet Cut comes before them),
`core/model/src/sheet/pick_walls_tests.rs` and
`geometry/tests/test_item_origin_renamed_faces.cpp`.
