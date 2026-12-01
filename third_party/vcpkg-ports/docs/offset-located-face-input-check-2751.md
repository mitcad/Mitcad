<!-- SPDX-License-Identifier: MIT -->
# The offset's input check of a face placed by a location (2751)

mitcad#2751, found under mitcad#2699 (a three-lobed body shelled inside).
Covers what [2542](offset-groove-ending-in-a-face-2542.md) left out: a
sphere whose pole is a vertex of the face, on a shape placed by a location.
Back to the [port's README](../README.md).

## Overview

- **2751** compares, in the offset's input check, the surface's points
  with the vertices of the face's degenerated edges in the surface's own
  frame.
- The case: a body whose faces are placed by a location, as the copies of
  a pattern of bodies that joins nothing (MitCad's pattern places each copy
  by a location on the body's own faces, as a Move does), with a sphere or
  a cone closed to a point (a domed lobe, a hemisphere). Shell refused such
  a copy ("a face's normals cannot be computed everywhere"), Sharp and
  Rounded, although the body it is a copy of shells.

## The case

`BRepOffset_MakeOffset::CheckInputData` runs before every offset and thick
solid. For each face it samples the surface on a grid of 21 x 21 points
over the face's parameter range and at its vertices' parameters, and
refuses the input (`BRepOffset_BadNormalsOnGeometry`, "Degenerated normal
on input data") where a first derivative vanishes or the two are parallel,
unless the point is the vertex of one of the face's degenerated edges (a
sphere's pole, a cone's apex), whose normal the offset builds otherwise.

The surface comes from `BRep_Tool::Surface(face, L)`: the surface without
the face's location, which is returned in `L`, so the grid's points lie in
the surface's own frame. The degenerated edges' vertices come from
`BRep_Tool::Pnt`, which applies the vertex's location, composed with the
face's by the explorer: their points lie where the shape is. Without a
location the two frames are one; with one, the pole of a located face is
looked for where the surface's own pole is not, and the face is refused.
Faces sharing one geometry are checked once (the first one met).

## 2751: the input check in the surface's frame

### 2751-brepoffset-input-check-of-a-located-face-in-its-surfaces-frame

- `BRepOffset_MakeOffset::CheckInputData`: the vertices of the face's
  degenerated edges are brought into the surface's frame (the inverse of
  `L`) before they are kept for the comparison. A face without a location
  compares as before; the check of the derivatives is unchanged.

## The cases

The OCCT lab's case `2751-located-lobes`: thick solids 2 mm inside, the
flat end open, the intersection (Sharp) and the arc (Rounded) join.

| Body | Expected | Before | After |
|---|---|---|---|
| domed lobe (rod of radius 11, 35.5 long, the rim rounded with 11) built at 120 degrees | 4339.59 | 4339.59, valid | 4339.59, valid |
| the same lobe turned there by a location | 4339.59 | refused (degenerated normal), both joins | 4339.59, valid |
| two lobes fused (0 and 120 degrees), the second built there / turned there | as built there | refused (degenerated normal), both joins | the same as built there |
| hemisphere of radius 10 built about (30, 0, 0), Sharp | 1022.06 | 1022.06, valid | 1022.06, valid |
| the hemisphere made about the origin and moved there / turned 45 degrees and moved, Sharp | 1022.06 | refused (degenerated normal) | 1022.06, valid |

Expected: pi (11^2 - 9^2) 24.5 + 2/3 pi (11^3 - 9^3) for the lobe and
2/3 pi (10^3 - 8^3) for the hemisphere. The two fused lobes give a wrong
wall Sharp (16377.2 mm3, more than two lobes' walls) with and without the
patch, built in place or turned: where the domes meet, the inside of the
wall has no corner to meet in (mitcad#2699; MitCad refuses that wall in
words and builds it Rounded).

## Reports and tests

- The port test, the geometry test of MitCad's Shell and the lab case:
  [opencascade-patch-tests.md, section 2751](opencascade-patch-tests.md#2751).
- Report for OCCT: the hemisphere moved by a location (OCCT alone, the lab
  case's `hemi_moved`) is the reproduction: `psphere s 10 -90 0`,
  `ttranslate s 30 0 0`, a thick solid 2 mm inside with the flat face open.
