<!-- SPDX-License-Identifier: MIT -->
# Synchronous Modeling: Linear Dimension and Radial Dimension (mitcad#7919)

`solid.linear_dimension` and `solid.radial_dimension` (Solid, Modify,
Synchronous Modeling; the model's
[`linear_dimension` and `radial_dimension`](../../core/model-api/src/reference/face-features.md#linear-and-radial-dimension-of-a-bodys-faces)),
in `app/commands/FaceDimensionCommands.cpp`. No default shortcuts; found by
synchronous modeling, direct editing, thickness, gap, bore and boss too.

- **The submenu** (`app/resources/layout/default.json`) is the home of the two
  commands and of [Fillet Radius](fillet-radius.md) after them (mitcad#8202).
  Move Face, Offset Face, Replace Face, Offset Surface and Delete Face
  are repeats there (`"repeat": true`): the same commands with the same
  panels, whose home stays where it was. There is no command for copying
  faces: Offset Surface with a Distance of 0 does it. Taken as buttons, the
  two are labeled Linear and Radial: their names do not fit. Linear has the
  context `DimensionRibbonLabel`, apart from Linear Component's Linear.
- **Linear Dimension**: Fixed Reference (`fixed`: a flat face, a straight
  edge or a vertex), Face to Move (`moved`), one pick each, and Distance
  (`distance`). **Radial Dimension**: Round Face (`face`), one cylindrical
  face, and Radius (`radius`). A click on something else says in the status
  bar what the input takes; on a rounding, that Fillet Radius changes it
  (mitcad#8202).
- **An edge's midpoint or a vertex as the Fixed Reference** (mitcad#8201,
  GitHub #2189): the feature then has `fixed_edge` or `fixed_vertex` beside
  `moved`, and the distance runs from that point along the moved face's
  normal. The point is marked (`pickMarkers`, and `hoverMarker` before the
  click, with Move/Copy's captions Edge midpoint and Point), and the input
  has Move/Copy's pick close-up (`withPickCloseUp(false)`: a flat face is
  measured from its plane, so the cue marks no middle of it).
- **Face to Move by an edge** (mitcad#8201): `movedPick`
  (`InputDef::convertNow`) puts the edge's face in the input: beside a flat
  Fixed Reference the parallel one, otherwise the flat face that is not in
  the plane of the point, and of two the one that faces the viewer more
  (`CommandContext::towardViewer` at the face's middle; alike, the first by
  its name). An edge with no such face is not taken. An edge picked before
  the Fixed Reference is taken anew when that is picked.
- **Two edges in Linear Dimension** (mitcad#8107): beside a fixed edge, a
  straight edge of the same flat face stays an edge, and the label is Edge to
  Move. The feature then has `fixed_edge` and `moved_edge`. The distance is
  measured in the flat face both bound, square to the second edge; where the
  face beside that edge stands square on it, it is the distance to that face.
  The face that moves, read from the edges' names (`faceBeside`), is drawn in
  the second input's color (`InputDef::addedPicks`). Picks that do not fit
  each other are told by the model.
- **The value starts with the size the picks have**, with all its digits
  (`sizeText`, not `lengthText`, whose four places would move the face), and
  follows the picks until it is typed over (`suggest`; the state's object
  `suggested` holds the panel's own text, or `kept` for an edited feature,
  whose stored size stays). The line under the field says the size before
  the change (`Before: 20 mm`). The value is not repeated and has no Make
  Default: the faces give it.
- **The arrow** runs from the first face's plane, the edge's midpoint, the
  vertex or the axis to what moves, with the value in its box; the least a drag
  gives is 0.01 mm.
- **Logged**: `Added linear dimension, distance 24`, `Added radial dimension,
  radius 6`.
- **Tests**: `tools/ui-face-dimensions-test.sh`
  (`tools/ui-scripts/face-dimensions.mitcad-ui`: the size taken from the
  picks, a preview canceled, OK, the edit and its undo, a radius of 0
  refused, two edges canceled, set and edited, a face by its edge, a
  vertex set, edited and undone),
  `tools/ui-solid-menus-test.sh` (the submenu); the geometry in
  `cli.face_dimensions` and `cli.face_dimensions_imported`.
