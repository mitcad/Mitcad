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
  feature; the nut's width needs patch 4141 too (below).

## 4141: a guide adjusted at one end, a corner's cut past a touch

With the nut's width 15.6 instead of 13 (mitcad#4141) the knob grows (the
wings' radius and the cap with it) and the same rounding failed, with and
without patch 3765. Two causes, one after the other; patch
`4141-chfi3d-guide-adjusted-at-one-end-keeps-the-other-and-corner-cut-ends-past-a-touch.patch`
fixes both.

1. **The guide bent by its end adjustment.** On one wing's half (contour 4
   of 9: the side wall's edges on the cone and the torus, then the tip's
   edge) `ChFi3d_PerformElSpine` extends the guide 3.55 mm before its start
   and adjusts it at the tip's end (the tip edge's last span has a
   curvature spike at the pinch, so its end tangent differs from the
   spine's). The adjustment, `GeomLib::AdjustExtremity`, is a deformation
   over the whole curve that moves both ends: it dragged the extended start
   back onto the spine's own start point and bent the guide up to 1.67 mm
   away from the spine (two other wing halves' guides by 1.49 and
   1.39 mm; with the design's own width every guide stays within
   0.002 mm). The walk along the bent guide stalled (the contacts moving
   back about 0.005 mm per step), `BRepBlend_Walking` flagged a twist on
   both faces, and `ChFi3d_Builder::PerformSetOfKGen` refused the stripe
   ("adjustment by reprocessing the non-written points"). Fix: an end the
   guide was extended past keeps the curve's own point and tangent in the
   adjustment; an end at the spine's own end is given the spine's, as
   before. The guides then stay on the spine and every contour walks.
2. **A corner's cut line with its first point behind its end.** Where the
   hub's rounding and the side wall's rounding meet, both touching the
   cone, `ChFi3d_ComputeCurves` cuts the two blend surfaces with
   `IntWalk_PWalking`. The walk's first point lay 0.018 mm behind the
   cut's end (the step 0.056 mm), the end was inserted before it, and the
   approximation of the line made a hook: the pcurve on the hub's rounding
   went to u = −0.034, across that face's boundary, and three of its faces
   had self-intersecting wires (an invalid body; the same on a body built
   from primitives). Fix: a first (or last) walked point that lies behind
   the end, within a step of it, is replaced by the end like the points
   the end already replaced. The line is then monotone.

Result: the 21 edges rounded with 1.6 on the wider knob, with `blend` and
`mitcadblend`: valid, 95.02 mm³ taken away, 42 faces, on the replay's
body and on the one from primitives; the design's own width unchanged.

Tests:

- Port test `p4141-winged-knob-wider-nut-rounded`
  (`geometry/tests/port/`, ctest `geometry.port.4141`): the knob with the
  wider nut built from primitives, rounded as above.
- OCCT lab case `4141-winged-knob-wider-nut-rounded`: the same body in
  DRAW.
- `cli.f3d_reported_3765`: the nut's width raised by 20 % now rebuilds
  with no failed feature and a changed volume.
- `cli.fillet_letter_reported`: the reported letter's 0.25 mm rounding,
  refused before (a corner built with a runaway edge, mitcad#3066), came
  out built with this patch (bundle check 725). The test accepts that
  build only as the kernel's own rounding at that size (its tries traced:
  nothing failed, no way round a failure stood in), valid and meshed
  whole; a refusal in words stays accepted
  ([section 4141 of the patch tests](opencascade-patch-tests.md#4141)).
