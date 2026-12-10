<!-- SPDX-License-Identifier: MIT -->
# A contour through a pinched tip, a guide's piece past its end (3765)

mitcad#3765, the `.f3d` import of a reported winged knob whose rounding of
the wings' top edges failed. Back to the [port's README](../README.md).

## Overview

A revolved cap (a cylinder whose rim a torus rounds over to a cone at the
top, a bore through it) in common with a three-winged prism: a hub, each
wing two concave arcs crossing the hub and tangent to a tip arc that
touches the cap's cylinder from inside. The body is pinched to a line at
each tip; at the rim's vertex there, where the cylinder meets the torus,
the tip's face and the torus come tangent, and only the two edges where
the tip meets the torus meet at that vertex. The file rounds the 21 edges
where the wings' and the hub's walls meet the top with 1.6 in one fillet.
On the import's replay body that fillet failed in two places; each one
alone kept it from building.

## 3765: the contour stops at the tip, the guide runs on straight

### 3765-chfi3d-contour-stops-where-its-faces-meet-again-tangent

- `ChFi3d_Builder::PerformElement` (`ChFi3d_Builder_1.cxx`): patch 3375
  lets a contour run on through a vertex where its edge and the next one
  are the only edges and lie between the same two faces
  (`FacesMeetAgain`), past the tangent-faces turn test. At a wing's tip the
  rounding between those faces vanishes, which no walk passes, and the turn
  between the edges there is noise: their tangents at a point where two
  tangent surfaces meet (pi at two of the tips, nothing at the third, where
  the surfaces' seams pass through the vertex). The contour ran on through
  one tip, its stripe stopped at the pinch, and the corner of the hub's
  edge beside it failed ("Failed to find edge"). Now, in both directions of
  the progression, where the faces of both edges come tangent at such a
  vertex within 5e-4 rad (the bound of the vanishing stop already there for
  a vertex with a third face) the contour stops, each side ending in a
  point at the vertex. Not where the builder takes tangent edges (a
  chamfer) and the faces are tangent all along both edges, as for that
  stop. Patch 3375's fin side, whose faces meet again tangent only within
  the angular tolerance, runs on as before (its lab case unchanged).
- `ChFiDS_ElSpine::Trim`: patch 2993 makes a guide run on straight past an
  end of its curve (`SetStraightPastEnds`), but `Trim` returned the curve's
  own trim, which continued its end span's polynomial. The approximation
  of a blend's surface takes its sections on the trimmed guide
  (`BlendFunc_ConstRad::Set`): on the replay's body it solved the sections
  of the rounding of the hub's cylinder and the coaxial cone above it,
  walked on past its edge's end towards the next rounding, on a guide
  0.04 mm beside the one the walk had followed, could not join them and cut
  its range up to its limit (65004 poles, weights of +-3000) with no
  surface made. A piece reaching past a straight end is now the guide
  itself, bounded to the piece.

With the patch the 21 edges are rounded in one fillet, valid, on the
replay's body (3953.62 mm³, the file's 3953.6) and on the body rebuilt from
primitives below.

The body rebuilt with OCCT alone fails without the contour stop only: the
guide's half shows on the replay's own body, whose surfaces and edges are
parametrised as the replay builds them (a rebuild with its cylinders'
seams and axes as the replay's still rounds with the contour stop alone).
Its test is the design's import (below).

## Reports and tests

- Port test
  `geometry/tests/port/p3765-winged-knob-rounded-through-tips-pinched-on-the-rim.cpp`
  (ctest `geometry.port.3765`), OCCT alone: the knob built from primitives
  with the reported design's dimensions to the last digit (with rounded
  ones the contours stop at the tips without the patch too: the turn there
  is noise), its faces merged across their seams as the replay leaves
  them; the 21 edges rounded with 1.6 as MitCad rounds them and with
  OCCT's defaults: valid, 80.31 mm³ taken away, 42 faces. Without the
  patch: no result.
- OCCT lab case `3765-winged-knob-tips-pinched-on-the-rim`: the same body
  in DRAW (`blend` and `mitcadblend`).
- The design's import: `tools/cli/f3d-reported-3765-test.py` (ctest
  `cli.f3d_reported_3765`, content id 23d9f86a under
  `MITCAD_F3D_REPORTED`): every item parametric, the rounding among them,
  and the named parameters raised by 20 % rebuilding with no failed
  feature but the nut's width (below).

## Not solved: the nut's width 20 % larger

With the nut's width 15.6 instead of 13 the knob grows (the wings' radius
and the cap with it) and the same rounding fails, with and without the
patch: the contours stop at the tips as with the design's own width, but on
one wing's half (contour 4 of 9, three edges) `BRepBlend_Walking` flags a
twist on both faces at three consecutive full-width sections (2.29 mm
between the contacts) where the walk along the tip's edge starts over the
torus's crest, and `ChFi3d_Builder::PerformSetOfKGen`'s adjustment
refuses the stripe as a twisted surface ("adjustment by reprocessing the
non-written points", the stripe longer than twice its end widths). The
other five wing halves walk the same way without a twist. What the twist
test sees there (a real fold of a contact line over the crest, or the sign
of a tangent out of a nearly singular system) is not settled.
