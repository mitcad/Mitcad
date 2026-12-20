<!-- SPDX-License-Identifier: MIT -->
# A hidden part checked by its middle point alone in the exact hidden-line removal: 5700

mitcad#5700: a drawing's end view of a valve body drew the round body's
outline seen inside the hexagon flange in front of it.
Back to the [port's README](../README.md).

## Overview

- **5700** checks a part of an edge built as hidden by a face at three
  points (its middle and a quarter of the way in from each end) instead of
  its middle alone, and leaves it seen only when all three lie outside
  the face. A round outline meeting a flat of the hexagon in front of it
  almost tangentially was drawn seen under the hexagon.

## The case

The view looks along a valve body's pipe axis: a hexagon flange in front
of a larger round body whose outline is not centred on the hexagon. The
hexagon's corners at its sides lie inside the outline and its upper
corners outside it, so the outline crosses each upper slanted side and
runs under the hexagon between them, its top meeting the top flat almost
tangentially. The view drew the outline seen there, from one slanted
side to the other; the rest of it stopped at the hexagon.

The reported design was not attached; a synthetic rebuild of the view
(a hexagon prism in front of a cylinder or a ball) gets the outline seen
under the hexagon from OCCT's exact hidden-line removal, which draws a
view of bodies with analytic faces. `project_view`'s own steps after the hiding (`flag_missed_outlines`,
`keep_true_outlines`) change which kind a line is, not whether it is
seen, and the polygonal path's `see_outer_contour` moves a hidden line to
the seen ones only within twice the triangulation's deviation of free
space: neither drew it. OCCT's hiding by itself (`hlrin3d` in DRAW) drew
it seen.

## 5700: the hidden part checked beside its middle too

### 5700-hlr-hidden-part-not-kept-seen-for-its-middle-point-alone

`HLRBRep_Hider::Hide` builds the parts of an edge under a hiding face from
the edge's crossings with the face's boundary in the view, then checks
each part by its middle point (`HLRBRep_Data::Classify`, along the line of
sight through it) and leaves the part seen when that point lies outside
the face. The 2D intersections take the boundary within 1e-7
(`Precision::Confusion()`), the check within 1e-9 of the face's domain.
With the outline's top less than 1e-7 above the flat, the intersector
finds one touching point there and no crossing, so the part under the
hexagon runs from one slanted side to the other; its middle point is the
outline's top (the outline is symmetric about the hexagon's axis), just
outside the flat, and the whole part was kept seen. From 3e-7 above the
flat on, the two crossings are found and the view is right; on or below
the flat the middle point lies inside.

- The part is taken for outside only when its middle point and the
  points at a quarter and three quarters of its parameter range all lie
  outside, for the parts under the face and under its boundary alike.

## Reports and tests

- Test: geometry.port.5700 and geometry.drawing's
  `a round body behind a hexagon flange`, see
  [opencascade-patch-tests.md](opencascade-patch-tests.md#5700).
- The OCCT lab's case `5700-round-body-behind-hexagon`: a cylinder (its
  seam on the side or at the outline's top) and a ball behind the
  hexagon prism, apart and fused, the outline's top from 0.003 below the
  flat to 3e-4 above it; see the section linked above for the counts.
- `test_geometry_surfaces drawing --hexagon-flange` prints every case of
  the drawing test on the exact, polygonal and quick paths, with hidden
  lines on and off, and what OCCT's hiding (or the polygonal algorithm
  without its outline rules) draws by itself.
