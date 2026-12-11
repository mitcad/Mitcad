# Chamfers wider than a face beside them: 0140–0149, 0380, 0381, 0480, 0481, 0530, 0531, 1090, 1100, 1110, 1120, 2306, 2714

The edge overflow of [0010 to 0019 and 0050 to 0077](fillet-edge-overflow.md)
for chamfers (mitcad#240, mitcad#263). `geometry/tests/test_chamfer_overflow.cpp`
rebuilds the cases with exact volumes on synthetic shapes with OCCT's
chamfer alone. Later chamfer cases from stored designs: 0440 in
[the census file](fillet-census.md), 0650 and 0671 in
[0550 to 0692](fillet-replay-0550-0692.md), 0941 in
[0930 to 0942](fillet-replay-0930-0942.md), 1000 and 1010 in
[0990 to 1020](fillet-replay-0990-1020.md). Back to the
[port's README](../README.md).

## Overview

- **0140 to 0149** make OCCT's fillet build chamfers wider than a face
  beside them (mitcad#240).
- **0380 and 0381** end a walked chamfer at a vertex where the face at the
  end is tangent to both its faces and keep a chamfer's guide on its edges
  (mitcad#263).
- **0480 and 0481** keep the parts of an open intersection line beyond its
  vertices and split a blend's piece over a gap at the start of a closed
  spine (mitcad#263).
- **0530 and 0531** keep a walked chamfer's guide on its edges beside
  analytic blends, build a chamfer wider than a face of its edges along part
  of its chain, the faces beyond that face growing down to it, and end a
  chamfer stopped where its edges turn by its blend run on past the vertex
  (mitcad#263).
- **1090** limits a corner's sharp edge only by a common point that lies on
  it: a convex and a concave chamfer meeting where a sharp edge goes on got
  a corner 32 mm high at one end of a bracket (mitcad#1005).
- **1120** builds a walk's guide that lies wholly past an end of the spine
  as the spine's straight extension: a chamfer whose chain runs on past its
  start into a face beyond, up to an earlier chamfer, failed there
  (mitcad#1185).
- **1100** builds the corner of two bevels or roundings that take away the
  faces at a concave edge and meet at its far end, a vertex of the shape:
  a pocket whose walls are as high as the bevel of their top edges
  (mitcad#1106).
- **1110** snaps either end of a contact hatched on its face's boundary
  onto the copy of a closed edge's vertex nearest it on a periodic face,
  as 0149 did for the end snapped second only: a blind hole's rim
  bevelled or rounded as deep as the hole (mitcad#1117).
- **2306** closes a corner where four or more planar chamfers meet round
  a vertex, their sections there in one plane, with that plane: every
  edge of an octahedron chamfered alike failed; and it blends a solid
  whose own orientation is reversed as that solid oriented forward, whose
  fillets and chamfers came out invalid (mitcad#2306).
- **2714** builds a blend whose closed contact on a face runs along an arc
  of the face's boundary for part of its length and inside the face for
  the rest: a hole's rim chamfered out to the foot of a half-round notch
  about the hole failed, alone and among other edges at once
  (mitcad#2714).
- **3426** runs a chamfer whose contact reaches the rim of a hole beside
  its edge on over the hole, the hole's wall cutting the bevel, and joins
  the two ends of a chamfer over a hole that breaks the edge's loop: every
  such chamfer failed (mitcad#3426).
- **3385** lets the chamfer's maker tell where its computation stopped, as
  the fillet's does (0320, 0330): a failed chamfer was refused only as
  "the distance may be too large for the edges" (mitcad#3385).
- **3482** keeps a blend's walk on past its spine's end from coming round
  a closed outline onto the spine's own edge: a spline outline's top loop
  chamfered over a square notch wider than the notch's walls are long
  failed from 100 across (mitcad#3482).

## 0140 to 0149: chamfers wider than a face beside them

The patches 0140 to 0149 continue 0010 to 0019 and 0050 to 0077 for
chamfers (mitcad#240, mitcad#263): chamfers wider than a face beside them;
`geometry/tests/test_chamfer_overflow.cpp` rebuilds the cases with exact
volumes on synthetic shapes with OCCT's chamfer alone.

### 0140-chfi3d-contact-along-a-closed-face-edge

A fillet or chamfer exactly as wide as its face where the contact runs along
a circular or closed edge (the inner rim of a step ring chamfered by the
ring's width; a lug inside a bore as wide as the chamfer of its edge with
the bore's wall). 0014's hatching of a contact on the boundary moved circles
by translating them, which crosses the boundary: a circle is now moved into
the face by changing its radius, a whole circle is hatched from a point
outside the face, and domains across the start of a closed line are taken
across it (`HatchOnBoundary`). A line on the boundary that the hatcher split
into partial domains is hatched on the boundary too (`LineOnBoundary`). On a
closed spine a piece reaching once round from before the start of the first
edge is no longer dropped (`SplitKPart`). A closed contact along a closed
edge counts as along it: its ends at the edge's vertex are that vertex, its
curve is cut at the vertex inside it, and the edge is cut where a closed
spine starts elsewhere on it (`ChFi3d_ContactsAlongFaceEdges`). Before, such
chamfers failed ("Path failed", or the walking that chamfers do not
implement) or kept the consumed face with zero width.

### 0141-chfi3d-onsame-end-second-contact-beyond-the-edge

The end of a chamfer in the OnSame state (`PerformIntersectionAtEnd`) whose
second contact runs on past the vertex to the face at the end, beyond that
face's edge (the foot of a rib on a wall chamfered wider than the rib's
bottom, which the rib's sides cut): the contact's point on the face's edge
prolonged is looked for on the face's unbounded surface, as for the first
contact. Before, with the chamfer's faces in that order, the point outside
the face was not found and the corner failed. Fillets keep the bounded face
(the unbounded one changed a rounding of a corpus design that the import
matched to one it does not).

### 0142-chfi3d-kpart-cut-by-faces-beyond-that-grow

0055 and 0071 for an analytic blend that adds material (a boss's foot under
a plate chamfered so wide that the contact on the plate runs a little past
the plate's rounded corner and sides): the faces beyond grow down to the cut
instead of being cut back. The crossings of the chain of faces beyond are
found on the prolongations of the edges between them beyond their ends
(`ChFi3d_KPartEdgeCrossing`); there the pieces meet at a vertex of their
own, the edge is prolonged up to it on both its faces
(`ChFi3d_ProlongEdgeBeyondVertex`), and the edges between the contact's face
and a face of the chain wholly under the blend are dropped. On a closed
spine the gap from the last piece round to the first is filled too, with the
parameters taken across the period's end; a cut that the intersection gives
in arcs of one closed curve is taken on that curve; the other contact at a
given end on its face's seam is put on the seam; and a contact along a
face's edge (0014) finds the side of its blend from the other contact's
nearest point (a cut piece's lines have other parameters). Before, such
chamfers failed (their walking is not implemented).

### 0143-chfi3d-chamfer-corner-beyond-the-common-face

The corner of two chamfers whose contacts on their common face leave it
across arcs into one face beyond before they cross (a hexagonal prism under
a disc, chamfered wider than the disc's underside near the hexagon's
corners; the disc's cylinder cuts the chamfers there). Where the corner by
intersection fails, `ChFi3d_ChBuilder::PerformTwoCorner` gives each stripe a
piece cut by the face beyond, from its contact's point on the arc to where
the chamfers' intersection meets that face, and computes the corner between
those pieces, on the face beyond; a seam of the face beyond whose
prolongation that point lies on is prolonged to it on both its sides. While
that corner is computed (a flag of the calling thread), `ChFi3d_IsInFront`
takes the corner vertex's parameters on the face beyond from the nearest
point of its surface; elsewhere it fails as before. Before, the corner
failed.

### 0144-chfi3d-closed-contact-split-at-the-edges-vertex

A closed contact along a closed edge (0140) that passes the edge's vertex
inside the stripe (a step ring's rim chamfered or rounded by the ring's
width, the counterbore's seam turned away from the rim's vertex) splits the
SurfData there into two on one blend surface, one face as 0073's pieces,
each with lines of its own and its p-curve on the face beyond in that face's
period (`ChFi3d_SplitAtVertexOnLine`). 0140 cut the line at the vertex: the
part past the seam had its p-curve on the counterbore's wall a period beyond
the face, and the topological build translated the shared p-curve on the
blend in place for one part, moving the other's too (an unorientable face;
for the rim in two arcs a valid shape whose p-curves on the cone missed
their edges). `ChFi3d_PCurveInFacePeriod` moves a face interference's
p-curve on its face by whole periods into the face's bounds.

### 0145-chfi3d-kpart-pieces-in-their-faces-periods

On a closed spine, the pieces cut by faces beyond over a gap (0055,
0071, 0142) past the spine's start held the other contact's p-curve a
period beyond its face's seam (the boss of 0142 longer than the chamfer,
its seam in the gap: an unorientable face); once the gaps are filled
each piece's p-curve on its face is taken into the face's period.

### 0146-chfi3d-kpart-pieces-one-face-round-a-closed-spine

0073's join of a blend's pieces into one face on a spine closed by one edge:
the piece across the spine's start holds its spine parameters a period on
(the gap between pieces is now taken modulo the period), a run of pieces cut
by faces beyond may go on across the start (runs are followed round the
spine, each piece taking the surface of the one before it in its run, with
no run making a loop), and the joined pieces' p-curves on the blend go on
from the piece before's in its period (`ChFi3d_PCurvesOnSurfAfter`). The
cone of 0142's boss came in four or five faces; now it is one, as in the
file's body.

### 0147-chfi3d-onsame-end-prolonged-along-a-seam

The OnSame end of a stripe whose face at the end meets the opposite face
along that face's seam (a lug in a bore, its top's edge with the wall
blended as wide as the top, the lug ending at the bore's seam).
`PerformOneCorner` takes the prolonged edge's p-curve on the opposite face
as that face uses the edge (an edge left from a seam, used once, keeps both
p-curves; the other one put the prolongation where the blend covers the
wall), and cuts the seam where the prolongation along it ends, its part
along the prolongation kept on neither side (`ChFi3d_CutSeamAlongCurve`).
Before, the wall's wire intersected itself.

### 0148-chfi3d-chamfer-as-wide-as-a-ledge-along-a-line-and-an-arc

A wall's foot of a line and an arc on a ledge as wide as the chamfer.
`HatchOnBoundary` takes a moved line as on the boundary when none of its
samples is outside the face and at least two are on its boundary (the arc's
contact runs on into the face where the line's begins);
`ChFi3d_CutConsumedFaces` accepts a consumed face's strip whose vertices are
those of any obstacle edge of the stripe's side (the ledge's top along the
line's and the arc's edges); `ChFi3d_ContactsAlongFaceEdges` makes a
contact's end along a whole open edge, near the edge's vertex, that vertex.
Before, the chamfer failed or its wires intersected.

### 0149-chfi3d-end-snapped-onto-a-closed-edges-vertex-on-a-periodic-face

`SnapToVertex` on a periodic face (a boss as long as the chamfer on its free
end, the contact along the closed edge at the boss's foot): when the vertex
projects onto the line's other end, leaving a piece of no length, the
vertex's parameters a period on are tried. Before, the chamfer failed.

## 0380 and 0381: a chamfer up a crease

The patches 0380 and 0381 go on with 0140 to 0149 for chamfers
(mitcad#263): a chamfer up a crease between a straight side and an arc
and on over the rim's roundings to the top.

### 0380-chfi3d-chamfer-end-where-the-face-at-the-end-is-tangent-to-both-faces

The walk reaches the vertex on the top where the chain's edge meets the two
rims' edges, along which the roundings join the top tangentially; its
contact on the straight side's rounding ends on that rim, the other inside
the arc's rounding. The corner by intersection with the top found nothing,
the top being tangent to both faces, and the general corner threw in its
projection: the chamfer failed. A ruled piece now closes such an end
(`ChFi3d_ChamferEndOnTangentFace`, after `WalkedCutToEnd`): from the end
section to the point of the other rim as far from the vertex as the
section's point on the first, its sides along lines of the top's and of the
rounding's parameters; the stripe ends in that point, and `ChFi3d_FilDS`
cuts the rim there although the end has a degenerated edge.

### 0381-chfi3d-chamfer-guide-deformed-by-a-hundredth-of-its-distance-at-most

`ChFi3d_PerformElSpine` made the chain's guide C2 by removing knots within
up to a tenth of its length; along the wall the guide ran 0.03 to 0.08 off
the crease, and the chamfer's contacts, at its distance from the guide,
moved with it. A chamfer's guide now keeps knots whose removal would move it
by more than a hundredth of the chamfer's smallest distance
(`ChFi3d_ChamferGuideDeformation`); fillets are unchanged.

## 0480 and 0481: a post's foot chamfered past the plate's outline

The patches 0480 and 0481 go on with 0140 to 0149 and 0380 for chamfers
(mitcad#263): a post's foot on a plate chamfered so wide that the cone's
contact on the plate runs past the plate's outline, the outline's faces
growing up to the cone (0142), where the gaps hold the post's seam.

### 0480-geomint-open-line-parts-beyond-its-vertices

Toolkit: `TKGeomAlgo`.

`GeomInt_LineConstructor` kept of an analytic open line (a line, parabola or
hyperbola of two surfaces) with two or more vertices only the parts between
them, dropping those before the first and after the last although they lie
in both domains. A cone meets a plane parallel to its axis in a hyperbola
whose asymptotes are the generatrices parallel to the plane; with the cone's
seam one of them within rounding (8.6e-9 rad off a wall square to it), the
hyperbola crosses the seam twice some 1e8 mm away and only a piece of no
length between those crossings was left, so the chamfer found no cut of its
cone by the wall and failed. Those outer parts are now tested and kept as
the inner ones are, each as a part of its own.

The first form of the patch also joined parts that meet, so that a line
wholly in both domains came out as one part. That joined the parts between
vertices too, which the line constructor had always kept apart, across a
vertex where the line crosses a cone's seam: in OCCT's own cases
boolean/volumemaker C5 C6 E4 E6 F7 F8 G2 (a cone and planes parallel to its
axis, cut into cells by `mkvolume`) a hyperbola came out as one curve
across the seam and cells were lost (mitcad#1879, found by mitcad#1875's
run of OCCT's tests). The parts are no longer joined: a line whose outer
parts lie outside a domain gets exactly the parts it got without the patch,
and the post's chamfer builds as before with three parts of its hyperbola
(the far tail, the piece between the seam crossings and the branch through
the wall).

### 0481-chfi3d-kpart-gap-across-a-closed-spines-start-split-there

The piece cut by the face beyond over the gap that holds the start of a
closed spine ran across that start, its other contact crossing inside it the
seam of the face closed round the spine (the post's cylinder, whose edge's
vertex is on the seam). The topological build took the contact's edges on
the cylinder for a wire of their own and kept the cylinder whole: an invalid
shape. `ChFi3d_FillKPartGaps` now splits such a piece at the spine's start
where a line crosses its face's seam there (`ChFi3d_SplitPieceAtSection`:
both parts on one blend surface, each line cut at the plane square to the
spine there, the points on the seam on each part's side of it), the part
before the start at the period's end and the part after it at its start, as
`SplitKPart` cuts its own pieces. A piece whose lines cross no seam there (a
rounding's torus over a gap) stays whole, its face's seam where it was:
split, a later rounding along that torus's edges failed in a corpus design.

## 0530 and 0531: chamfers wider than a face along part of the chain

The patches 0530 and 0531 build chamfers wider than a face of their
edges along part of the chain (mitcad#263):

### 0530-chfi3d-chamfer-guide-keeps-to-its-edges-at-the-blends-beside

A walked chamfer's guide takes the tangents of the analytic blends before
and after it (the cones of arcs, meeting the stretch between at a slight
angle) within the chamfer's smallest distance of each end only
(`ChFi3d_AdjustGuideEndsLocally`); before, the adjustment deformed the whole
guide, up to 0.11 mm off a stretch of 16.6 mm, and the chamfer's contacts
moved with it. Other blends are unchanged.

### 0531-chfi3d-chamfer-wider-than-a-narrow-face-cut-by-the-faces-beyond

A chamfer whose contact on a face B runs off B across one of B's edges into
a face beyond at an angle (a fin's tip chamfered wider than the strip of its
side left by the fin's foot chamfer) is computed again with B's surface
unbounded (`ChamferOverNarrowFace`) and cut by the faces beyond B
(`ChamferCutByFacesBeyond`): the material it takes away is kept outside
those faces' material, their surfaces extended, so the chamfer is cut by
such a face from where its contact leaves B back across it to its other
contact, nothing of it is left where its section lies wholly inside, and
there the faces beyond grow down to the chamfer's other face (new curves of
them with it and with each other, prolonging their common edge; B's and the
spine's edges under it bound no face). The parts left are stripes of their
own ending in points. A chamfer whose contour is stopped where its edges
turn (`StopChainsAtTurns`, now offered by `BRepFilletAPI_MakeChamfer` too)
ends there with the end edge's analytic blend run on past the vertex, cut by
the face beyond the crease, up to where its other contact reaches that face
(`ChamferEndPastTurnStop`). Before, the walk would roll on B's edge, which
chamfers do not ("PerformSurf Not Implemented"). Only chamfers that failed
so, or whose walk left a face mid-spine, take the new paths.

## 1090: a corner's sharp edge limited by a common point on it

### 1090-chfi3d-sharp-edge-limited-only-by-a-common-point-on-it

An L bracket, a floor with a wall at its back: the floor's top edge along
one end (convex) and its edge along the wall (concave) chamfered 1, the
wall's vertical edge going on up sharp from their common vertex. The two
bevels' common points lie on different arcs, so the corner is
`PerformMoreThreeCorner`'s, as OnSame + OnDiff: `PerformOneCorner`'s
preparation moves the convex bevel's OnSame common point from the floor's
far vertical edge, where its contact ran to, onto the prolongation of the
sharp edge below the vertex, but keeps that far edge as its arc, with its
parameter there. The plate's limit on the sharp edge comes from the nearer
of the bevels' two common points beside it, the second of equal
distances; both lie 1 from the vertex, and at one end of the bracket
rounding made the moved point the nearer. Its parameter on the far edge
was read on the sharp edge's curve: the plate reached 31 above the floor
up the wall, a B-spline of degree 8 over 122 mm² waving across the
bracket's end, and the body was 16.6 mm³ short. Meshed for display at
0.01 mm that face took 86 000 triangles and 4 s, 8 to 10 s under load
(the `ui-pick` UI test's Chamfer preview, whose click on the face was lost
while the model was busy).

A common point now limits the sharp edge only where it lies on it
(`ParameterOnSharpEdge`): with its parameter on its arc where that arc is
the edge, otherwise with that of its point projected on the edge within
the point's tolerance, between the edge's ends. Of equal distances the
second point is taken as before, unless it lies on another arc and the
first on the edge. Both ends of the bracket, either edge given first, get
the same corner, a plate of 1.85 mm² meshed in about a thousand triangles,
the body within 0.03 mm³ of the two bevels' prisms at each corner. Corners
whose common points both lie on the sharp edge are unchanged, and so are
those where neither does (OCCT's parameters on their arcs: with none, a
step of OCCT's chamfer sequence equal_dist B9 failed, mitcad#1902).

## 1100: two blends meeting at a vertex of their pivot

### 1100-chfi3d-two-corner-common-points-at-a-vertex-of-the-pivot

A tray whose walls are 2 thick and 2 high, its inner top edges chamfered
or filleted 2: each blend takes its wall's inner face away (and, at that
thickness, the top face), its contact on the inner face running along the
floor's edge. At a corner of the pocket `PerformTwoCornerbyInter` takes
the pocket's vertical concave edge as the pivot; both blends' common
points on it lie at its lower end, the floor's corner, a vertex of the
shape. `ChFi3d_IndexPointInDS` keeps such a point as that vertex, a shape
of the data structure, but the corner then set the tolerance of the point
with that index (`ChFi3d_SetPointTolerance`), as of a point of its own,
and `TopOpeBRepDS_DataStructure::Point` threw: the corner failed, and the
model built the whole chamfer 0.1 % smaller (its 1e-3 retry), leaving a
strip 2 µm wide where the faces were and a later rounding along the bevel
and the outer wall failing on it. A straight wall without corners built.

The tolerance of the common point on the pivot is now set only where it
is not a vertex, in both branches, as the other corners and the stripe
ends do. The tray's bevels and roundings build at their size, the walls'
top and inner faces gone, the volumes those of the exact shapes (the
bevels' prisms and the roundings' sections along their centroids' paths
within 1e-7), and a rounding of 1.5 along a bevel's edge with the outer
wall builds.

## 1110: a blind hole's rim as deep as the hole

### 1110-chfi3d-first-end-snapped-onto-a-closed-edges-vertex-on-a-periodic-face

A plate with a blind hole of radius 5, 2 deep, its rim chamfered or
filleted 2: the blend takes the hole's wall away, its contact on the wall
running along the wall's bottom edge, a whole circle closed at the seam's
vertex. `ChFi3d_KParticular` accepts the plane and the cylinder and
`ChFiKPart_ComputeData` computes the blend. `SplitKPart` hatches the
contact, a line on the cylinder lying on the face's boundary, a little
inside the face (`HatchOnBoundary`, 0014 and 0140): one domain from the
seam to the seam, once round, both of whose ends lie beside the seam's
vertex and are snapped onto it (`SnapToVertex`). The vertex's parameters
on the wall are those of one of the seam's two sides, and projected onto
the line they give the parameter of the end on that side. 0149 takes the
vertex a period on where its projection lands on the other end, but
compares with that end's parameter, which is the hatched one only at the
end snapped second; at the end snapped first it is still the data's own.
Where the vertex lay on the second end's side, the first end got the
second end's parameter, the piece had no length and was dropped:
`SplitKPart` returned success with no piece, the walk that followed failed
(`StartsolFailure`), and the model built the blend 0.1 % smaller (its
1e-3 retry, without its strip since mitcad#1106, with an info). A boss's
wall consumed the same way (0149's case) built where the vertex's
parameters lay on the first end's side.

On a line hatched on the boundary (`HatchOnBoundary` and
`HatchOffConcaveEdges`, whose ends `FillSD` snaps with their wider
tolerance) the vertex's copies a period apart on a periodic face are now
tried at either end. As in 0149, a copy is taken only where it projects
nearer this end's hatched parameter at no greater distance from the line:
a snap moves an end by its tolerance at most, so where the vertex's own
projection is already the nearest, as on every line that is not closed
round a periodic face and at every end 0149 already got right, nothing
changes. Ends snapped within a vertex's own tolerance (lines hatched
inside the face) are as before. The blind hole's bevel and rounding build
at their size: the wall gone, the blend meeting the hole's floor at its
edge, the volumes those of the exact shapes.

## 1120: a chamfer's chain run on past its start into a face beyond

### 1120-chfi3d-guide-wholly-past-an-end-of-the-spine-is-its-straight-extension

A plate whose top long edges are chamfered 2, its end then cut round to a
rounded octagon (45 degree sides, corners of radius 4): a chamfer of 2 on
one of the 45 degree top edges takes the chain of tangent edges along the
cut (diagonal, arc, end, arc, diagonal). Each diagonal ends against the
earlier chamfer's face, and beyond the diagonal's top edge its vertical
face goes on tangentially into a corner's cylinder. The chain's analytic
pieces (`ChFi3d_KPartCutToEnd`) run on past both ends of the spine up to
where the bevel's lower contact leaves the diagonal's face; the rest, over
the cylinder up to the earlier chamfer's face, is walked. At the chain's
end the walk's guide is the last edges and their extension. At its start
the guide lay wholly before the spine's start, from the extension to the
first piece's start, a parameter before the first edge's start:
`ChFi3d_PerformElSpine` trimmed the first edge from its start to that
parameter, a trim that ran backwards, and the guide doubled back along the
edge. The walk from the piece stalled within a hundredth of a millimetre,
the first sections of its piece were never set, and `ChFi3d_FilDS` put the
piece's point index into the DS as a vertex's: the topological build read
the solid as a vertex (`TopoDS_Builder::Add`).

A guide wholly before the spine's start, or wholly past its end, is now
the spine's straight extension there, as where an analytic piece took the
whole edge (the guide's existing `cepadur` case, a line through the
guide's end along its tangent), at an end of the spine no other blend
meets: `PerformSetOfKPart` tells `ChFi3d_PerformElSpine` which ends are
free (its new `StraightPastEnds`). Where another blend meets the spine at
that vertex, the corner between them cuts what the walk makes past it,
and the guide stays as before: the diagonal chamfered together with its
edge on the earlier chamfer's face and the corner's edge there (a corner
of two chamfers at the diagonal's end) built before, and with a guide on
past the vertex its corner failed. The plate's chamfer builds with both
ends of its chain alike, valid and closed, its centre of mass on the
plate's plane of symmetry within 1e-9 mm.

## 2306: planar chamfers meeting round a corner; a reversed solid

### 2306-chfi3d-corner-of-four-chamfers-meeting-in-a-plane-closed-by-a-planar-face

The octahedron |x| + |y| + |z| <= 10 with all twelve edges chamfered
sqrt(6) on both faces (a case of a public B-rep benchmark, mitcad#2273):
four chamfers meet at each of the six vertices. Each chamfer is a plane
(the one of the edge from (10, 0, 0) to (0, 10, 0) is x + y = 8), and the
contact lines of two chamfers next to each other at a vertex cross on
their common face (at (6, 2, 2) on x + y + z = 10). Cut there, each
chamfer's section at the vertex is a straight segment, and the four
segments bound a square in the plane x = 6: the exact corner, 26 planar
faces in all.

The vertex has more than three edges, so `PerformFilletOnVertex` takes
the corner of many stripes, `PerformMoreThreeCorner`. Traced in DRAW
(`chamf` on the twelve edges in their order): the stripes all build;
at every vertex the corner finds the four crossings on the faces (each
pair of neighbours meets, no connecting curve is needed) and puts the
four sections into its n-sided plate (`GeomPlate_BuildPlateSurface`)
as borders held G1 to each chamfer's surface. That plate is not done at
any of the six vertices: no surface is tangent to the four planes along
the square's sides, whose corners each have two planes there.
`PerformFilletOnVertex` returns without the corner, every vertex is
faulty, and the chamfer is not done.

At a corner where every edge is chamfered (no sharp edge), each
chamfer's surface data at the corner is a plane that meets both its
neighbours on the faces between them, and the sections (the segments
between those meetings) lie in one plane within the approximation
tolerance (`SectionsOfChamfersInOnePlane`), the plate is now built G0 to
the sections. Its starting surface is then the plane through them, and
where that plane holds every end of the sections and the plate's curves
end at them, within the same tolerance (`CornerPlane`), that plane is the
corner's surface instead of the plate's approximation, with the plate's
curves on it. Elsewhere nothing changes, and a fillet corner, a corner
with a sharp edge or with a connecting curve on a face keeps its G1
plate.

The octahedron's chamfer builds one valid solid of 26 planar faces, its
volume 917.33333333333292 (exact 2752/3) and its area 478.38025566004234
(exact 64 sqrt(3) + 192 sqrt(2) + 96), the tolerances 2.2e-7 at most.

That holds for the octahedron as a solid oriented forward around its
sewn shell turned outward. The geometry test makes it otherwise: the
solid of the sewn shell, which faces in, oriented by
`BRepLib::OrientClosedSolid`, which reverses the solid itself. Every
fillet or chamfer of a solid whose own orientation is reversed came out
invalid (`BRepCheck_BadOrientationOfSubshape`): the blends were right,
but the result is rebuilt in new solids (the builder's `MergeSolid`),
which took the input solid's shells without the solid's own orientation,
so every face of the input the blends did not make faced in. The
octahedron's eight triangles faced in, the volume 490.67 with the area
exact; a box made the same way, one edge chamfered 1, gave -945.67
instead of 995, and a corner's three edges chamfered or rounded 1 were
negative too, through corners the first part does not touch.

`ChFi3d_Builder`'s constructor now takes a solid whose own orientation is
reversed as the same solid oriented forward, holding its shells with that
orientation composed into theirs (`ForwardSolid`). The faces are the same,
each with the orientation it has within the solid given, so the blends
are computed as before; the result is built from a forward solid. The
reversed octahedron then gives the result above, and the reversed box
gives the volumes and areas of the box given forward. Any other shape
(a forward solid, a shell, a compound) is taken as before.

## 2714: a closed contact along an arc of its face's boundary and inside it

### 2714-chfi3d-closed-contact-along-an-arc-of-its-faces-boundary-and-inside-it

A hole of radius 1.5 in a floor, beside it a raised block whose wall has a
half-round notch of radius 3 about the hole's axis, the hole's rim
chamfered by 1.5 (a design's base chamfers six such rims among 31 edges in
one feature). The chamfer's contact on the floor is the circle of radius
3: along the notch's foot for half the circle, where the floor is a half
ring exactly as wide as the chamfer and is taken away, and inside the
floor for the other half. The chamfer failed, at once and each rim alone.

Traced in DRAW: the analytic blend (a cone) is split by the hatching of
its contact lines (`SplitKPart`). The hatcher leaves the part of the
floor's line that lies on the boundary out, so the cone covered only the
half inside the floor and the rest went to the walk ("Chaining is
impossible"). 0140's `HatchOnBoundary` takes, for a closed line, the
domain of the line moved into the face (one domain all round) only where
every sample of the line is on the boundary. It now takes it where no
sample is off the face and at least two are on its boundary, as 0148 does
for open lines: the cone is one surface data all round.

`ChFi3d_ContactsAlongFaceEdges` then splits that surface data at the ends
of the notch's arc (0148's `edgeEndOnContact`), so that the part along the
arc becomes a blend on that edge (0014) and the rest stays on the floor.
Three things kept that from working on a closed spine, where the arc may
run across the contact's start (the rim's vertex):

- the side of the arc along the contact was taken from the parameter of
  the arc's other vertex, which on a closed contact can be the start or
  lie beyond it; it is now where the contact, just past the vertex, lies
  on the arc (the parameter's side where neither or both sides do);
- once the surface data was split, the arc was taken as lying along the
  contact only where all of it lay within the part the surface data
  holds; on a closed contact line it is now taken where it lies on the
  whole closed curve;
- where the part along the arc starts the closed stripe at the arc's
  vertex, the stripe's point there became that vertex
  (`ChFi3d_StripeEndAtVertex`), but its other end, the same point on the
  last surface data, kept its point beside the vertex, and the
  topological build failed (`TopoDS_Builder::Add`); that end is now the
  vertex too.

With the rim's vertex at an end of the notch's arc, in its middle and
inside the floor, the chamfer is the body less the cone frustum exactly
(no boolean difference either way), valid. A chamfer of 1.49, its contact
inside the floor all round, builds as before. On the design's base the
31 edges at once build in 0.2 s, valid, 157512.96032 mm³ against the
stored state's 157512.96061 (2e-9 relative, the same 782 faces, both
boolean differences with the stored state empty); before, OCCT failed and
MitCad's dressup path past narrow faces gave a result its check refused
(16 s), and the import built the edges one at a time (19 s).

## 2858: two chamfers along arcs meeting at a reflex corner

### 2858-chfi3d-meeting-point-of-two-periodic-contact-lines

GitHub #912: the start face of an extrusion chamfered by 1 with Tangent
Chain. Its outline is a line from (-9, -9) to (14, -8), an arc of radius
12 about (14, 4) from (14, -8) round to (2, 4) (270 degrees), an arc of
radius 5 about (-3, 4) from (2, 4) to (0, 0), touching the first
tangentially, and an arc of radius 9 about (0, -9) from (0, 0) to
(-9, -9). The result had a self-intersecting wire on the bevel of the
radius 9 arc, from two adjoining regions and from the one region of that
outline alike (the report's working control had its edges in another
order).

Traced in DRAW (OCCT's chamfer alone): the result depends on the order of
the edges. Every order starting with the line or the radius 12 arc gave
the invalid bevel; every order starting with the radius 5 or the radius 9
arc built cleanly, as did the line and the radius 9 arc alone added the
other way round. OCCT runs the line's contour on over the two arcs (the
line meets the radius 12 arc at 2.5 degrees), so two contours meet at
(0, 0), a reflex corner where the convex radius 9 arc meets the concave
radius 5 arc. Their contact circles on the start face (radii 8 and 6)
cross twice: 1.05 mm from the vertex, at (0.308, -1.006), and 4.25 mm
from it, at (-3.780, -1.949). `ChFi3d_IntTraces` keeps, for a periodic
contact line, the crossing whose parameter is nearest the line's reference
parameter, the end of its stripe's surface data; both stripes are extended
about a radian past the corner, so both references lie far beyond the
vertex. 0023 lets the vertex decide when the first, periodic, line and the
second, non-periodic, one prefer different crossings; with both periodic,
the first line's preference won, and when the concave arc's stripe came
first that was the far crossing.

The second line's parameter is now taken in the period of its reference
when it is periodic (as the first's always was), and the vertex decides
whenever the two lines prefer different crossings. Every order of the four
edges gives one valid solid of 10 faces, 5630.14 mm³ (the prism
5678.18 mm³); the line and the radius 9 arc alone give the same body in
either order. The radius 9 arc alone fails to compute at 1 and 2 (its
bare end against the radius 5 arc's wall), with and without the patch;
that is not this case (patch 2933 below).

## 2933: a chamfer's end at a reflex corner that the wall beyond cannot cut

### 2933-chfi3d-chamfer-end-section-at-reflex-vertex

mitcad#2933, found with mitcad#2858: on that prism the bottom edge along
the radius 9 arc chamfered alone, by 1 or 2, failed to compute ("compute of
chamfer failed"); 0.5 built.

Traced in the OCCT lab: the stripe itself is computed; the corner at
(0, 0) fails (PerformOneCorner: "OneCorner : bouchon non ecrit", cap not
written, a Standard_NotImplemented). The end there is OnSame: the bevel's
contact on the arc's wall leaves it across the vertical edge at the vertex
(at (0, 0, d)), whose other face is the radius 5 arc's wall, and the
corner cuts the bevel with that wall's surface where the bevel's other
contact, on the bottom face, crosses it. The bottom contact is the circle
of radius 9 - d about (0, -9) (the stripe extended past the vertex runs it
on round to the line); the radius 5 arc's cylinder, which curves back over
the bevel at this reflex corner, comes no nearer to (0, -9) than
sqrt(3² + 13²) - 5 = 8.34, so the contact never meets it from d = 0.66 on
(also not on the untrimmed surface the corner tries next). No cut of the
face at the end exists at all: that cylinder stays between the bevel's
contacts, entering the wedge at the vertex and leaving it through the
arc's wall again at (-3.944, -0.910).

The corner now closes such an end with the bevel's own end section
(ChFi3d_CapAtEndSection): the bevel runs to its section through its point
B on the vertical edge, the bottom contact's point A taken on that
section (the blend surface's iso through B), and a triangle in the plane
through the vertical edge's line and A closes it, a corner stripe like
PerformCapAtTangentEndFace's: on the bottom face from A to the vertex, and
along the vertical edge from B to the vertex on the radius 5 arc's wall,
where it takes the place of the edge's part below B (the contact leaving
the arc's wall at B drops that part); the arc's own edge is dropped from
the vertex on, as at an end section at a vertex. Only where that edge is a
line through the vertex, the bottom face a plane, the contacts isos of the
bevel's surface and the end section in that plane; any other such end
fails as before. ChFi3d_FilDS takes a corner stripe ending in a vertex,
without a spine (its singular-end branches used the spine's edges).

The arc's edge alone builds valid at 1, 1.5, 2 and 3: eight faces, the
prism (5678.181 mm³) less the wedge between the bevel and the two faces
from the section through the vertex to the line's wall, 5671.381,
5663.184, 5652.059 and 5621.828 mm³ (the wedge integrated independently;
OCCT's volumes agree within 0.002 mm³). 0.5 keeps its cut on the radius 5
arc's cylinder (5676.480 mm³, seven faces), and the arc with the radius 5
arc chamfered too is unchanged (5630.140 and 5490.580 mm³ at 1 and 2).
The same edge rounded alone with radius 1 or 2 failed at the same corner
(its section a quarter circle in the same plane); it builds valid now too,
5675.220 and 5666.660 mm³, eight faces.

## 2993: a guide whose end span runs along the spine's straight extension

### 2993-chfi3d-guide-straight-past-an-end-span-on-the-spines-extension

mitcad#2993, GitHub #978: a plate 60 × 50, 10 thick, with an opening of an
elliptical arc (semiaxes 20 and 17.5 about (0, -22.5)) round the bottom from
(-17.186, -13.550) to (17.186, -13.550), two arcs of radius 6 up to a line
at y = -11.550 that they touch, and that line. The arcs meet the ellipse at
7.59 degrees (slightly concave vertical edges there). The start face's
edges chamfered by 0.3, Equal Distance: "compute of chamfer failed"; 1
built only with the ellipse's edge given before the opening's straight
chain, 2 always.

Traced in the OCCT lab: the opening's rim fails alone, the outline builds;
the ellipse's edge alone and the chain of the arcs and the line alone
build. With both, the ellipse's stripe throws "PerformSurf : Fail of
approximation!": the approximation finds no section at w 78.434 of its
walked line. At each corner the two chamfers meet on the common face
(OnSame at both ends), and ExtentSpineOnCommonFace extends each spine by
its tangent past the vertex as far as the bevels' contacts on that face
cross, times 3 (1.5 for the second): for edges meeting at 172.4 degrees
only 3 × 0.3 / tan(86.2°) = 0.06. The ellipse's guide is a B-spline of
degree 9 over -0.06 to 78.08 (the spine's arc length 78.019), its end spans
exactly those 0.06 along the straight extensions. The walk of a stripe whose
ends meet other stripes goes on past the guide's end (its target is beyond
the guide, and the line is extended by about a hundredth of the guide past
the vertices), and ChFiDS_ElSpine evaluated the curve there: its end span's
polynomial, continued. On a span that short that is the approximation's
error raised to the ninth power: 0.3 past the end the guide's derivative
was 5.7 times too long, 0.5 past it turned back to the vertex. The walk
from w 76.28 stepped past the end, and its section on the vertical edge at
the vertex (the restriction) was solved on the turned-back guide at w
78.59 instead of 78.019; the line's sections from there to its extension
jumped about (contacts 20 mm apart, on the far side of the ellipse), and no
surface approximates them. At 1 and 2 the extension is longer (0.2, 0.4)
and the walk's steps fell otherwise.

A guide whose first (last) span runs along the spine's straight extension
before its start (past its end) now runs on straight past that end of the
guide, along the curve's derivative there, as the spine does
(ChFiDS_ElSpine::SetStraightPastEnds, set in ChFi3d_PerformElSpine where
the spine has the tangent extension, ChFiDS_Spine::FirstTgtParameter and
LastTgtParameter, and the guide's end span starts on it), where that end
span is shorter than a hundredth of the guide's length. That is the stretch
PerformSetOfSurfOnElSpine extends every guide by at each end ("to help
rsnld"), so the walk evaluates the guide there: past more than a whole span
the polynomial is the approximation's error multiplied, within about a
span it follows the curve. A guide whose end span is longer, or also holds
a stretch of the spine's edges, keeps its own continuation.

Two earlier forms were too wide. The first ran every guide on a spine with
a tangent extension straight: it moved the corner of three blends of the
lab's fillet-wall-run-on tower (the top rounded with 2 and 1 and the legs'
0.5) 0.002 to 0.003 mm off the stored body, which
`test_fillet_top_chains`'s tower test holds within 0.001 (that guide's end
span holds edge too). The second, without the length rule, changed a
corpus design's chamfer along a fin's top chains (0.263 at 45 degrees,
item 86 of the design in round 19 of mitcad#343): its guides end in spans
of 1.5 and 45 on extensions of 18 and 115, against a hundredth of 0.22 and
1.3 (read in the lab on the dressup dump's input body of that item). Its
chamfer faces came out 0.17 mm² smaller, and a rounding after it built
only on the file's stored state (the bundle check's f3d.corpus_designs).
It also moved two fin-end roundings of the lab's set by 0.001 mm³. With the
length rule none of these guides runs straight: the fin-end cases are as
without the patch to the last digit, and the chamfer's guides are not
touched.

The walk now ends exactly at the vertex (w 78.019) and the line runs on
straight 0.84 past it. The start face builds valid at 0.1, 0.2, 0.3, 0.4,
0.5, 0.7, 1, 1.5, 2 and 3 in either order of the edges, 18 faces (the
plate's ten and eight bevels); the rim alone likewise (14 faces). The
volume taken away agrees with the bevels' (d²/2 times the edges' length,
d³/6 times the angle the opening's curves turn through, less d³/3 at each
of the outline's four corners and d³/3 tan(φ/2) more at each of the
opening's two concave corners, φ = 7.59 degrees) within 2e-3 d mm³: at 0.3
15.0016 against 15.0016, at 1 166.4843 against 166.4838. Unchanged: the
ellipse's edge alone at 0.1 fails, and the straight chain alone at 3 gives
an invalid solid, with and without the patch (neither is a face pick).
The plate's end spans are 0.01 to 0.6 against a hundredth of 78 to 79. Of
the lab's shared set (100 cases) only the plate's case changes. OCCT's
blend, chamfer and draft groups (867 cases: 766 same, 48 failing in both,
53 skipped) against the chain without the patch: nothing fixed, broken or
changed.

## 3426: a chamfer across a hole beside its edge

### 3426-chfi3d-chamfer-across-a-hole-beside-its-edge

mitcad#3426, follow-up of mitcad#3305 (the group "chamfer across a hole
beside the edge" of [3305's traces](square-notch-rounding-3305.md#the-other-groups)).
The case: a closed spline outline of 30 (through (30, 0), (22.7, 15.1),
(0, 18), (-22.7, 15.1), (-30, 0), (-19.7, -13.1), (0, -22), (19.7, -13.1))
extruded 25, holes of 3.2 at x = -26.8 (y = -4.8, 0 and 4.8), 10 deep, the
top's outline chamfered 1.5 across the top and 0.75 down. The hole at
y = -4.8 breaks the outline (the loop is two edges, from one of its
vertices on the outline to the other). Where the bevel's contact on the
top reached a hole's rim, StartSol took the rim for an obstacle and the
walk turned to its form for a contact rolling on an edge, which a chamfer
does not have (ChFi3d_ChBuilder::PerformSurf throws "PerformSurf Not
Implemented"): every chamfer whose contact reaches a hole failed. A
symmetric 1 built (its contact misses the holes); a rounding of 2 builds,
rolling on the rims (ChFi3d_FilBuilder's form for an edge).

A chamfer has no edge to roll on: its bevel runs on over the hole and the
hole's wall cuts it, as 0055 does for an analytic blend over a hole. The
patch:

- **The bridge over a hole.** Where a chamfer's contact on one face reaches
  an edge of that face into a face beyond, the other contact inside its
  face, `PerformSetOfSurfOnElSpine` asks `WalkedBridgeOverGap` first: the
  bevel walked on over the face's surface unbounded from the end of the
  piece before up to where the contact comes back across an edge of the
  face beyond, cut by it (`ChFi3d_KPartCutPiece`). For a chamfer the face
  beyond need not continue the face tangentially (a hole's wall at a right
  angle, a cut-out's side) and no ball is fitted. A wall at an angle bends
  back over the bevel: the cut reaches along the bevel past the sections
  where the contact leaves and comes back (with the contact through the
  hole's centre, half the hole's width each way). There the bevel is walked
  again from a section of the piece before, some way before the cut's
  reach, and the part before the cut, the cut piece and the part after it
  are pieces of that one walk's surface (one face); the piece before is cut
  back to that section, and the walk after the last part solves its first
  section (`CallPerformSurf`, as a walk from inside does). `StartSol` goes
  on into the face from the end of such a piece as across a tangent edge.
  Where no bridge is made (the contact comes back across no edge of the
  face beyond: a square notch's wall), the step goes on as before with the
  builder's state restored; the failed walk had left the builder not done,
  and the outline of 1200 with a square notch at -y chamfered 128/64 (lab
  case 3428-square-notch-chamfer-on-mitcad-outline, valid without the
  patch) failed with it.
- **The join over a hole that breaks the loop.** `JoinOverNarrowFaces` (0700,
  2970) takes classic chamfers of one kind and size too: two ends at the
  vertices where a hole breaks the edge's loop, the contact on the side face
  leaving it at one vertex and coming back at the other while the contact on
  the top passes beside the hole, are joined over it. The guide is the
  spine up to the vertex, then the line where the two faces' surfaces meet
  (the edge the hole took away, `GeomInt_IntSS`), then the other end's
  spine; the walk's first section is solved on it. The hole's wall cuts the
  joined bevel, also where the wall is two faces of one surface split at
  the cylinder's seam line (no face holds both vertices): the cut piece is
  split where the cut crosses their common edge, each part's side on its
  face. Where `cutBetween` joins the cut from several lines of the
  surfaces' intersection (two lines meeting at the wall's seam), its
  p-curves are the joined 3d curve's projections on the two surfaces:
  the 2d joins rescaled each piece to its neighbour's derivative, each its
  own way, the three ranges differed and the cut was refused (the outline
  of 30 at a fifteenth of its size, bundle check of geometry.port.3426).
  Where a chamfer's walk past the cut ends sooner than half a width past it
  (its contact on the top reaching the next hole), the meeting with the
  other end's piece moves halfway into what was walked.
- `PerformSetOfSurf` does not take a piece run on over a hole for the
  symptom that sends a chamfer to `ChamferOverNarrowFace` (which cuts by
  narrow faces only, and failed there, the stripe then computed again as
  before).

Results (OCCT alone, DRAW's `mitcadchamf`, each the chamfer of the body
without the holes less the holes, volumes by Gauss-Kronrod at 1e-8):

| Body | Chamfer | Before | After (expected) |
|---|---|---|---|
| outline of 30, holes of 3.2 | 1.5 / 0.75 | failed | valid, 46572.792 (46572.792) |
| the same | 3.2 / 1.6, through the holes' centres | failed | valid, 46277.579 (46277.579) |
| the same | 3.6 / 1.8 | failed | valid, 46179.553 (46179.553) |
| the same | 2 / 2 | failed | valid, 46353.978 (46353.979) |
| outline of 2, holes of 0.24, moved 10000 along x | 0.24 / 0.12 | failed | valid, 18.523 (18.523) |
| the outline of 30 at a fifteenth of its size, holes of 0.24 | 0.24 / 0.12 | failed | valid, 16.428 (16.428) |
| outline of 30, holes, a square notch of 3.8 on the top's edge | 3.2 / 1.6 with the notch's edges | failed | valid, 46177.153 (46177.153) |
| outline of 1200, holes of 130, a notch of 150 | 128 / 64 with the notch's edges | failed | valid, 2962188602.8 (2962188598.8, within the integration's error) |
| sphere of 4 cut at z = 1.2, holes of 0.32, a round notch on the rim | 0.32 / 0.16 | failed | valid, 29.332 (29.332) |

These are the stress corpus' hole items of the group rebuilt in DRAW
(DRAW's interpolated outline for MitCad's fitted one). Of the lab's shared
set (122 cases with 3426's own) two others change, both to the exact result: 3172's chamfer at the
plate's round notch (the notch breaks the loop) now equals the plate's
chamfer less the notch (before 0.0219 mm³ off), and 3304's sphere cap
chamfered 4/2 with a notch of 2.4 away from the seam takes 385.50 instead of
412.26 (the cap chamfered without the notch less the notch: 385.51).
OCCT's blend and chamfer groups against the chain without the patch (754
cases): nothing fixed, broken or changed; 670 the same, 37 failing in
both, 47 skipped.

The six items on their own MitCad scripts (mitcad#3558,
`tools/cli/tests/chamfer_across_holes_*.json`, each holed body checked
against the same body chamfered first and holed after): the four without
a notch build (the outline of 2: 18.492 mm³, also moved 10000 along x; the
outline of 30: 46245.775; the sphere: 29.332). The two notched ones cut the
holes before the notch, and their resolved scripts give the outline's lower
piece and the notch's edges only; the outline's upper left piece, from the
notch to the breaking hole, is reached only across the notch's turn, where
a chamfer's chain stops. A chain ending so where a cut breaks the loop,
its bevel wider than the cut reaches into the top, fails or gives an
invalid shape with a box's cut as with a hole's (mitcad#3972). The whole
loop, as the items mean it, builds in that order too (lab case
3558-notched-holed-outline-whole-loop-holes-first: 46177.153 and
2962188603.2), and the tests chamfer it.

## 3385: where a chamfer's computation stopped

### 3385-brepfilletapi-chamfer-says-where-it-fails

mitcad#3385, follow-up of mitcad#3157. BRepFilletAPI_MakeChamfer runs
the same ChFi3d_Builder as the fillet's maker, which records where its
computation stopped (0320: the failure's kind and the contour; 0330: the
faulty vertices' corners, the blends and sharp edges meeting there and the
exception's message), but it keeps its builder private and told none of
it. MitCad could only refuse a failed chamfer as "the distance may be too
large for the edges", whatever stopped it: the stress corpus' plates with
a boss overhanging the top's rim by 0.000001 mm, the rim and the boss's
arc chamfered, were refused so. The patch adds Failure, FailedContour,
NbFaultyVertices, FaultyVertex, FailedCorner, FailedCornerBlends,
FailedCornerEdges and FailedCornerMessage to BRepFilletAPI_MakeChamfer,
inline, from its builder (and includes TopoDS_Vertex.hxx for the inline
FaultyVertex). The computation is unchanged.

MitCad's chamfer (`geometry/src/dressup.cpp`, chamfer_failure) now says
where it stopped in the fillet's words for a bevel: no start for the bevel
along an edge, its walk stopping, bevels overlapping, crossing or
intersecting, or the corner at a vertex and why (the corner's words with
"bevel" for "rounding"), with the contour's edges and the faulty vertices
as places. Without a record it says the old words.

## 3972: a free end at a cut that breaks the edge's loop

### 3972-chfi3d-chamfer-free-end-at-a-cut-breaking-its-loop

mitcad#3972, follow-up of mitcad#3558. A chamfer chain ending at a hole or
cut that breaks its edge's loop, the rest of the loop past the cut not
chamfered, the bevel wider than the cut reaches into the top: the stress
corpus' notched hole items chamfer the outline's lower piece and the
notch's edges but not the upper left piece. Past the cut the bevel's
edges have no edge of the body to follow; a hole's wall meets the bevel's
contact on the top nowhere, and a box's plane wall met at a slant by the
curved outline is not met by that contact walked on over the side's
surface either (traced in the OCCT lab). Such ends gave invalid shapes or
a corner failure naming no cause; the patch refuses them at the corner
("the bevel runs on past the wall of the cut it ends at"), and MitCad
says the bevel is wider than the cut reaches into the face beside it, so
the cut's wall cannot end it. Narrower bevels, straight edges ending at
plane walls, notches whose back is chamfered too and whole loops (joined
over the cut, 3426) build as before. Results and the lab runs:
[opencascade-patch-tests.md](opencascade-patch-tests.md#3972).

## 3482: a walk past the spine's end round a closed outline

### 3482-chfi3d-walked-piece-keeps-its-start-inside-the-face-on-a-closed-spine

mitcad#3482, follow-up of mitcad#3428 (the stress corpus' square-notch
chamfer group; the trace in
[square-notch-rounding-3305.md](square-notch-rounding-3305.md#square-notch-chamfered)).

MitCad's closed fitted-spline outline (the solver's clamped cubic B-spline
through eight points, closing at +X) extruded 1000, with a square notch 150
wide centred on its edge at +Y (side walls 75.97 long), its top's loop
chamfered across the top and half that down. 76 to 90 across built, 100,
110 and the corpus' 128 failed; with the notch at -Y, or on DRAW's
interpolated outline, 128 built.

The rim's stripe runs from the notch's -x vertex round the outline to its
+x vertex: two edges joined at the closing point. Its guide's extension
before the spine's start is the first edge's curve extended back along
itself, over the notch and round to the closing point, over the spine's
own second edge (the guide ran from -1834.6 for a spine starting at 0). At
the -x vertex the side contact leaves the rim's side face into the notch's
wall while the contact on the top lies inside the top, so
`ChFi3d_Builder::ComputeData` walks on back along the extension (`Continu`,
the side unclassified, OCCT's own step for a contact that ends before the
other):

- With 90 the contact on the top stayed inside the face to where the walk
  ended (1704 back, near the closing point). The walk on counted as not
  completed, and the line was cut back where the side contact left its
  face, at the vertex: the piece ran from 0.
- From 100 the contact on the top crossed the rim there, the spine's own
  first edge, about 130 from the closing point. The walk on counted as
  completed, its start was kept on that edge, and the piece began 1696
  before the spine's start, its contact on the top holding only the last
  bevel width before the closing point. The corner at the -x vertex
  (`PerformTwoCornerbyInter`) then found no crossing of the rim's and the
  side wall's contacts on the top ("failed intersection of tangency lines
  on common face"), and the chamfer failed.

The patch: after the walk on past the spine's start (and the same past its
end), a side that had reached no edge before and now reaches an edge of the
spine itself, more than 10 tolesp past the spine's end, on a spine that is
not periodic, is taken as having reached no edge (the line's extremity on
that side a point on no edge, as a walk leaves it where a contact stays
inside its face). A contact reaching the
edge being blended past the spine's end has come round onto it; the blend
does not end there. The walk on is then not completed
(`backwContinueFailed`, `forwContinueFailed`) and OCCT's existing
truncation cuts the line back where the other contact left its face, as
with 90. The trace (`MITCAD_TRACE_FILLET_WALK`) says when it happens.

Results (OCCT alone, DRAW's `mitcadchamf`, the notched body 3000630119.46
by Gauss-Kronrod at 1e-8; "swept" is the bevel's triangle times its
centroid's path along the top's loop, the loop's length less 2 pi times
the centroid's distance from the edge):

| Across / down | Before | After: volume taken | Taken / swept |
|---|---|---|---|
| 90 / 45 | valid, the same | 12888444.4 | 1.0003 |
| 100 / 50 | failed | valid, 15859836.2 | 1.0003 |
| 110 / 55 | failed | valid, 19127708.4 | 1.0004 |
| 128 / 64 | failed | valid, 25747104.2 | 1.0004 |

The notch at -Y and DRAW's interpolated outline build with 128 as before.
Stress item S4659 (the same body with three holes of 130 at
x = -1072, 400 deep) chamfered 128/64 is one valid solid holding exactly
the notched body's chamfer less the holes (2960091780.4 against
2960091779.8). Of the lab's shared set (135 cases with 3482's own) four
others change, each a walk on past its spine's end that came round onto the
spine's own edge: 3383's and 3484's variable rim roundings past a notch
beside a cylinder's seam, invalid before, are valid (3484's rims away from
the seam take 5e-5 less, 3425's spline-2 rounding 1.3e-7 more), and 3227's
drafted notched prism's rim piece rounded alone, invalid before (vertices
hundreds of mm away), is refused (mitcad#3227, unsolved either way). OCCT's
blend and chamfer groups against the chain without the patch (754 cases):
nothing fixed, broken or changed; 670 the same, 37 failing in both, 47
skipped.

## 4161: a slot's walls bevelled to meet on its middle line

### 4161-chfi3d-bevels-meeting-on-one-contact-line-between-corners

mitcad#4161, follow-up of mitcad#4125. A design's plate has a ring
standing under it (radii 12 and 15), cut by three slots 3 wide, and its
Chamfer1 bevels every edge of the plate's underside 1.5. In each slot the
two walls' bevels meet exactly on the slot's middle line; the arcs' bevels
on either side meet them at both ends of that line (on the circles of
radius 10.5 and 16.5), so the underside falls into the disc of radius 10.5
inside the ring and the rest. OCCT's chamfer failed at that size: the
check of the stripes' interferences found the walls' bevels intersecting
each other. Port patch 0270's pair of contours meeting on one line (the
face going on past the line's ends) left the pair out for two reasons:
the walls run opposite ways along the line (one out of the ring, the
other back in), and other bevels (the arcs') reach the walls' vertices,
which mitcad#1883 kept out for a box's top rounded to a full round with
its vertical edges rounded too. MitCad's chamfer then built the bevels
0.1 % smaller, which left a strip 0.003 wide of the underside in each
slot: the underside one face, the body 60 faces against the file's 61.

The patch records the pair where the second wall's line runs from the
first's end to its start (ApplyRides already takes a ride against the
line), and where the other stripes at the vertices bevel edges of the same
face (in mitcad#1883 they were the box's vertical edges, not the top's).
At the line's ends inside the face, the arcs' bevels on either side each
end at their own point where the corners cut the face off; those points
are recorded as 1340's part ride ends are, so that the arcs' contacts
touching there are no crossing and their points are made one.

On the file's own stored body before Chamfer1 (the OCCT lab's
`mitcadchamfsel`), the chamfer is built: valid, 61 faces, volume
494131.172 (the file's 494131.173), the underside in two faces of 346.361
and 34113.700 mm² (the file's 346.361 and 34113.701). Results and the lab
runs: [opencascade-patch-tests.md](opencascade-patch-tests.md#4161).

## Reports and tests

- 0140 to 0149: mitcad#240, mitcad#263 and
  `geometry/tests/test_chamfer_overflow.cpp`.
- 0380 and 0381: mitcad#263 and the rounded crease in
  `geometry/tests/test_chamfer_overflow.cpp`, which fails without either.
- 0480 and 0481: mitcad#263 and the post beyond a square plate in
  `geometry/tests/test_chamfer_overflow.cpp` (its turned plate fails
  without 0480, every seam in a gap without 0481); OCCT's
  boolean/volumemaker C5 C6 E4 E6 F7 F8 G2 failed with 0480's first form
  (mitcad#1879).
- 0530 and 0531: mitcad#263 and the fin whose side strip is narrower than
  its tip's chamfer in `geometry/tests/test_chamfer_overflow.cpp` (the
  chamfer's volume from its sections, cut by the foot's chamfer, swept
  along the edge).
- 1090: mitcad#1005 and `geometry/tests/test_chamfer_sharp_corner.cpp`
  (both ends of the bracket, either edge first, and the floor's whole top
  face: the corner within the bevels' reach and a few thousand triangles at
  most, the ends' volumes equal; one end fails without it).
- 1100: mitcad#1106 and `geometry/tests/test_dressup_takes_face.cpp` (the
  tray's corner with OCCT's chamfer and fillet alone fails without it; the
  tray's four edges at their size, the volumes exact, and the rounding
  along the outer wall after the chamfer).
- 1110: mitcad#1117 and `geometry/tests/test_dressup_takes_face.cpp` (the
  blind hole's rim chamfered and filleted 2 with OCCT alone, valid and
  with the exact volume, fails without it; the model's chamfer and fillet
  at their size, no info, the volumes within 1e-6).
- 1120: mitcad#1185 and `geometry/tests/test_chamfer_end_against_chamfer.cpp`
  (the plate's chain chamfered from one diagonal with OCCT alone: one
  contour of five edges, valid and closed, symmetric about the plate's
  plane, the volume removed pinned; it fails without the patch with
  `TopoDS_Builder::Add`. Through the geometry facade the same, and the
  diagonal with the two edges beyond it on the earlier chamfer's face, a
  corner of two chamfers, which a guide on past every end broke).
- 2306: mitcad#2306 and `geometry/tests/test_fillet_bench_cases.cpp`
  (`chamfer/octahedron-all-edges`, OCCT's chamfer alone and MitCad's
  Chamfer: the exact volume and area within 1e-6; both paths were known
  failures before the patch, the plate of every corner not done, and with
  the corner alone the test's reversed solid came out invalid with the
  volume 490.67) and
  `geometry/tests/port/p2306-corner-of-planar-chamfers-and-reversed-solid.cpp`
  (ctest geometry.port.2306: the octahedron chamfered as a forward and as
  a reversed solid, 26 planar faces, the exact volume and area within
  1e-9; a reversed box's edge and corner chamfered and the corner rounded
  as the box given forward).
- 2714: mitcad#2714 and
  `geometry/tests/port/p2714-hole-rim-under-a-notch.cpp` (ctest
  geometry.port.2714: the hole's rim under the notch with its seam at an
  end of the notch's arc, in its middle and inside the floor, plain and
  with the contours stopped at turns, each the body less the cone frustum
  exactly; the 1.49 chamfer as before) and
  `geometry/tests/test_chamfer_far_edge_touch_case.cpp` (the import's
  dumped 31-edge chamfer at once on a design's base: it builds, with the
  stored state's volume); the OCCT lab's case
  2714-hole-rim-under-a-notch.
- 2933: mitcad#2933 and
  `geometry/tests/port/p2933-chamfer-end-section-at-reflex-vertex.cpp`
  (ctest geometry.port.2933: the radius 9 arc's edge alone at 1, 1.5, 2
  and 3, a valid solid of eight faces and the prism less the integrated
  wedge; 0.5 still cut by the radius 5 arc's wall) and
  `geometry/tests/test_chamfer_two_region_extrude.cpp` (arc_edge_alone:
  MitCad's chamfer of that edge by name at 1 and 2 on the extrusion of the
  two regions and of the one region, valid, no note, the exact volume);
  the OCCT lab's case 2933-chamfer-end-section-at-reflex-vertex.
- 2993: mitcad#2993 and
  `geometry/tests/port/p2993-guide-straight-past-an-end-span-on-the-spines-extension.cpp`
  (ctest geometry.port.2993: the plate's start face and the opening's rim,
  in two orders, at 0.1, 0.3, 0.5 and 1, and the face at 2, with OCCT's
  chamfer alone: one valid solid, every edge bevelled, the volume of the
  bevels), `geometry/tests/test_chamfer_elliptic_opening.cpp` (MitCad's
  extrusion of the plate and Chamfer of its start face with the tangent
  chain at 0.3 and 1: valid, eighteen faces, both boundaries at the
  distance, the opening through, the volume) and
  `tools/cli/tests/chamfer_elliptic_opening.json` (cli.chamfer_elliptic_opening:
  the reported design's sketch rebuilt, chamfered at 0.3, edited to 1 and
  back); the OCCT lab's case 2993-elliptic-opening-start-face-chamfer.
- 3426: mitcad#3426 and
  `geometry/tests/port/p3426-chamfer-across-a-hole-beside-its-edge.cpp`
  (ctest geometry.port.3426: the outline of 30 with its holes chamfered
  1.5/0.75, 3.2/1.6 and 3.6/1.8, the outline of 2 with holes of 0.24, and
  the sphere's flat with holes and a round notch, with OCCT's chamfer
  alone: one valid solid, the chamfer of the body without the holes less
  the holes); the OCCT lab's case 3426-chamfer-across-holes-beside-the-edge.
- 3385: mitcad#3385 and `geometry/tests/test_overhanging_boss_words.cpp`
  (ctest geometry.overhanging_boss_words: the stress corpus' spline plate
  with a boss overhanging its rim by 0.000001 mm at the outline's closing
  point, the top's loop chamfered 0.4 across and 0.2 down through the
  facade: built, or refused in the words of where the kernel stopped,
  never the old guess).
- 3482: mitcad#3482 and
  `geometry/tests/port/p3482-square-notch-chamfer-on-a-fitted-outline.cpp`
  (ctest geometry.port.3482: MitCad's outline with the notch chamfered
  100/50 and 128/64 with OCCT's chamfer alone: one valid solid, the volume
  taken within 2e-3 of the bevel's triangle swept along the top's loop) and
  `tools/cli/tests/chamfer_square_notch_spline_past_its_walls.json`
  (cli.chamfer_square_notch_spline_past_its_walls: MitCad's own body
  chamfered 128/64, the volume of OCCT alone's result); the OCCT lab's
  cases 3428-square-notch-chamfer-on-mitcad-outline and
  3482-square-notch-chamfer-volumes-on-mitcad-outline.
- 4161: mitcad#4161 and
  `geometry/tests/port/p4161-slot-walls-bevelled-to-meet-between-arc-bevels.cpp`
  (ctest geometry.port.4161: a plate with a ring cut by three slots 3 wide
  standing under it, the underside's edges chamfered 1.5 with OCCT's
  chamfer alone: one valid solid, the underside in the disc of radius 10.5
  and the square less the disc of radius 16.5; at 1.4 one face as before)
  and `tools/cli/f3d-slot-bevels-meet-test.cmake` (cli.f3d_slot_bevels_meet:
  the reported design, Chamfer1 verified and its body with the file's 196
  faces); the OCCT lab's cases 4161-slot-bevels-meet (the file's stored
  body) and 4161-slotted-ring-under-a-plate.
