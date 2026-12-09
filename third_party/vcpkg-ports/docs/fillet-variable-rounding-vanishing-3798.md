<!-- SPDX-License-Identifier: MIT -->
# A variable rounding that vanishes where its radius is zero (3798)

mitcad#3798 (cloud report #1383): a variable Fillet of 0 at the start,
1 mm half way and 0 at the end along the curved edge of an oval. Back to
the [port's README](../README.md).

## 3798-chfi3d-variable-rounding-vanishing-where-its-radius-is-zero

[3798-chfi3d-variable-rounding-vanishing-where-its-radius-is-zero.patch](../opencascade/3798-chfi3d-variable-rounding-vanishing-where-its-radius-is-zero.patch)

OCCT's variable rounding already ends in a point where its law is zero at
an end of its contour that is a vertex of the body at an angle (a block's
top edge 0 -> 1 -> 0, ending at the block's corners), and round a closed
edge whose seam carries the zero (a cylinder's rim). It had no way to end
at a vertex where the chain runs on tangentially:

- OCCT grows a contour into every edge that continues it tangentially, so
  the half circle of an oval boss's rim (two half circles and two lines,
  one tangent loop) rounded alone (Tangent Chain off) ran on round the
  whole loop; StopChainsAtEndsOf (patch 2972) stops only where the next
  edge bends round the material, not at a line running on from an arc.
- The whole rim with its zero at the half circle's end was a closed,
  periodic contour. Traced in the OCCT lab (MITCAD_TRACE_FILLET_WALK): the
  walk starts a little past that vertex (w = 0.0298 of 71.4159), walks the
  four pieces round, reaches the vertex with both contacts on the rim
  (the faces' edges) at the section of zero radius, and the piece past it
  to its start drags: "CallPerformSurf : Path failed!", a walking failure.
  (With the radii given at the edges' ends only, the kernel's periodic
  interpolation through them also dropped below zero 1.4 before the
  vertex, where the contacts met already.)

The change:

- `ChFi3d_Builder::StopChainsAtVanishingEnds` (and
  `BRepFilletAPI_MakeFillet`'s): `PerformElement`, downstream and
  upstream, stops a contour at the vertices given also where the next edge
  continues it tangentially; a contour that comes round to its start at
  such a vertex is not closed (no periodic spine) but ends there on both
  sides. Each end is then a walk's end at a section of zero radius, as at
  the block's corners. Without the call nothing changes.
- DRAW: `mitcadevol`, a variable rounding of an edge's chain as MitCad
  gives it (the radius at fractions of the chain's length; the contour
  stopped at turns, at the edge's ends, where the radius is zero, or at a
  vertex given), with `mitcadblend`'s report of a failure.

MitCad (`geometry/src/dressup.cpp`) passes the selected edges' ends where
a Tangent Chain off set's radius is zero, and the start of a closed chain
of several edges whose radius is zero there, and gives a law with a zero
end at sixteenths of each edge, level at the zero, so that the kernel's
interpolation keeps to it. With one zero end and no start vertex
(mitcad#3850) it first makes the selected edges' own contour, stopped at
both their ends with this call, to see which end is the kernel's start,
and then adds the set stopped at the zero end alone.

### Reports and tests

The patch's test: [opencascade-patch-tests.md](opencascade-patch-tests.md#3798).
