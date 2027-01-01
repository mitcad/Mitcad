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
  (With port patch 8088 the case's S2371 loop is one valid solid of the exact
  11257.36345; [7738](opencascade-patch-tests.md#7738) has the trial.)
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
  ends only. Invalid as before. (With port patch 5283 it builds: one valid
  solid, its part near the notch within 2e-7 of the exact volume; below,
  [5283](#5283-a-rim-chamfered-alone-across-a-notch-beside-the-seam-or-at-the-outlines-closing-point).)
- **The rim alone beside the seam** (the notch over the seam's end, any
  width, 1.1 too): invalid before and after; the join over the notch and
  the seam's crossing at the same end are not combined. (With port patch
  5283 it builds exactly from 1.3 across on; below.)
- **The rim alone exactly as wide as the notch's radius (1.2):** the top's
  contact touches the notch's innermost point, and the walks past the ends
  roll on the edge between the cone and the notch's wall (their contact on
  the cone stays at the end's point). Taking those walks out too and
  joining the ends gave a wrong invalid solid (50560.03), so they are left:
  it fails as before.

## Reports and tests

The lab cases 3470-cone-torus-and-plate-rims-chamfered-beside-the-seam and
3470-cone-rim-chamfered-alone-across-the-notch; the port test
geometry.port.3470
([opencascade-patch-tests.md](opencascade-patch-tests.md#3470)).

## 5283: a rim chamfered alone across a notch beside the seam or at the outline's closing point

Port patch 5283 (mitcad#5283, follow-up of mitcad#3470;
[5283-chfi3d-rim-chamfered-alone-across-a-notch-beside-a-seam.patch](../opencascade/5283-chfi3d-rim-chamfered-alone-across-a-notch-beside-a-seam.patch))
takes the items 3470's rerun of the stress corpus left: S2371, S2546,
S6390, S4776, and the cone's rim chamfered alone across the notch at 1.2
and 2, the notch away from the seam and beside it.

### The cone's rim alone

The rim is one stripe; its ends lie at the notch's walls and its pieces
are analytic (the cone's bevel over the top's plane), one carried across
the cone's seam onto an end (AnalyticAcrossSeamAtEnd, mitcad#3616). Two
causes:

- **Away from the seam: the walked join re-walked the analytic piece.**
  JoinOverNarrowFaces (the walked join over a narrow face) takes the pair
  of the stripe's own ends before ChFi3d_JoinAcrossNotches does. For a
  chamfer its guide is the spine, and its start some widths before the end
  falls on an analytic line where the spine's sections fail, so it starts
  at the near end of the whole analytic piece and walks it all again: the
  bevel round the rim became a B-spline, 0.21 short of the exact volume at
  2 across (50954.330406 against 50954.539703), 0.02 to 0.065 off at 1.3
  to 3. Now a chamfer's pair of ends that are both on analytic pieces is
  left to ChFi3d_JoinAcrossNotches, which joins them exactly.
- **Beside the seam: one face closed on itself.** There the walked join
  failed, and ChFi3d_JoinAcrossNotches joined A's and B's end pieces, both
  on the one cone surface of the data structure, by a single joined piece
  on that surface: ChFi3d_FilDS merges consecutive pieces on one surface
  into one face, so the whole rim's bevel became one face closed on itself
  whose meeting section is an edge used once (invalid at every width but
  1.2). Now, in that case, A's end piece is split at its middle and its
  part at A's end, with the half of the join at A's end, goes on a copy of
  the surface (a surface index of its own, added to the fill's lists where
  the original is): the bevel is two faces of the same cone. The join's
  half at B's end stays on B's surface, its curves on the surface moved by
  whole periods to continue B's end piece's. The split is not at an end's
  section (the notch's wall bulges past it) nor at B's seam split (that
  piece carries the seam's crossing).

### S6390, the spline plate's rim alone

The plate's outline is one closed cubic B-spline; the notch (0.48 across)
lies across its closing point. The rim is one walked piece with both ends
at the notch's walls; its free ends got three-sided corners that left the
notch filled (16768.85 of material near it instead of the exact 4.274) and
the solid open. Three steps were missing, each the first point where the
build left the file's geometry:

1. JoinOverNarrowFaces took a stripe's own two ends only where each is on
   a piece of its own (mitcad#2970). A chamfer's single walked piece is
   now taken too; its walk then never starts at the piece's near end
   (which is B's end).
2. notchLinePoints, the chamfer guide's line over the notch (where the
   side and the top meet), found that line as a closed B-spline that is
   not periodic and took only its arc inside its bounds, the one along the
   spine. The arc round the other way, across the line's closing point,
   is now taken too.
3. JoinOverNarrowFaceFrom walked on the side's surface within its bounds;
   that surface (an extrusion of the closed B-spline) closes at the
   outline's closing point but is not periodic, and the walk stopped
   there. Where a chamfer's two ends on that face lie on either side of
   its closing point, the walk now runs on its periodic copy
   (ChFi3d_PeriodicAcrossSeam, mitcad#3739), and each new piece's contact
   on the face is moved into the face's period (none crosses the point;
   a piece that did would be refused).

Now one valid solid, 7 faces, its part near the notch 4.274033699 against
the exact 4.274033868.

### Results

The cone's rim alone (25 to 10 over 50, the notch 1.2 across and 10 deep,
1 down the cone), volumes against the exact ones (the whole rim chamfered,
then the notch cut):

| across | the notch 0.3 rad away | 0.05 rad from the seam | beside the seam (0.12001 rad) |
|---|---|---|---|
| 1.2 | 50975.860229 / 50975.860088 | 50975.860175 / 50975.860082 | 50975.876907 / 50975.860091 (as before) |
| 1.3 | 50973.147712 / 50973.147714 | 50973.147687 / 50973.147701 | 50973.147688 / 50973.147696 (before invalid) |
| 2 | 50954.539745 / 50954.539703 (before 0.21 short) | 50954.539698 / 50954.539689 | 50954.539707 / 50954.539663 (before invalid) |
| 3 | 50929.410524 / 50929.410413 | 50929.410451 / 50929.410414 | 50929.410460 / 50929.410444 (before invalid) |

Each one valid solid. S2546 (the half torus) already builds on dev with
port patches 3757 and 3816 (one valid solid, 1217.020426, its part near
the notch 0.0569034 against the exact 0.0569033); S4304, S5790
and S9922 stay exact.

### Not solved here

- **The rim alone 1.2 across beside the seam** (the width the notch's
  radius): valid, but 0.017 over the exact volume, as before. The top's
  contact touches the notch's innermost point; the rim is walked (no
  analytic piece), the walked join over the notch finds no path from the
  far end (spine parameter 55.6 towards 110.8), and a three-sided corner
  closes the end over the notch, the top's inner edge at a tolerance of
  7e-3. At 1.1 (narrower than the notch's radius, not asked) it is
  invalid, as before. Follow-up mitcad#5338. (With port patch 5338 both
  are exact; below,
  [5338](#5338-the-rim-alone-as-wide-as-the-notchs-radius-beside-the-seam).)
- **S4776 and S2371, the shells.** MitCad's shell of the chamfered body
  with no face removed is the kernel's offset of every face inward by the
  thickness, sharp joins (MakeThickSolidByJoin). On S4776 (48 thick) the
  chamfered body is valid (3260911503) and the offset fails within 25 s
  (no result), with and without the patch, also with the notch 0.3
  rad away from the seam (so not the seam) and with rounded joins (an
  invalid shell) or the complete intersection mode. Cause: the bevel is 80
  across and the notch's radius 48, so the notch bites only the bevel;
  offset 48 inward the notch's wall (radius 96) crosses the top's offset,
  a face it does not neighbour before the offset. The offset intersects
  only faces that share an edge (and, at a vertex, faces of planar mode or
  of different offsets, patch 3880), so the edge between those two is
  never made: the shell changes its topology there. MitCad's 120 s hang is
  not in this offset (it fails fast); it is in a later step of the shell
  command, not traced here. S2371 is of the same kind (the wall 0.06 thick
  equals the notch's radius, the bevel 0.1 wider than it); its body is not
  reproduced outside MitCad (OCCT's plain cut of its notch is wrong, 3470's
  note above). Follow-up mitcad#5337.

### Reports and tests

The port tests geometry.port.5283 (the cone's rim alone beside the seam),
geometry.port.3470 (away from it) and geometry.port.4923 (a spline plate's rim
alone), and the lab case 5283-cone-rim-alone-across-a-notch-beside-the-seam;
S6390 in 3470-cone-torus-and-plate-rims-chamfered-beside-the-seam
([opencascade-patch-tests.md](opencascade-patch-tests.md#5283)).

## 5338: the rim alone as wide as the notch's radius beside the seam

Port patch 5338 (mitcad#5338, follow-up of mitcad#5283;
[5338-chfi3d-rim-chamfered-alone-as-wide-as-the-notch-beside-the-seam.patch](../opencascade/5338-chfi3d-rim-chamfered-alone-as-wide-as-the-notch-beside-the-seam.patch))
takes the item 5283 left: the cone's rim chamfered alone 1.2 across the
top (the notch's radius) and 1.1, the notch beside the seam (its axis
0.12001 rad from it).

Two points where the build left the exact geometry, in order:

1. **The analytic piece dropped at 1.2.** SplitKPart hatches the bevel's
   contact lines against their faces. At 1.2 the top's contact (a circle
   of radius 8.8) touches the notch's edge at its innermost point only, so
   the hatcher gives it one domain of a whole period, from that point
   round to it. AdjustParam took both ends into the period, where they fell
   together (6.16311 and 6.16311): a domain of no length, which paired with
   no domain of the cone's contact, and SplitKPart failed. The rim then got
   no analytic piece and was walked as a B-spline (the 0.017 over). Now a
   domain longer than half the period that falls to no length runs round
   from its start, as a domain across the reference parameter does. (With
   the notch 0.05 and 0.3 rad from the seam the rim was walked at 1.2 too,
   close enough by chance; it is now the cone there as well.) Only where
   neither contact was hatched on its face's boundary (SplitKPart's snap1
   and snap2 zero): the bundle check of bundle-dev-1009 found a boss's
   foot rounded with 2 on a side 2 high, its contact on the plate (a
   circle) touching the plate's edge at one point and its contact on the
   side running along the side's bottom edge. With its whole domain kept,
   the rounding was built with the side kept as a strip and the solid
   invalid (the design's next rounding then failed). Before, its domain
   fell to no length, the kernel's fillet refused it and the import built
   it its own way; that is kept (lab case
   5338-foot-rounding-taking-the-wall-touching-the-plate-edge).
2. **The end past the seam left a walk.** The analytic piece ends at the
   cone's seam (the cone face's boundary); a walked piece goes on from the
   seam to the notch's wall, 0.052 along the spine, and
   ChFi3d_KPartAcrossSeamAtEnd (mitcad#3470) carries the cone across the
   seam onto it, as at 1.3. At 1.2 and 1.1 the walk, once its contact on
   the cone ended on the wall's edge, was run on with that contact out of
   its face (OCCT's run-on for the end's corner, ComputeData) until its
   contact on the top met the notch's edge too: along the spine's straight
   extension past the free end, 0.035 off the cone's line on the top at
   1.2 (0.79 along the spine). The carry found the end piece's end off the
   analytic line and refused; the end piece stayed a walk, and
   ChFi3d_JoinAcrossNotches (analytic ends only) did not join the rim's two
   ends over the notch. Now, where the end piece's contact on the seam's
   side ends on an edge and its other contact is off the analytic line,
   the cone is carried on up to the section through the first contact's
   end (the end piece's contacts checked up to there): at 1.2 the two ends
   are then joined over the notch as at 1.3. Where the analytic line on
   the top crosses the edge the walk ran on to (1.1: the notch takes the
   top's contact between 0.0715 and 0.1709 rad), the top's contact is
   carried on to that crossing instead, the end's two contacts on edges as
   SplitKPart leaves the analytic piece's other end, and the notch's wall
   cuts both ends as it does with the notch away from the seam. Where the
   line only touches the edge (1.2) the section is taken. The 2D crossing
   of the two circles comes as segments of no length (IntAna2d's
   tolerance), whose middles are taken; the new end's spine parameter is
   searched in the period round the piece's end (KPartSpineParamOf's
   period round the piece's middle put the crossing just past half a
   period and wrapped).

### Results

The cone's rim alone, volumes against the exact ones (the whole rim
chamfered, then the notch cut):

| across | the notch 0.3 rad away | 0.05 rad from the seam | beside the seam (0.12001 rad) |
|---|---|---|---|
| 1.1 | 50978.583344 / 50978.583427 (as before) | 50978.583333 / 50978.583421 (as before) | 50978.583328 / 50978.583427 (before invalid) |
| 1.2 | 50975.860039 / 50975.860088 (before 50975.860229) | 50975.859998 / 50975.860082 (before 50975.860175) | 50975.860066 / 50975.860091 (before 50975.876907) |

Each one valid solid; 1.3, 2 and 3 are as under 5283.

### Reports and tests

The port test geometry.port.5283 (its cone beside the seam now also 1.1
and 1.2 across) and the lab case
5338-cone-rim-alone-as-wide-as-the-notch-beside-the-seam
([opencascade-patch-tests.md](opencascade-patch-tests.md#5338)).
