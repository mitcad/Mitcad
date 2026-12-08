<!-- SPDX-License-Identifier: MIT -->
# A cone's rim chamfered with a round notch's edge (3427)

mitcad#3427, follow-up of mitcad#3305 (its group "distance too large", in
[square-notch-rounding-3305.md](square-notch-rounding-3305.md#the-other-groups)).
Back to the [port's README](../README.md).

## Overview

- **3427** builds a guide wholly before its spine's start (or wholly past
  its end), at an end another blend meets, in order: from a stretch of the
  first (last) edge, extended past the spine's end, instead of a trim of
  that edge that ran backwards. A cone's rim chamfered with a round notch's
  edge at the rim, the chamfer at least as wide across the top as the
  notch's radius, builds (the bevels mitred at the notch's vertices) where
  the notch lies away from the cone's seam.
- Beside the seam (the stress corpus' items) the corner of the two bevels
  still fails, and the rim chamfered alone still fails with a width of the
  notch's radius and is invalid when wider: traced below, not changed.

## The case

A cone frustum of 25 to 10 over 50, a round notch (a cylinder of radius
1.2, 10 deep) centred on its top's rim, and the rim and the notch's edge on
the top chamfered 2 across the top and 1 down. Each bevel is a cone (the
rim's about the body's axis, the notch's a countersink about the notch's),
and they meet in a mitre at the notch's two vertices on the top. The
stress corpus' items (S2371, S4304, S4776, S5790, S9922: the same shape at
other sizes, some hollowed; S2546 a half torus' flat face with both rims;
S6390 a spline plate's rim alone) were refused as "the distance may be too
large for the edges".

In the OCCT lab (DRAW's mitcadchamf, the notch 0.3 rad away from the
cone's seam and beside it):

- The notch's edge alone builds at every width (1.1, 1.2 and 2 across);
  the chain's straight extension at its free ends (patch 1120) serves it.
- The rim and the notch's edge together fail with any width of the notch's
  radius or more: "Geom_BSplineCurve::Segment" in the rim's stripe.
- The rim alone: 1.1 builds (away from the seam; invalid beside it), 1.2
  fails at its end corners at the notch ("PerformMoreSurfdata : corner not
  computed"), 2 gives an invalid solid larger than the body.

## 3427-chfi3d-chamfer-guide-piece-of-a-notch-as-wide-as-its-radius

The rim's spine runs from one of the notch's vertices round to the other
(0 to 60.43). Its analytic piece (a cone of the chamfer, ChFiKPart) runs
on past both ends of the spine up to where its contact on the cone meets
the notch's wall: the contact on the cone (1 down, radius 10.29) reaches
the notch's wall nearer the notch's middle than the rim does, 0.051 beyond
the vertex. Its contact on the top (radius 8, 2 across) passes inside the
notch, which reaches in to radius 8.8: it never meets the notch. The
stripe's ends then lie on no edge of the top, and the walks before and
after the analytic piece get guides wholly beyond the spine's ends (-30.2
to -0.051, and 60.48 to 90.65).

Patch 1120 made such a guide the spine's straight extension at an end no
other blend meets. Here the notch's bevel meets the rim's at both
vertices, and ChFi3d_PerformElSpine built the guide as before: the first
edge trimmed from its start to the guide's end, a parameter before that
start. The trim ran backwards (from 0 to -0.051), the reference section
was reversed (Wrefdeb 0, Wreffin -0.051), the extension to the guide's
start ended at -0.025, after the guide's end at -0.051, and
Geom_BSplineCurve::Segment refused the range (Standard_DomainError, the
stripe's computation failed).

The rim's edge is an arc of a circle: a backwards trim of a periodic curve
wraps round its period (Geom_TrimmedCurve), and the guide's base was
nearly the whole circle squeezed into a range of 0.051. On a curve that is
not periodic the trim is swapped into a short stretch that doubles back,
a guide patch 1120's corner of two chamfers is built on (a diagonal, a
line, chamfered with the two edges beyond it on an earlier chamfer's
face): a first form of this patch that built every such guide in order
failed that case in the bundle check (test_chamfer_end_against_chamfer),
and such guides stay as they were.

Now such a guide (not periodic, its end met by another blend, its end
edge's curve periodic) is built
from a stretch of the first edge from the spine's start on, as long as the
guide and at most the edge, extended before the spine's start as the
spine's ends are (along the edge's own curve where it goes on, else the
existing extensions), and that stretch is kept past the guide's end as
patch 0980's stretches before and after a guide are; its parameters are
the spine's. The same past the spine's end with the last edge. The walk
on that guide from the analytic piece's end finds no section over the
notch and adds no piece; the stripe ends with the analytic piece, and the
corner of the two bevels (PerformTwoCornerbyInter) cuts it at their
mitre, as where the contacts end at the vertex. The guides of free ends
(patch 1120's straight extension) are as before.

### Results

In the OCCT lab (case 3427-cone-rim-and-round-notch-chamfered): with the
notch away from the seam, the rim and the notch's edge chamfered 2 across
and 1 down give one valid solid of 50951.742249 (mitcadchamf and chamf
alike); the exact mitre (the whole cone's rim chamfered, then the notch
and its countersink cone from radius 1.2 at z = 49 to 3.2 at z = 50 cut
out) is 50951.742244. Without the patch both fail. The notch's edge alone
and the rim alone are as before. On a cylinder of radius 10 (case
3427-cylinder-rim-and-round-notch-chamfered) the same chamfer builds
exactly with and without the patch, beside the seam too. Two guard cases: 3427-diagonal-chamfer-ending-against-a-chamfer
(patch 1120's plate, the diagonal alone taking 91.888 as MitCad's test
expects; DRAW's plain chamfer of it with the two edges beyond fails with
and without the patch, MitCad's dressup builds that one its own way) and
3427-block-edge-variable-rounding (a block's edge rounded from 5 to 10,
47242.26 with and without the patch). Of the lab's shared set (122 cases,
with the patch in its final form) only the cone case differs; OCCT's blend
and chamfer groups (754 cases, the first form and the final one) are
unchanged (670 the same, 37 failing in both, 47 skipped).

### Not solved here

(Both are taken up by patch 3470,
[chamfer-cone-rim-beside-the-seam-and-across-a-notch-3470.md](chamfer-cone-rim-beside-the-seam-and-across-a-notch-3470.md):
the notch beside the seam builds there, and the rim alone wider than the
notch's radius with the notch away from the seam.)

- Beside the seam (the notch's near side 1e-4 clear of the cone's seam
  line, or over it: every one of the stress items): the rim's analytic
  piece is split at the cone's seam, and its contact on the cone past the
  seam up to the notch's wall (0.005 rad) is a walked piece of 0.05. The
  corner of the two bevels looks for their contacts' crossing on the top
  on the stripe's end piece only (ChFi3d_IsInFront on that SurfData):
  they cross 0.16 rad back, on the analytic piece before it, and the
  corner fails ("failed intersection of tangency lines on common face",
  Corner_Two). What it needs: the end piece across the seam as part of the
  analytic piece (its contact on the cone crossing the seam inside it, as
  patch 3304's ChFiDS_SurfData::SetSeamCrossing carries for a walked
  piece), so that the corner finds the crossing on the end piece.
- The rim alone at least as wide as the notch's radius (S6390, a spline
  plate's rim with a notch of 0.48 chamfered 0.4 across): its two ends at
  the notch are free, and each gets the straight extension; the walks on
  them run on over the notch with their contact on the side in the notch's
  void (to -0.81 with 1.2, -4.5 with 2), and each end's corner then either
  fails (1.2) or closes the bevel by a cut that does not cross its top
  contact (2: an invalid solid larger than the body). What it needs: the
  two ends joined across the notch as one bevel round the rim, the notch's
  faces cutting it (ChFi3d_JoinAcrossNotches takes analytic ends of two
  faces of one surface, not one face's; JoinOverNarrowFaces takes
  roundings of constant radius only). Built in order with this patch's
  guide at free ends too (a lab trial, not kept), the rim alone with 1.2
  came out valid but 0.034 off the exact volume (50975.894 against
  50975.860), and with 2 still invalid.

## Reports and tests

The lab case 3427-cone-rim-and-round-notch-chamfered; the port test
geometry.port.3427 ([opencascade-patch-tests.md](opencascade-patch-tests.md#3427)).
