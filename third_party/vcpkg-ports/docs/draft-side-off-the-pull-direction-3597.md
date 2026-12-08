<!-- SPDX-License-Identifier: MIT -->
# The draft of a side extruded off the pull direction (3597)

mitcad#3597. Back to the [port's README](../README.md).

## Overview

- **3597** lets `BRepOffsetAPI_DraftAngle` draft a cylinder whose axis runs
  off the pull direction, and a side extruded along such a direction, while
  the axis runs within 45 degrees of the pull direction: an extruded
  outline drafted about a sloped plane (its planar sides and the cylinder
  of its rounded end, tangent to them). It refused the cylinder
  ("Impossible face recomputation": `NewSurface` drafts a cylinder only
  into a cone about its own axis), and the straight sides take it along,
  so no side of such an outline could be drafted about a sloped plane.

## 3597-draft-side-extruded-off-the-pull-direction

The case (a MitCad report, rebuilt from its description): an outline of a
base 70 wide at y = 0 and two straight sides tangent to a tip arc of
radius 14.5 about (0, 60), extruded 55 up and split by the plane
z = 50 - y tan 15; the lower piece's sides drafted 7 degrees about its
sloped face, the pull D from that face into the material, 15 degrees off
the extrusion E.

- **The cylinder** (`InternalAdd`, Draft_Modification_1.cxx): where
  `NewSurface` gives no surface for a cylinder whose axis does not run
  along D, the cylinder is taken as the extrusion of its circle
  (`ElSLib::CylinderVIso`, whose parameter is the cylinder's u) along the
  cylinder's own axis and drafted by `DraftedExtrusion` (port patch 2971).
  Along the cylinder's axis, not the circle's: in a left-handed frame the
  circle's axis is the cylinder's reversed, and extruded along it the
  surface's normal was reversed too, so the side leaned the other way.
- **The extrusion off D** (`DraftedExtrusion`): each ruling turns about its
  point on the neutral plane until it makes the draft angle with D, in the
  plane of D and the face's normal there, as patch 2971 turns the rulings
  of a side extruded along D. The section by the neutral plane is the
  basis curve projected along E onto it: an affine map of its poles
  (pole - ((pole - O).D / E.D) E), exact for rational poles too. The outer
  normal across a ruling keeps its side: the surface's normal dotted with
  (section tangent x D) is (E.D) |section tangent|^2. The condition is
  |E.D| > sqrt(1/2): the rulings run closer to the direction than to the
  neutral plane, the bound between a side of the wall and a face running
  across the pull (a rounding along a rim runs square to it). A cylinder
  tilted 44 degrees is drafted, one tilted 46 degrees refused as before.
  `DraftedExtrusionSection` (patch 3459) and `SeamOnDraftedExtrusion`
  (patch 2971) take such a drafted cylinder as they take a drafted
  extrusion.
- **The edge between a drafted plane and such a side** (`NewCurve`): a
  straight edge of a drafted plane to a tangent face was turned with the
  plane about its neutral line. Where the edge crosses that line square (an
  edge along D, a cone's ruling) that is the tangent face's drafted ruling;
  the tip's edges run along E, and turned with the plane they left the
  drafted tip by 8.3 mm at its foot (the ruling and the turned edge lean
  2 x 7 degrees apart), their curve on the tip could not be projected, and
  `NewCurve2d` went on with a null curve (a crash). Such an edge is now
  the line of the drafted plane through the edge's point on the neutral
  plane, square to the plane's neutral line, which is the side's drafted
  ruling there. Edges that cross the neutral line square are turned as
  before.

What MitCad does with it: the tangent chain takes such a cylinder or
extruded side as a side of the drafted wall, not as a rounding to take
away and make again (`geometry/src/draft_rounds.cpp`, `runs_along`, the
same bound `kSideAlongPull`), and a face the draft cannot tilt is refused
in words before the kernel is asked, on the face that limits it
(`geometry/src/faceops.cpp`, `cannot_tilt`).

### Reports and tests

The test and the lab's and OCCT's groups' results:
[opencascade-patch-tests.md](opencascade-patch-tests.md#3597).
