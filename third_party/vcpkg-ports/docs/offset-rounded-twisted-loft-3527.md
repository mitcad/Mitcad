<!-- SPDX-License-Identifier: MIT -->
# A rounded twisted loft offset inside: the extended images of the roundings' tangential edges (3527)

mitcad#3527 (GitHub mitcad/Mitcad#1187: Shell of a twisted cup with its top
open failed). Back to the [port's README](../README.md).

## Overview

- **3527** lets the offset with sharp joins build the wall of a twisted,
  scaled loft whose side edges are rounded: the image of a rounding's
  tangential edge keeps its curve where projecting it again covers only a
  sliver of its range, and is extended only as far as its curves agree.
- The design: a regular hexagon 50 across its flats swept 90 mm along a
  line, turned 120 degrees and scaled to 2 at its end (Sweep with Twist and
  End Scale, which lofts 25 copies of the profile: six twisted B-spline
  sides), its six side edges rounded with 4 and its bottom rim with 2, then
  Shell 2 mm inside, Sharp, with the top removed.
- Round 2: with the bottom rim rounded too (the reported design) the wall
  is built at 2 mm (the rim's own radius) and 3 mm, and the same cup
  neither turned nor scaled at 1 and 2 mm; see *Round 2*. A wall thinner
  than the rim's rounding on the twisted cup is invalid where the split
  also cuts edges at their curves' creases, valid where it splits the
  surfaces alone (MitCad's Shell since mitcad#3984); see *What it does not
  do*.

## The case

Reduced in the OCCT lab: the loft with a single side edge rounded with 4
fails the closed offset inside with sharp joins at 0.5, 1 and 2 mm; the
loft alone, a straight prism rounded the same way, and the closed offset
with the arc join build.

The offset of a rounding is tangent to the offsets of the two sides along
the images of its tangential edges: one edge shared by both offset faces,
without a 3D curve, its curves on both offset surfaces taken from the
rounding's edges (`BRepOffset_Offset`). `BRepOffset_Inter2d::ExtentEdge`
extends it for the intersections (`IntersectEdges`):

1. It builds a 3D curve from the rounding's curve, extended
   (`ExtendPCurve`) and clipped to the bounds of the enlarged surface, and
   projects the edge's other curve (on the side's offset, a line) onto its
   surface again (`GeomProjLib::Curve2d`). The projection came back as a
   curve over the parameter range [-1.599, -1.474] for an edge over
   [-31.87, 158.39], 4.6e+41 off the edge over it. Patch 1180 handles a
   projection that returns nothing, not one that returns a sliver: the
   edge's tolerance went to 4.6e+41, the loop round the rounding's offset
   did not close (`BRepOffset_MakeLoops` gave it no face) and the offset was
   not done.
2. The range it extends to reaches 30 parameter units past the faces, where
   the enlarged offsets of the rounding and the side are no longer tangent:
   the edge's two curves lay up to 20 mm apart there. That became the
   edge's tolerance and, through the 2D intersections (`Store`, the sum of
   the two edges' tolerances), the tolerance of the vertices put on it, and
   `FuseVertices` fused the twelve corners of the wall's floor into one
   vertex at its middle: the floor was left out of the shell, and the thick
   solid came out valid by the checker but wrong (82361 mm3 for a wall of
   51552).

## 3527-brepoffset-offset-of-a-rounded-twisted-loft

In `ExtentEdge`, where the edge has no 3D curve:

- a projection whose curve does not run over the range counts as failed,
  so that patch 1180 keeps the curve where it lies on the built curve over
  the edge's own range; the bar for that is the edge's own tolerance as
  well as the built curve's deviation (the line lies 2.8e-5 from it, the
  edge's tolerance, against a bar of 1e-6 before);
- the extension beyond the edge's own range is halved until its curves lie
  within 5 % of the offset (and of ten times the edge's tolerance) of each
  other over the range (`CurvesApart`, at 33 parameters), or after twenty
  halvings dropped. Here, at 2 mm, the extension stops 2 to 4 units past
  the ends (the curves within 0.09 of each other), enough to reach the
  top's plane at the open top.

An edge whose curves agree over the whole extension, and every other edge,
is extended as before.

## Proof

In the OCCT lab (case 3527-rounded-twisted-loft-offset, built in the
script): the loft with one side edge rounded 4 offset closed 0.5 and 2
inside, and with all six rounded offset 2 inside with the top open. Without
the patch none is done; with it 436743.0, 386486.0 and 51551.6 mm3, valid
(the same open wall with the arc join 51587.9; 1 and 3 mm 26249.4 and
75897.6). On dev's chain with patch 3638, of the lab's shared set only
that case differs (and 3638-offset-arc-join-volume, the same shape with
its edges listed in another order); OCCT's blend, chamfer and offset
groups: nothing fixed, broken or changed, offset/shape_type_a/A1 OK and
the same both ways. The port test
geometry.port.3527
([opencascade-patch-tests.md](opencascade-patch-tests.md#3527)).

## Round 2: the rounded bottom rim

The reported design rounds the bottom rim too (Fillet2: one bottom edge
with 2, Tangent Chain carrying it round the rim), and MitCad's Shell splits
the body where it is not smooth before the offset (the rim's rounding has
a crease where it passes from a side onto a side's rounding: one piece of
it is split into two of twelve edges). Reduced in the OCCT lab: the same
cup lofted neither turned nor scaled failed at any wall, an exact prism
rounded the same way built at 1, 2 and 3 mm. The faults, in the order the
offset met them:

1. `ExtendPCurve` extends a curve of two poles as a line from its first
   pole at the parameter 0 at unit speed. The curve of a side rounding's
   tangential edge on the rounding's surface is such a curve, over [0, 90]
   across a parameter range of about 1: extended so, it lay at other
   parameters than the edge's other curves, the check that keeps it within
   its surface's bounds clipped it to [-0.25, 1.25], apart from the edge's
   own range [2, 90], and the edge's range came out inverted
   (`SameParameter`: `Geom_TrimmedCurve`'s "parameters out of range", the
   reporter's message). Such a curve is now extended as a straight curve
   at its own parameters (a line where it runs at unit speed, else a
   B-spline of degree 1), and an edge left without a range is not
   extended (the offset is not done) rather than trimmed inverted. A
   straight curve so extended that does not lie on the edge's extended 3D
   curve is that curve projected onto its surface instead
   (`GeomProjLib::Curve2d`, where the projection runs over the whole
   range): an enlarged surface's parameter runs at another rate past the
   face. In the lab's case 2457-shell-roundings-offset a 2.7 mm line on a
   band's offset ran 103 parameter units over the face and one per mm
   beyond; extended at its own rate the curve left the surface's bounds
   and lay hundreds of mm off the line, that became the edge's tolerance
   (117 mm) and the offset was not done. The old line at unit speed had
   left the body closed there, but with two edges not same-parameter.
2. At a wall of the rim's own radius its rounding collapses to the line of
   its centres. `FindVanishingFaces` takes a face for vanishing where the
   images of a point of one edge and of the nearest point of the opposite
   edge coincide (within 1e-7) or swap. Where the rounding is approximated
   (on a lofted side) they lay up to 2e-6 apart, under the face's
   tolerance of 5.5e-6: one piece was kept as a sliver. Images within the
   face's and the two edges' tolerance now coincide (`CollapseTolerance`).
3. On a twisted side the nearest point of the opposite edge is another
   ball's, and the images lay 0.065 to 0.09 apart, along the line of
   centres (their direction 88 degrees off the strip's width): the
   rounding was not found vanishing at all. The images are now compared
   across the edge, their component along its tangent dropped
   (`AcrossEdge`).
4. A piece split at the crease has a side made of a chain of edges, each
   paired with the edge across: `ConnexIntAcrossVanished` gave the floor's
   edge across it the same section nine times, and two consecutive edges of
   the floor the same section in compounds of their own, which the walk of
   `ConnexIntByInt` (patch 2494) did not count as one run. Each section is
   now added once, and images holding the same edges are one run
   (`SameEdges`).
5. Patch 0100 keeps the image of a smooth edge beside a vanishing face as
   it is: the section with the face beyond cuts it within its range. At a
   wall of the rounding's own radius that section meets the image of a side
   rounding's tangential edge at its very end (the ball's centre), and the
   intersection at the ends of both was found at one end and missed at the
   other. Such an image is now extended where it can be.
6. An extended edge without a 3D curve kept its tolerance (2.8e-5) where its
   curves lie 4.4e-3 apart within its own range: the offsets of a side and
   of its rounding, tangent only within the blend's angle, lie apart by the
   offset times it. It now gets the tolerance of how far its curves lie
   apart over its own range.
7. Beside the crease, the floor's offset meets the offsets of a side and of
   the side's rounding, tangent there; its walk took the two sections for
   edges meeting at an angle (the vanishing pieces between them meet at the
   crease, not along a tangential edge, so `MeetAlongTangentEdge` did not
   hold) and intersected them, 4.4e-3 off the vertex the side's own walk put
   there: the floor got no loop, every shell was dropped and the offset was
   not done. Where the faces beyond both edges vanish and their sections
   meet tangentially (within 0.01 radians), the vertex is left to the walks
   of the faces kept beyond, as at a tangential edge
   (`SectionsTangentAcrossVanished`).

With all seven: the straight cup 1 and 2 mm inside 16958.1 and 33099.7 mm3
(the prism 16956.8 and 33099.9), the twisted cup 2 and 3 mm inside 51482.3
and 75829.7, valid, one solid. At 2 mm the inside is the inside of the wall
without the rim's rounding, which takes 71.0 mm3 off the body: the wall is
69.3 under that wall (51551.6); the floor 2 thick (a point 1 mm up lies in
the wall, 3 mm up in the cavity). The reported body as MitCad builds it,
split as its Shell splits it: 51480.8 and 75828.2 at 2 and 3 mm.

Faults 2 and 3 are fixed only where the old judgement keeps a face: every
face is judged first with the bar of 1e-7 on the whole of the images, as
before, and only a face kept so is judged again within the tolerance and
across the edge. Two limits keep the new judgement to a rounding that
collapses as a whole:

- Beside a removed face the old judgement alone holds: a rounding
  collapsing there at a wall of its own radius is not closed by the
  removed face (patch 2433 covers thicker walls) and is kept as a sliver,
  as before (without this, 2433-rounded-top-open's and
  2462-top-open-met-tangentially's lofts at 2 mm gave no offset).
- A face found vanishing only by the new judgement stays vanishing only
  where the faces beyond its other edges (those of no pair: the ends of
  the strip) vanish too; else it is kept, and the check runs again until
  nothing changes. In 2415-seam-on-tangent-edge-and-slot-loft (a loft's
  rounded top split at its crease, offset 2 inside) three of the five
  pieces were found collapsing and the two others kept: the offset
  was not done. All five are kept again and the
  body closes with them as slivers, as before.

## The lab's shared set after round 2

Each change of round 2 was turned off in turn on the shared cases it had
broken: 2415-seam-on-tangent-edge-and-slot-loft's loft at 2 mm (valid
68937.2 before, no offset) came from the comparison across the edge
(fault 3; fixed by the rule that a rounding collapses as a whole), and
2457-shell-roundings-offset's three moves (an invalid 23808.40 before, no
offset) from the straight extension (fault 1; fixed by the projection). Of
the shared set (183 cases) against dev's chain without the patch now only
these differ: 2457-shell-roundings-offset, valid 23801.20 for the four
faces, the torus and the top where it was invalid (23808.40, two edges not
same-parameter; MitCad's own test of the reported design expects 23801.198,
valid); this patch's two cases, done where they were not; and
3638-offset-arc-join-volume, the same shape (topology, volume and area at
1e-9 alike) with its edges listed in another order, which moves its volume
at vprops' default precision. 2415, 2433-rounded-top-open and
2462-top-open-met-tangentially come out as without the patch.

## What it does not do

The twisted cup with its rim rounded, at a wall thinner than the rim's
rounding (1 mm, where nothing vanishes), split with
`ShapeUpgrade_ShapeDivideContinuity`'s default criteria: the offsets of
the two pieces the rim's rounding is split into at its crease meet in a
cluster of tiny edges, and the wall is invalid (two faces whose wires do
not close). The cluster is the split's own (mitcad#3984): the rounded
body has 60 edges, none under 0.05 mm; split with its curves at C1 too it
has 79, the edge between each piece and the side's rounding cut at its
curves' C0 knots into nine pieces each half the last (0.3 mm down to
5e-6). Split at the surfaces' creases alone (curve criteria C0, as
MitCad's Shell splits since mitcad#3984: 63 edges) the wall is valid at
1, 1.5, 2 and 3 mm (26187.5, 38940.7, 51468.9 and 75838.7 mm3 measured on
a copy split where it is not C2; integrated whole the 1 mm wall reads
26170.4 at vprops' default precision and 26298.7 at 1e-9; lab case
3984-twisted-cup-thin-wall); this patch needs no change for it. The
straight cup builds at 1 mm either way.

## Reports and tests

- Report: the OCCT-only reproduction is the port test
  `geometry/tests/port/p3527-rounded-twisted-loft-offset-inside.cpp`
  (`BRepOffsetAPI_ThruSections`, `BRepFilletAPI_MakeFillet`,
  `BRepOffset_MakeOffset`).
- Tests: geometry.port.3527; geometry.shell_twisted_sweep (MitCad's sweep
  and roundings: the cup without its rim's rounding builds its wall, the
  reported one builds it or refuses in words); cli.shell_twisted_sweep_reported
  (the reporter's design before Fillet2, its preview and feature).
