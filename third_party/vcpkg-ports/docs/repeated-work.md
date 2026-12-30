# Repeated work removed: 0006–0009, 0060, 0120, 0121, 1050, 1270, 1280–1284, 1680, 1690, 1691, 1696, 6072, 7270, 7296, 7807

These patches change no result (6072 none beyond rounding, and where two
points of a surface fit, the one nearer the point before). Each removes repeated work that made an
OCCT algorithm quadratic (or worse) in the edges or wires of a face or a
wire, which stored bodies with thousands of holes or long wires reach.
The same kind of bound for booleans on faces that run many turns is in
[multi-turn faces](multi-turn-faces.md) (0591 to 0593). Back to the
[port's README](../README.md).

## Overview

- **0006 to 0009** change no result: each removes repeated work that made
  an algorithm quadratic in the edges or wires of a face, which bodies with
  thousands of holes reach (mitcad#39, mitcad#72, mitcad#77, mitcad#79).
- **0060** changes no result either: it removes repeated work that made
  ShapeFix's repair of intersecting edges quadratic in the wires of a face
  (mitcad#60).
- **0120 and 0121** remove repeated work that made the checker quadratic in
  the wires or edges of a face (mitcad#119).
- **1050** reads a wire's edges into an array once in ShapeFix's search for
  intersecting edges of one wire instead of by number from the wire's
  sequence for every pair, which made healing a body with long wires grow
  with the cube of their edges (mitcad#642).
- **1270** keeps the open edges of a shell ShapeFix builds face by face
  instead of going through all of its edges after every face added, which
  made the face merge after a boolean quadratic in the faces of a large
  shell (mitcad#1273).
- **1280 to 1284** take the repeated work out of the union of many bodies:
  the stick vertices of each pair of faces found by an index instead of a
  scan of all interferences, the solid classifier's map of edge faces made
  only when it is read, a solid's face intersectors made beside each other,
  a face intersector classifying only the points in its range, and a new
  solid's edges mapped once for all its holes (mitcad#1279).
- **1680** sets up the classifier of each side face once for the hundreds
  of points the join of two stripes across a corner (0772, 0820) asks it
  about, instead of once per point (mitcad#1806).
- **1690** reads a blend's line by index in constant time; the
  approximation of a blend's surface walked the line's linked list at every
  evaluation (mitcad#1823).
- **1691** keeps the polyhedra of a face's surface for all the edges a
  boolean or an offset intersects with the face, instead of sampling the
  surface again for every edge (mitcad#1823).
- **1696** walks no guide past the spine's ends in a rounding's try over a
  narrow face's surface unbounded where its analytic pieces already refuse
  it, instead of walking and approximating those guides first and throwing
  them away (mitcad#1824, mitcad#2065).
- **6072** looks for a projected point near the one before it, and searches
  the whole surface only where none lies there: healing searched it for
  every point of an edge along a knot line of a C0 B-spline surface
  (mitcad#6072).
- **7270** reads a face's boundary once for all the contours rounded or
  bevelled on it, and compares contacts by their boxes before it projects or
  intersects them: a gear's two side faces picked whole took the edges of the
  face times its contours, and the pairs of contours (mitcad#7270).
- **7296** samples a curve once for all the pieces of a surface it is
  intersected with, instead of once for each piece, and finds a kept
  polyhedron by its bounds instead of going through all of them
  (mitcad#7296).
- **7807** finds the section of two offsets along a crease that turns before
  their faces are intersected, which it needs nothing of, and leaves the
  intersection out; and intersects two offset faces once, not once for each
  edge they share (mitcad#7807).

## 0006 to 0009: booleans and the checker

### 0006-shapeupgrade-unifysamedomain-seam-search-by-vertex

The face merge after booleans (`ShapeUpgrade_UnifySameDomain`) looks up the
edges it removed by vertex instead of going through all of them at each step
of a wire across a seam.

### 0007-brepcheck-analyzer-no-search-in-face

The checker (`BRepCheck_Analyzer`) no longer searches a face for each of its
own vertices and edges (`InContextOfAncestor`).

### 0008-brepcheck-wire-seam-edges-once-per-face

The checker finds the seam edges of a face once instead of once per wire for
the 2d closure check, and no longer searches the face for each of its wires
(`BRepCheck_Wire::InContextOfFace`).

### 0009-bopalgo-face-face-adaptors-once-per-face

The face/face intersections of a boolean build the surface adaptor of each
face (its UV bounds go through all its edges) once instead of once per pair
of faces (`IntTools_Context::SetSurfaceAdaptor`).

## 0060: ShapeFix's repair of intersecting edges

### 0060-shapefix-intersecting-edges-once-per-face

The repair of a wire's intersecting edges
(`ShapeFix_IntersectionTool::FixSelfIntersectWire`, once for each wire of a
face) applied the healing context to the whole face and went through all its
vertices for their largest tolerance. The face is applied with
`ShapeBuild_ReShape::ApplyAgain`, which gives the previous call's result and
status back while no replacement has been recorded since (that call recorded
none either: it rebuilt nothing), and the largest tolerance is looked up
only for a wire with edges that may cross, before anything changes. The
repair of intersecting wires (`FixIntersectingWires`) lists the edges of the
second wire of a pair only when the boxes of the two wires meet. The healing
context's class gets members (code built against the port's headers must be
rebuilt with them).

## 0120 and 0121: the checker on bodies with thousands of holes

The patches 0120 and 0121 change no result either: they remove repeated
work that made the checker (`BRepCheck_Analyzer`) quadratic in the wires
or edges of a face, on stored bodies of thousands of holes (mitcad#119).

### 0120-brepcheck-face-wire-boxes-of-conics-past-their-range

The check of how a face's wires lie inside one another
(`BRepCheck_Face::ClassifyWires`) skips pairs of wires whose UV boxes do not
meet, but gave up a wire's box when an edge's range reached past its
p-curve's own parameters, which circles and ellipses of stored bodies do by
a rounding error (an arc ending at 2π + 4 · 10⁻¹⁵): every pair of such wires
was classified (8.6 million on a face of 2 929 holes, 3.5 s). A circle's or
an ellipse's box is now the conic's over the edge's range.

### 0121-brepcheck-shell-orientation-edges-listed-once-per-face

The shell's orientation check (`BRepCheck_Shell::Orientation`) searched each
face at each edge for the edge; a face of 64 edges or more now lists the
orientations of its edges once (9.6 s → 0.1 s on a shell whose two faces
hold 23 428 edges each).

## 1050: ShapeFix's search for intersecting edges of one wire

The patch 1050 also comes from mitcad#642: after 1040 the larger part of
healing the bin's large stored bodies went to the search for intersecting
edges of one wire.

The patch 1040 is in [booleans and the face merge](booleans-and-face-merge.md#1040-shapeupgrade-unifysamedomain-signed-angle-to-a-reversed-axis).

### 1050-shapefix-self-intersecting-wire-edges-read-once

`ShapeFix_IntersectionTool::FixSelfIntersectWire` reads edge num1 and edge
num2 of the wire for every pair of numbers, by number from
`ShapeExtend_WireData`'s `NCollection_Sequence`, whose access walks node by
node from the place read last: each pair walked about twice the distance
between the two numbers, and half the stack samples of healing the bodies
stood in that walk. The edges are read into an array in one walk and taken
from it; the fixes change the wire only for a pair whose edges intersect,
and the array is read again after such a pair, so the fixes see the same
edges as before.

## 1270: ShapeFix's orientation of a large shell's faces

### 1270-shapefix-shell-closed-shell-found-as-faces-are-added

`ShapeFix_Shell::FixFaceOrientation` (its `GetShells`) builds a shell
face by face. Where more than two faces share an edge (its multi-connex
mode) it tested after every face added whether the shell had closed, with
`BRep_Tool::IsClosed`, which goes through every edge of the shell. The face
merge after a boolean (`ShapeUpgrade_UnifySameDomain::UnifyEdges`) runs it
on each shell whose faces it changed: on the union of a machine's 257
bodies, one shell of 8 800 faces, 22 of 25 stack samples of the 14 s merge
stood in those tests. The edges used an odd number of times (as `IsClosed`
toggles them) are kept in a map as the faces are added; the shell is closed
when it has an edge that counts and none is left over, the same test, and
the map is emptied with each new shell.

## 1280 to 1284: the union of many bodies

The union of a machine's 257 bodies (mitcad#1279: after mitcad#1278 one
union of all, 17 s on a 32-core workstation) spent most of its single-threaded time in three places,
which stack samples of every thread showed: the stick vertices of each
pair of intersected faces (about 1.4 s), the placement of the result's
cavities in `BOPAlgo_BuilderSolid` (about 3.5 s) and the checker's test of
the solid's shells in `BRepCheck_Solid` (about 3.5 s). The last two were
mostly the solid classifier, on a solid of 8 800 faces: the map of its
edges' faces made for every point, and the loading of the solid. With the
five patches the union takes 12.9 s, with the same result (the same
solids, shells, faces and volume); the design's Combine in `mitcad-cli
info --timings` 13.7 s instead of 19.4 s, its peak 1.48 GB instead of
1.73 GB.

### 1280-bopalgo-stick-vertices-of-face-pairs-by-an-index

`BOPAlgo_PaveFiller::GetStickVertices` gives the vertices of the VV, VE,
EE, VF and EF interferences between the sub-shapes of two intersected
faces. It went through every such interference of the operation for every
pair of faces, in `MakeBlocks` and again in `PostTreatFF`: quadratic in
the interferences. The two loops now read an index of the interferences
by the shapes they join, made once (and made again when the interferences
or the shapes have grown since), and find a pair's interferences from the
sub-shapes of its two faces. Their vertices are added in the order of the
scan (by kind, then by index), so the maps filled, whose order of
iteration later steps follow, are the same. `GetStickVertices` itself is
unchanged.

### 1281-brepclass3d-edge-faces-mapped-only-where-the-line-meets-an-edge

`BRepClass3d_SClassifier::Perform`, which classifies a point against a
solid, mapped every edge of the solid to its faces for every point, though
the map is read only where the line through the point passes through an
edge. Against the union's solid, making and freeing that map was most of
each classification. It is now made the first time it is read.

### 1282-brepclass3d-face-intersectors-made-beside-each-other

`BRepClass3d_SolidExplorer::InitShape` (a classifier's loading of a solid)
makes an intersector for each face, which samples the face's surface; the
union's solid is loaded several times (the builder's classification of its
shells, its placement of the cavities, the checker). The intersectors are
now made beside each other (`OSD_Parallel`, from 64 faces on) and bound to
the faces in the faces' order, as before.

### 1283-intcurvesface-only-points-in-range-classified

`IntCurvesFace_Intersector::InternalCall` classified every point where a
line meets a face's surface in the face and only then kept those in the
segment's range. A classifier's segment meets the surfaces of most faces
of a large solid outside its range. Only the points in the range are now
classified, and a face with none is left at once; the points kept are the
same.

### 1284-bopalgo-buildersolid-solid-edges-mapped-once-for-its-holes

`BOPAlgo_BuilderSolid::PerformAreas` tests each hole shell whose box meets
a new solid's box for whether it lies in the solid (`IsInside`), and
mapped all the solid's edges for every such hole. They are now mapped once
for all the holes tried in the solid. 1283 and 1284 together took 0.4 s
off the union.

Not patched: a box test of a hole's shell before the checker classifies
another shell's point against it (`BRepCheck_Solid`; a point outside the
box of a cavity is outside the cavity) changes a result. OCCT's classifier
fails (it reports a rejected line, which counts as out) on a point of one
of the union's cavities that lies in the plane of the bottom faces of two
other cavities 300 mm away, so the checker finds the union with merged
faces invalid ("a sub-shape not in the shape") and the union is taken as
OCCT left it (8 721 faces). With the box test the merged union is valid
and taken (7 458 faces, 0.26 mm³ less), and the union took 1.5 s less,
mostly because the union as OCCT left it was then not checked.

## 1680: the join of two stripes across a corner

### 1680-chfi3d-corner-join-face-classifier-set-up-once-per-face

`ChFi3d_Builder::JoinAcrossCorner` (0772, 0820) walks one blend over a
corner of the solid and finds where its contact on the side faces leaves
the one face and comes onto the other: it classifies the contact's points
in 400 steps from the middle of the first stripe's piece, then bisects
each change in 50 steps. Every point was classified with a new
`BRepClass_FaceClassifier(F, P, Tol)`, which computed the face's parameter
bounds again from its edges' p-curves, set up the projection on its
surface again (`Extrema_ExtPS`: for a B-spline surface the grid of its
samples, up to a thousand parameters a direction on a thread's face since
patch 0593, evaluated at the first point) and made the explorer of its
edges again. Each face now has its bounds, its projection and its
explorer set up once (`gapFaceStates`), and each point is projected and
classified with them: the same bounds and tolerances, the nearest
projection classified against the face's edges by the same classifier, a
point without a projection out, so the answers are those of a classifier
made for the point.

On the threaded design of mitcad#1801, whose edit (a chamfer's distance)
recomputes a fillet that joins two stripes across a corner beside the
thread, the fillet took 2.7-3.4 s instead of 3.1-3.9 s and the edit
4.8-6.2 s instead of 5.3-6.7 s (four pairs of runs, the old and the new
library at the same time). What is left of the join is the classification
of each point against the face's edges itself (the line from the point
intersected with the thread's helical p-curves), about a sixth of the
edit.

## 1690 and 1691: a blend's line, a face's polyhedra

Both from the three slowest geometry tests (mitcad#1823), profiled with
stack samples.

### 1690-brepblend-line-points-read-by-index-in-constant-time

A blend's line (`BRepBlend_Line`, the points a fillet's walk found) held
its points in an `NCollection_Sequence`, whose access by index walks its
linked list from the place read last. The approximation of the blend's
surface (`BRepBlend_AppFuncRoot::SearchPoint`, under
`Approx_SweepApproximation`) finds the points around each parameter it
evaluates by a bisection over the line, reads the line's middle point for
a ball that stays put (mitcad#1412) and inserts the points that took long
to solve, so every evaluation walked the line several times over. Rounding
the window sills of a ring wall away (`geometry.fillet_consumed_strip`),
whose blends the approximation cuts into many pieces, spent 90 % of its
stack samples in `NCollection_BaseSequence::Find`. The line now holds its
points in a `std::deque` of their own allocations: a point is read by index
in constant time, keeps its address while others are added or removed
elsewhere (as a sequence's node did), and the line's order, contents and
range checks are those of the sequence.

The fillet of that test took 23 s instead of 514 s on a Linux workstation
(the old and the new library at the same time), its result written as
BRep the same byte for byte. What is left of it is the approximation's
own work: each evaluated section solved by Newton's method
(`math_FunctionSetRoot` on `BlendFunc_ConstRad`), at the many points of a
blend whose two contacts meet at the wall's middle.

### 1691-intcurvesurface-surface-polyhedra-made-once-per-face

The intersection of an edge with a face in a boolean
(`IntTools_BeanFaceIntersector::ComputeAroundExactIntersection`) asks
`IntCurveSurface_HInter` where the edge's curve meets the face's surface;
for a surface that is neither a plane nor a quadric, HInter samples each
piece of the surface into a polyhedron (up to 40 × 40 points and their
derivatives, with its deflection; a B-spline surface's own samples) for
every curve. A face meets many edges in a boolean or an offset, so its
polyhedra were made again for each. `IntCurveSurface_HInter` gets
`Perform(Curve, Surface, Polyhedra)`: the same steps as `Perform(Curve,
Surface)`, with the polyhedron of each piece taken from `Polyhedra` where
it was made before for the same bounds and kept there where it is made
now; `IntTools_Context` keeps each face's polyhedra
(`CurveSurfacePolyhedra`) for the bean intersector. The same polyhedra
give the same intersections.

The 28 closed offsets of lofts of `geometry.offset_loft_circle_seam_lean_in`
(each a boolean of its offset faces per pair) took 68 s instead of 92 s
(the old and the new library at the same time), all 28 results the same
byte for byte as BRep. What is left of an offset is OCCT's own work:
the face/face intersections and, for the edge merged across a tangent end
(patch 1190), its curves projected on both faces and their tolerance
found by a global search (`GeomLib_CheckCurveOnSurface`).

## 7296: a curve against a surface of many pieces

### 7296-intcurvesurface-curve-sampled-once-for-a-surface-of-many-pieces

`IntCurveSurface_HInter` takes a surface apart where it is not C2 and
intersects the curve with one piece after another
(`IntCurveSurface_InterImpl::PerformBounds`). For each piece it made the
curve's polygons again: the curve sampled on each of its own C2 intervals
(`SamplePars`, which evaluates it many times over to thin the samples out),
though none of that depends on the surface. The offset of a cubic B-spline
surface with simple knots is only C1 at them, so it has a piece for each knot
span: the offsets of a loft's sides had some thousand each. The polyhedra 1691
keeps were also looked up in a list, once per piece and interval, which grows
with the square of the pieces.

The curve's polygons are now made once, when the first piece asks for them,
and shared by the pieces (`CurvePolygons`), with and without kept polyhedra;
`Polyhedra` finds its own by a hash of the bounds. The same polygons and
polyhedra give the same intersections. The hidden line intersector
(`HLRBRep_InterCSurf`), which shares the templates, works as before.

The shell of a loft with 6 faces, 1 mm inside, whose sides are bicubic
B-splines of 58 x 22 and 6 x 22 spans, took 6.5 s instead of 44.3 s on a
check machine, its volume the same to every printed digit: 74 of 100 stack
samples had been in `SamplePars` and 13 in the list. A denser model of the
loft (degree 9 across, 72 spans along) took 9.4 s. MitCad's own shells of
such a loft (`geometry.shell_loft_blunt_to_sharp_edge`) took 19 to 47 s in
two checks, those of the reported design 39 to 44 s; the report's shell had
been stopped after 300 s. What is left is the
offsets' own polyhedra, once per piece, and `GeomLib_CheckCurveOnSurface`.

## 7807: the section along a crease that turns

### 7807-brepoffset-section-along-a-turning-crease-before-the-walk

`BRepOffset_Tool::Inter3D` gives an edge the section of its two faces' offsets.
It ran the pave filler on the two enlarged offset faces, and that was nearly all
of the time of a shell on a tube lofted into a stadium, in two ways for nothing:

- Port patch 6146 finds the section of the offsets of a crease that turns from
  concave to convex, or runs on into one that turns, along the crease itself
  ([a crease turning inside its edge](offset-crease-turning-2418.md)), and uses
  none of the filler's pieces. The filler ran first all the same. `Inter3D` now
  looks along the crease first, by the same functions with the same arguments,
  and intersects the faces only where that finds no whole section.
  `JoinCreaseAcrossInnerTangency` does its first part (along the crease) without
  the walk's pieces and its second (the pieces joined across the tangencies) with
  them, so that neither is computed twice.
- The edges of a rim that is split at its turns, or at a seam, have the same two
  offset faces, and the filler ran again for each of them. One offset
  (`BRepOffset_Tool::PairsKept`) now keeps a run and takes it for the next edge.

A run is taken again only where the filler would do the very same: all it reads
of the faces is identical (the surfaces, the edges and vertices, their curves,
ranges, points and tolerances), and the run changed nothing of that. One that
widened the faces' tolerances is not kept. Each edge gets vertices and edges of
its own from it (`BOPDS_DS::ReplaceShape`), as `Inter3D` gives them curves on the
faces and wider tolerances. `BRepOffset_Tool::ThreadWorkCounts` counts the
creases asked for and walked, and the pairs of faces asked for and intersected.

OCCT lab (29.12.2026), case `7807-turning-creases-without-the-walk`, the same
walls with and without the patch; the seconds are of the offset with the wall's
volume and check, one run each:

| Tube, centres from the axis, wall | Join | Without | With |
|---|---|---|---|
| 50, 90, 2 mm | Sharp | 1.08 | 0.75 |
| 46.8, 90, 1 mm | Sharp | 1.09 | 0.59 |
| 46.86, 90, 1 mm | Sharp | 1.05 | 0.91 |
| 50, 90, 2 mm | Rounded | 0.54 | 0.26 |
| 50, 90, 1 mm | Rounded | 0.77 | 0.32 |
| 50, 60, 2 mm | Rounded | 0.78 | 0.38 |
| 45, 45, 1 mm | Rounded | 0.82 | 0.38 |

The first body Rounded asks for 10 pairs of faces, 3 different ones, and 5 are
intersected: two again, as the first run had widened the faces' tolerances.

The lab's shared set (`cases --ready`, 547 cases, against the chain without the
patch): none differs. OCCT's offset, blend and chamfer groups (2760 cases): none
fixed, none broken, none changed; 1351 the same, 169 failing both ways, 1240
skipped.
## 1696: a rounding's try over a narrow face

### 1696-chfi3d-narrow-face-try-refused-by-its-analytic-pieces-walks-no-guide-past-the-spine

A rounding whose contact leaves a narrow face B across a concave crease
is tried again over B's surface unbounded (`ChamferOverNarrowFace`,
patches 0531 and 0940) and then cut by the faces beyond B
(`ChamferCutByFacesBeyond`); where the cut is refused, the stripe is
computed again as before. The try made its analytic pieces
(`PerformSetOfKPart`), walked the rest (`PerformSetOfKGen`) and only then
asked the cut, whose first step refuses any piece within the spine that is
not walked and whose contact on B leaves B or comes back into it. The walk
leaves the analytic pieces as they are, so that refusal was known before
the walk.

Rounding the window sills of a ring wall away
(`geometry.fillet_consumed_strip`) tries each of its ten roundings so: the
analytic torus's contact on the floor reaches the pillars' half-round ends,
and the walk past the spine's ends runs on over the unbounded plane until
the guide's normal plane grazes the wall, where the sections slide along
the wall while the guide barely moves. The approximation of those pieces
cut each into up to 5000 segments and still missed its tolerance, about
90 % of the fillet's time in stack samples, all of it thrown away. Where
the analytic pieces refuse the try
(`ChFi3d_NarrowCutRefusedByAnalyticPieces`, with the same samples and the
same test of a walked piece as the cut's first step), its guides past the
spine's ends are not walked (`ChFi3d_NarrowNotPast`, read by
`PerformSetOfKGen`): such a guide leaves the builder done, walked or
failed, and so does the guide left out. The fillet takes about 3 s instead
of 21 to 34 s, its result written as BRep the same byte for byte; OCCT's
blend and chamfer DRAW cases (754) give the same status and results.

The guides within the spine are still walked. What they leave goes on to
the stripe computed again: on a reported design (`ui-fillet-chain-remark`)
each try's walk from the spine's start failed at once, and the builder's
done flag that failure left false was not set again by the stripe
computed again from analytic pieces alone, so that stripe counted as
failed and the rounding was made otherwise, the end face it meets in five
pieces that later features name. The first version of this patch (of
18.11.2026, dropped for 0.67.0-rc4) did not walk the try at all, left the
flag set and the end face whole, and the design's features after the
rounding failed (mitcad#2065).

## 6072: a point projected from the one before

### 6072-shapeanalysis-next-point-searched-near-the-one-before-first

`ShapeAnalysis_Surface::NextValueOfUV` finds a point's parameters on a
surface from the point before's by Newton's method. On a B-spline surface
that is C0 in a direction it did not try from a point on one of that
direction's knot lines, and called `ValueOfUV`: the distances to a grid of
the whole surface, and a minimisation from each of its local minima. A
surface whose knots have the degree's multiplicity counts as C0, also
where it is smooth, and its border lines are knot lines, so an edge along
one paid that for every point. A step whose Newton failed paid it too.

- `NearValueOfUV` (new) goes down to the nearest point of the surface
  around given parameters: tangent-plane steps within the surface's bounds,
  each halved until it comes nearer. It crosses and follows creases, and
  ends on the border for a point beyond it. On a B-spline surface, where
  that ends farther than the precision away (a crease sharper than a right
  angle can send it down the wrong side), it starts again from the middles
  of the nearest three of the knot spans around.
- `NextValueOfUV` takes its point where it called `ValueOfUV`, when it lies
  within the precision, or twice the distance of the point before (an edge
  running beside the surface; at most 100 precisions and `maxpreci`), or
  within the new argument `nearpreci`. Otherwise it searches the whole
  surface as before.
- `ThreadStepCounts` counts the calling thread's steps, those found near,
  and the whole searches by their reason. The stored body builder prints
  them in a body's `build_steps`.

`ValueOfUV` itself is unchanged: an edge's two ends are still found by a
search of the whole surface.

## 7270: many contours on one face

### 7270-chfi3d-many-contours-on-one-face-without-repeated-work

Every edge of both side faces of a spur gear with 34 teeth (410 edges, 138
contours: a side face has 205 edges) rounded with 0.75, or bevelled with 0.4.
A profile of the build in the OCCT lab (27 December 2026, a sample every 4 ms
of processor time; also of the edges on a quarter and a half of the turn, the
gear the same):

| What the build did | Rounding | Bevel | Half to whole |
| --- | --- | --- | --- |
| the side face's point classifier made anew for each contour (`BRepTopAdaptor_TopolTool`) | 17.3 % | 26.0 % | ×2 |
| 64 points taken of every arc of the face at each step of a walk (`BRepBlend_StepOverCut`) | 21.6 % | 21.1 % | ×2 |
| every contact projected on every edge of the face (`ChFi3d_ContactsAlongFaceEdges`) | 7.8 % | 8.1 % | ×2 |
| pairs of contacts: the same line (`sameContact`) | 7.4 % | 7.2 % | ×4 |
| pairs of contours: overlapping (`OverlappingStripes`) | 6.5 % | 6.9 % | ×4 |
| pairs of contacts intersected (`ChFi3d_StripeEdgeInter`, `crossPartOfTheWay`) | 4.3 % | 3.8 % | ×4 |
| pairs of contours' ends (`ChFi3d_JoinAcrossNotches`) | 1.8 % | 1.9 % | ×4 |

So two thirds of the rounding and three quarters of the bevel grew with the
square of the edges: the first three with the contours times the edges of
their face, which is the square where the face's own edges are the contours,
the others with the pairs of contours.

- `BRepTopAdaptor_TopolTool::SharedFaces` (new): while the stripes are
  computed, the tools on a face of the body share its classifier (one for each
  tolerance) and its arcs' polygons. Faces that are not the body's own are not
  shared, and the sharing is the calling thread's alone.
- `BRepBlend_StepOverCut` takes the shared polygons, and only those whose box
  the step reaches. Tools that give other arcs than the face's are asked for
  them as before.
- `ChFi3d_FaceEdges` (new) keeps the boxes of a face's edges and of the
  contacts. A projection, an intersection or a comparison is made only where
  the boxes, enlarged by the tolerance asked for, leave it a result other than
  "apart". A curve without an exact box counts as near.
- `ChFi3d_JoinAcrossNotches` reads the vertices of the contours' ends, and
  whether an arc's faces are tangent, once.
- `ChFi3d_Builder::ThreadWorkCounts` (new) counts the calling thread's edges
  asked about and projected on, pairs of contacts asked about and near, and
  classifiers and polygons asked for and made.

The results are the same, to the last digit printed of the volume:

| Edges | Rounded, before | Now | Bevelled, before | Now | Faces and volume, both ways |
| --- | --- | --- | --- | --- | --- |
| 102 | 3.3 s | 1.6 s | 2.9 s | 0.8 s | 313, 19266.6344; 313, 19273.2566 |
| 204 | 6.4 s | 2.3 s | 5.8 s | 1.5 s | 411, 19248.8657; 411, 19261.4510 |
| 410 | 14.3 s | 4.8 s | 13.0 s | 3.6 s | 617, 19203.4045; 617, 19231.2946 |

Of 342338 edges asked about for the 410, 1052 are projected on (1100 for the
bevel), of 299202 pairs 10401 are near (10075), and 347 classifiers and sets
of polygons are made for 1364 asked for (1568). The near pairs still grow with
the square of the teeth, the tips' contacts lying on one circle; comparing them
takes 0.3 % of the build.

What is left grows with the edges: the corners between two contours (20 % of
the rounding), the analytic pieces cut at the face's border, and the walks
round the corners.

Against the chain without 7270, the lab's set for a finished patch (569 cases:
the 30 base cases and 539 that touch the change) has no difference, and of
OCCT's blend and chamfer groups (754 cases) none is fixed, broken or changed:
672 the same, 35 failing both ways, 47 skipped both ways.

## Reports and tests

- 0006 to 0009: the reports mitcad#84 (0006), mitcad#90 (0007), mitcad#91
  (0008) and mitcad#92 (0009).
- 0060: mitcad#60 and `geometry/tests/test_shapefix.cpp`, whose expected
  results are OCCT's without the patch.
- 0120 and 0121: mitcad#119 and `geometry/tests/test_large_bodies.cpp`,
  whose statuses are OCCT's without them.
- 1270: mitcad#1273, the union of the reported design of GitHub #133 (its
  results were the same without the patch; only its time changed).
- 1280 to 1284: mitcad#1279, the same union (the same results, 17 s → 12.9 s),
  and the boolean, fillet and chamfer tests of `geometry`
  and `core.model.features-solid`, whose results are OCCT's without them.
- 1680: mitcad#1806, the reported threaded design of mitcad#1801 (its
  bodies and timeline the same, `mitcad-cli info --json` byte for byte),
  and the fillet and chamfer tests of `geometry`, whose results are OCCT's
  without it.
- 1690 and 1691: mitcad#1823, `geometry/tests/test_kernel_repeated_work.cpp`
  (the line's order and addresses through appends, prepends, inserts and
  removals; the curve/surface intersections with and without kept
  polyhedra on a B-spline surface and a surface of revolution), and the
  ctests `geometry.fillet_consumed_strip` and
  `geometry.offset_loft_circle_seam_lean_in`, whose results are OCCT's
  without them.
- 7296: mitcad#7296,
  `geometry/tests/port/p7296-curve-sampled-once-for-a-surface-of-many-pieces.cpp`
  (how often a curve is sampled, on a surface of one piece and of 400), and
  the ctests `geometry.shell_loft_blunt_to_sharp_edge.wall_1` and
  `.wall_0_8`.
- 7807: mitcad#7807,
  `geometry/tests/port/p6146-crease-turning-on-a-crowded-section.cpp`
  (`geometry.port.6146`: the walls' volumes as before, fewer creases walked than
  asked for and fewer pairs intersected than asked for; the counters are the
  patch's, so the test does not compile without it), and
  `geometry.shell_round_to_stadium`.
- 1696: mitcad#1824, mitcad#2065,
  `geometry/tests/test_fillet_consumed_strip.cpp` (the same result, the
  fillet within 15 s), and the dressup, fillet,
  chamfer and port ctests of `geometry`, whose results are OCCT's without
  it.
- 6072: mitcad#6072,
  `geometry/tests/port/p6072-next-point-searched-near-the-one-before-first.cpp`
  (steps along a knot line and the border of a C0 surface against whole
  searches in the same process, creases, far points), and
  `geometry/tests/test_brep_import_walked_curves.cpp` (a stored body's
  walk along such lines without a whole search).
- 7270: mitcad#7270,
  `geometry/tests/port/p7270-gear-side-faces-work.cpp` (geometry.port.7270:
  the gear's rounding and bevel, their faces and volumes as without the patch,
  and bounds on the counted work; the counters are the patch's, so the test
  does not compile without it).
