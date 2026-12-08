<!-- SPDX-License-Identifier: MIT -->
# A cone's rim chamfered beside its seam and across a round notch (3470)

mitcad#3470, follow-up of mitcad#3427
([chamfer-cone-rim-and-round-notch-3427.md](chamfer-cone-rim-and-round-notch-3427.md#not-solved-here)).
Back to the [port's README](../README.md).

## Overview

- **3470** makes two chamfers of a cone's rim with a round notch in it
  work:
  - the rim and the notch's edge chamfered with the notch beside the
    cone's seam (the stress corpus' cones): the rim's analytic bevel,
    which ended at the seam with a short walked piece past it, is carried
    across the seam, so that the corner of the two bevels finds their
    contacts' crossing on the end piece (`ChFi3d_KPartAcrossSeamAtEnd`);
  - the rim chamfered alone, wider across the top than the notch's radius:
    the walks past its free ends that ran on over the notch are taken out,
    and the two ends of the stripe are joined over the notch as one bevel
    the notch's wall cuts (`ChFi3d_JoinAcrossNotches` for the two ends of
    one stripe on one face).
- The half torus (S2546), the spline plate's rim alone (S6390), the rim
  alone beside the seam and the rim alone exactly as wide as the notch's
  radius are not solved: traced below.

## The cases

A cone frustum of 25 to 10 over 50 and a round notch (a cylinder of radius
1.2, 10 deep) centred on its top's rim. The stress corpus' items place the
notch's axis 1.2001 (or 1.19999) along the rim from the cone's seam line:
the notch's near side then lies 6e-5 rad past the seam's end (the notch is
0.120072 rad wide at the rim), and the rim is one edge from one notch
vertex round to the other. S9922 chamfers the rim and the notch's edge 2
across the top and 1 down; S4304 hollows the body to 1.2 first; S4776 and
S5790 are the same forty times as large (S5790 hollowed first); S2371 is a
cone of 3 to 0.5 over 1000 with a notch of 0.12, chamfered 0.1 across and
0.05 down. S2546 is the upper half of a torus of 500 and 0.5 with a notch of
0.12 on the flat face's outer rim, both rims and the notch's edge chamfered;
S6390 the spline plate of mitcad#3172 with a notch of 0.48 at the outline's
closing point, the rim alone chamfered 0.4 across and 0.2 down.

## The notch beside the seam

Traced in the OCCT lab (MITCAD_TRACE_FILLET_WALK) on S9922's body: the rim's
analytic piece (ChFiKPart's cone) runs from before the spine's start round
to the cone's seam, where SplitKPart cuts it at the cone face's boundary.
Past the seam its contact on the cone goes on for 0.005 rad up to the
notch's wall; that stretch was walked, a piece of 0.05 along the spine
(60.431 to 60.482). The corner of the rim's and the notch's bevels
(PerformTwoCornerbyInter) looks for the crossing of their contacts on the
top on the stripe's end piece only (ChFi3d_IsInFront on that SurfData);
they cross 0.16 rad back (the notch's bevel reaches radius 3.2 about the
notch's axis, the rim's contact lies at radius 8), on the analytic piece
before the walked one, and the corner failed ("failed intersection of
tangency lines on common face").

`ChFi3d_KPartAcrossSeamAtEnd` (after the walk, before the walked pieces are
carried across seams): where the end piece E is walked, no longer than
twice the blend's width, follows an analytic piece P at a section whose
point on one side lies on a seam of that side's face N (an edge N uses on
both sides) and on the other side on no edge, and E's end and middle lie on
P's lines, P is carried on to E's end: its lines are whole curves (circles
here), and its contacts' parameters at that end become those of E's end
points on them, its end points E's. That piece is split back from the seam,
four widths (at most half of P) into P, as patch 3304's
WalkedAcrossSeamAtEnd splits a walk carried across a seam: the part with
P's other end keeps its contact on N in P's period, and the end piece has
its contact on N moved into E's period with the crossing of the seam inside
it (ChFiDS_SurfData::SetSeamCrossing, patch 3304), which ChFi3d_FilDS puts
into the data structure as two curves meeting on the seam. Both parts are
on P's surface, one face. The corner then finds the crossing on the end
piece and mitres the bevels as with the notch away from the seam.

## The rim chamfered alone

With the notch 0.3 rad away from the seam, the rim alone (two edges, split
at the seam's vertex) chamfered 2 across and 1 down: its analytic pieces run
on past the spine's ends to where their contact on the cone meets the
notch's wall, 0.051 beyond each vertex; the ends are free (no other blend
meets them), and the walks on their guides (patch 1120's straight
extension) ran on over the notch with the contact on the cone in the
notch's void (to -4.5 and 64.95). The solid came out invalid and larger
than the body (51481.42; exact 50954.54).

`ChFi3d_JoinAcrossNotches` (patch 2970's join of two analytic ends over a
notch) now also joins the two ends of one stripe whose contacts end on one
face notched between them:

- An end piece that is such a walk (after an analytic piece whose contact
  on face N ends on an edge between N and a wall, the walk's contact on N
  out of N at its middle and its end) is passed over: the analytic piece
  is the end's, and the walk is taken out of the stripe when the ends are
  joined.
- The notched face may be the same face at both ends when they are the two
  ends of one stripe (two stripes still need two faces of one surface).
- The end's own section is searched a hair (1e-3 of its piece) past the
  piece's spine end, which rounding may leave it just beyond; the gap's
  far section is searched again with half the length, up to three times:
  past a free end the spine runs on straight, and 7 along it the far point
  projected round the circle's period on the top's contact line.
- Over a round notch the wall bulges past both ends' sections in the
  bevel (the notch reaches 0.1203 rad from its axis at radius 9.93, the
  contacts meet it at 0.116): the cut piece keeps its cut where it runs
  there (as at an end given as a point, patch 1700), and it is split at
  its middle. Its half at the first end is put before the stripe's first
  piece on that piece's surface (the parameters mapped), its spine
  parameters moved on past that end; each half is one face with the piece
  it adjoins, and the ends meet at the split, where the section's edge is
  made. One surface all round would be a face closed on itself with no
  seam, so the section stays there.

### Results

In the OCCT lab (DRAW's mitcadchamf, cases
3470-cone-torus-and-plate-rims-chamfered-beside-the-seam and
3470-cone-rim-chamfered-alone-across-the-notch, the bodies' faces merged as
MitCad's cut leaves them):

| item | before | after | exact |
|---|---|---|---|
| S9922 rim and notch's edge | fails | 50951.74224, valid | 50951.74224 |
| S4304 (hollowed) | fails | 8962.454543, valid | 8962.454543 |
| S4776 (40 times) | fails | 3260911503, valid | 3260911503 |
| S5790 (40 times, hollowed) | fails | 573597090.7, valid | 573597090.7 |
| S2371, its body as cut | fails | fails | (see below) |
| S2371, the notch above the top | valid | valid, 11257.36345 | 11257.36345 |
| S2546 half torus | fails | fails | |
| S6390 spline plate, rim alone | invalid | invalid | |

The rim alone, the notch 0.3 rad away from the seam (1 down; widths across
the top):

| width | before | after | exact |
|---|---|---|---|
| 1.1 | 50978.583444, valid | the same | 50978.583427 |
| 1.2 | fails | fails | 50975.860088 |
| 1.3 | 50973.197782, valid (0.05 too large) | 50973.147728, valid | 50973.147714 |
| 1.5 | 50967.867845, valid (0.11 too large) | 50967.758051, valid | 50967.758039 |
| 2 | 51481.416964, invalid | 50954.539687, valid | 50954.539703 |
| 3 | 51455.935799, invalid | 50929.410450, valid | 50929.410413 |

Before, at 1.3 and 1.5 the ends with their walks over the notch gave valid
solids larger than the exact one by 0.05 and 0.11 (not traced further).
Beside the seam the rim alone stays invalid (1.3: 50973.185652 before,
50973.147718 after, exact 50973.147696).

Of the lab's shared set (126 cases) only the two cases above and 3427's
cone case differ (its notch beside the seam now builds, 50951.742263, the
exact mitre 50951.742248). OCCT's blend and chamfer groups against the
chain without the patch (754 cases): nothing fixed, broken or changed
(670 the same, 37 failing in both, 47 skipped).

## Not solved here

- **S2371's body.** The notch's cylinder ends in the top's plane, and on
  that thin cone (3 to 0.5 over 1000) OCCT's cut takes the whole notch as
  inside the cone: the cut removes the notch's whole volume (0.005655,
  half of it outside the cone) and leaves notch faces outside the cone.
  The chamfer of that body fails with and without the patch. On the same
  body cut with the notch reaching above the top the loop's chamfer builds
  exactly with and without the patch. A boolean fault, not this chamfer's.
- **S2546, the half torus.** No analytic piece (a torus and a plane): the
  rim is walked round from before its start (the walk runs back over the
  notch, whose inner side reaches 0.01 inside the bevel's contact on the
  flat face) to the torus' seam, and a walked piece of 0.00086 goes on to
  the notch's wall. The chamfer fails; the walked analogue of the join
  (JoinOverNarrowFaces) takes roundings of constant radius only. Not traced
  further. (With port patch 3757, mitcad#3757, it builds: one valid solid,
  its part near the notch within 1e-7 of the exact mitred volume;
  [fillet-thin-torus-rim-beside-a-notch-3757.md](fillet-thin-torus-rim-beside-a-notch-3757.md).)
- **S6390, the spline plate's rim alone.** The plate's side is an extruded
  B-spline: no analytic piece either, and the join above takes analytic
  ends only. Invalid as before.
- **The rim alone beside the seam** (the notch over the seam's end, any
  width, 1.1 too): invalid before and after; the join over the notch and
  the seam's crossing at the same end are not combined.
- **The rim alone exactly as wide as the notch's radius (1.2):** the top's
  contact touches the notch's innermost point, and the walks past the ends
  roll on the edge between the cone and the notch's wall (their contact on
  the cone stays at the end's point). Taking those walks out too and
  joining the ends gave a wrong invalid solid (50560.03), so they are left:
  it fails as before.

## Reports and tests

The lab cases 3470-cone-torus-and-plate-rims-chamfered-beside-the-seam and
3470-cone-rim-chamfered-alone-across-the-notch; the port test
geometry.port.3470 and MitCad's cli.chamfer_cone_rim_and_notch_beside_the_seam
([opencascade-patch-tests.md](opencascade-patch-tests.md#3470)).
