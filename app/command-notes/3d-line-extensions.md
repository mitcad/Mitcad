<!-- SPDX-License-Identifier: MIT -->
# The Line of a 3D sketch between two references (mitcad#8106)

The 3D sketch's **Line** (`sketch.line`,
[3D sketch drawing tools](../COMMANDS-2.md#3d-sketch-drawing-tools)) can run on
past both points that are clicked and can be limited to one face. From the 3D
Curves menus it starts without a plane
([3D Curves](3d-curves-menus.md)).

- **Start Extension and End Extension** (`start_extension`, `end_extension`
  of the palette, shown once the start is placed, in both input modes): how
  far the line runs on past the first and the second point, along the line
  and outward. Empty is zero; a value below zero is refused in the palette and
  by the model. The preview draws the longer line. The typed values are
  evaluated as the other fields are and go with each line made.
- **What is made**: `sketch3d.add_line` with `start_extension` and
  `end_extension` makes one line. The points clicked keep their snaps and lie
  on the line; the line's ends are points of their own, and each extension is a
  driving dimension of the type `extension` (**Extension** in the palette's
  list), which can be edited later, also to zero. The answer's `through` names
  the two points clicked. One undo step.
- **A typed length or offset** is measured between the two points, without
  the extensions. A length needs its axis then.
- **The chain ends** after a line with an extension: its end is past the
  point clicked. Without one the next line starts at the end, as before.
- **Enter** in an extension's field, with no offset or length typed, takes the
  value and gives the keyboard back to the view, so that the end can be clicked.
- **Limit to Face** (a check box of the palette): the next click picks a face,
  only faces are picked meanwhile, and Esc ends the pick. From then on a line
  is made only if all of it lies on the face, with its extensions
  (`mitcad::geometry::segment_on_face`, within 1e-6 mm: the ends on the face
  and no part of the line off it, so holes and concave outlines count). Else
  the palette says what is wrong and the start stays placed. Other faces are no
  snap meanwhile. The limit holds while the tool is on; it is not stored, so
  a later change of the model does not check it again.
- **Logged**: `3D sketch field start_extension at x,y`, `3D sketch field
  start_extension: 3`, `3D sketch Line: runs on past p1 and p2; chain ended`,
  `3D sketch control Limit to Face at x,y`, `3D sketch Line: picking the face
  it is limited to`, `3D sketch Line: limited to face F3:top of F3.b0`, `3D
  sketch Line: limited to no face`, `3D sketch Line: no face under the pointer
  at x,y`, `3D sketch Esc: Line picks no face`.
- **Code**: `app/sketch/Sketch3dDraw.cpp` (`extendedLine`, `lineCommand`),
  `app/sketch/Sketch3dTools.cpp`, `app/sketch/Sketch3dFaceLimit.cpp`,
  `geometry/src/segment_on_face.cpp`; the solver's row is
  `SpatialConstraint::Extension`.
- **Tests**: ui-sketch3d-curves-menu (Linux, Floating and Docked),
  `app/tests/sketch3d_draw.cpp`,
  `core/model-tests/api/src/sketch3d_line_extension_8106_tests.rs`,
  `core/sketch/src/spatial_cut_6979_tests.rs`, `geometry.segment_on_face`.
