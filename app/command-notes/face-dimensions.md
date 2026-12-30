<!-- SPDX-License-Identifier: MIT -->
# Synchronous Modeling: Linear Dimension and Radial Dimension (mitcad#7919)

`solid.linear_dimension` and `solid.radial_dimension` (Solid, Modify,
Synchronous Modeling; the model's
[`linear_dimension` and `radial_dimension`](../../core/model-api/src/reference/face-features.md#linear-and-radial-dimension-of-a-bodys-faces)),
in `app/commands/FaceDimensionCommands.cpp`. No default shortcuts; found by
synchronous modeling, direct editing, thickness, gap, bore and boss too.

- **The submenu** (`app/resources/layout/default.json`) is the two commands'
  home. Move Face, Offset Face, Replace Face, Offset Surface and Delete Face
  are repeats there (`"repeat": true`): the same commands with the same
  panels, whose home stays where it was. There is no command for copying
  faces: Offset Surface with a Distance of 0 does it. Taken as buttons, the
  two are labeled Face Distance and Face Radius: their names do not fit.
- **Linear Dimension**: Fixed Face (`fixed`), Face to Move (`moved`), one
  flat face each, and Distance (`distance`). **Radial Dimension**: Round Face
  (`face`), one cylindrical face, and Radius (`radius`). A click on another
  face says in the status bar what the input takes.
- **The value starts with the size the picks have**, with all its digits
  (`sizeText`, not `lengthText`, whose four places would move the face), and
  follows the picks until it is typed over (`suggest`; the state's object
  `suggested` holds the panel's own text, or `kept` for an edited feature,
  whose stored size stays). The line under the field says the size before
  the change (`Before: 20 mm`). The value is not repeated and has no Make
  Default: the faces give it.
- **The arrow** runs from the first face's plane, or the axis, to the face
  that moves, with the value in its box; the least a drag gives is 0.01 mm.
- **Logged**: `Added linear dimension, distance 24`, `Added radial dimension,
  radius 6`.
- **Tests**: `tools/ui-face-dimensions-test.sh`
  (`tools/ui-scripts/face-dimensions.mitcad-ui`: the size taken from the
  picks, a preview canceled, OK, the edit and its undo, a radius of 0
  refused), `tools/ui-solid-menus-test.sh` (the submenu); the geometry in
  `cli.face_dimensions` and `cli.face_dimensions_imported`.
