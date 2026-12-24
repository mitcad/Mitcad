# Booleans and the face merge: 0110, 0220, 0360, 0590, 0680, 1040, 1285, 1695, 2170, 2284, 2384, 2623, 2934, 2979, 3382, 4527, 6132

OCCT's face merge after booleans (`ShapeUpgrade_UnifySameDomain`) and the
boolean's wire splitter, and the volume integration that measures a
boolean's result (2284). The face merge's speed-ups are 0006 in
[repeated work](repeated-work.md) and 0592 in
[multi-turn faces](multi-turn-faces.md). Back to the
[port's README](../README.md).

## Overview

- **0110** keeps a chain of B-spline edges whose curves cannot be
  concatenated as its edges instead of ending the whole merge with an
  exception.
- **0220** lets the face merge after booleans merge two faces of one
  cylinder whose seams lie half a turn apart (mitcad#284).
- **0360** orders the edges that leave a vertex tangentially to each other
  about it when a boolean splits a face (mitcad#235).
- **0590** gives up a merged face's wire that repeats itself over the same
  seams instead of building it without end (mitcad#235).
- **0680** merges a ring of cylinder pieces cut through from end to end,
  which reaches round the whole period without winding round it, into one
  face without a seam (a spiral stair's slabs, treads and helical
  stringers, mitcad#400).
- **1040** lets the face merge after booleans move the faces of a cylinder
  whose axis points the other way onto the reference face's parameters by
  the signed angle between their X directions, which left a bin's corner cut
  by an extrusion going down in faces built separately with seams used
  once, an invalid result (mitcad#642).
- **1285** classifies a point along fixed lines when the solid classifier's
  segments to the faces have all run out, instead of counting it as
  outside; the checker took a cavity of a face-merged union for lying
  outside another, and the union was kept unmerged (mitcad#1280).
- **1695** stops the decomposition of a walking intersection line at the
  faces' boundaries from reading a point past the line's ends, which
  crashed a boolean in a release build (mitcad#1819).
- **2170** lets the wire splitter tell apart the two points of a vertex
  that a face's edges meet a period apart, with no closed edge there:
  the union of a reported design's finned rods with a ring and
  triangles left faces closed in space but not in the face's parameters,
  an invalid union (mitcad#2170).
- **2284** lets the volume and area integration (`BRepGProp_Gauss`)
  integrate across the joints of each face's loop of pcurves, where two
  pcurves meet at their vertex within its tolerance but apart along v,
  and the volume integration integrate the ribbon from each edge's curve
  on a face to its 3D curve: a reported ring's common with a union
  measured a volume that moved by 4.1e-6 relative with the point it was
  integrated about (mitcad#2284).
- **2384** puts a walking intersection line's end on a surface's boundary
  within a room that grows with a parameter range longer than a full turn:
  the section of a loft's side parametrized by arc length with its mirror
  image stopped 4.2 micrometres below the top, where the two sides are
  tangent, and the union of the loft with its mirror image kept the loft
  alone (mitcad#2384, GitHub mitcad/Mitcad#641).
- **2623** lets the face merge join faces across the edge where their
  surface closes on itself without being periodic: it bounds and trims the
  periodic B-spline it made of the surface, not the surface itself, past
  whose bounds the trim reached (a tab joined into a shelled bowl: "V
  parameters out of range", and the boolean's result was kept unmerged),
  and it makes a B-spline periodic on a copy, not on the surface the input
  shares (mitcad#2623, follow-up of mitcad#2538).
- **2934** keeps, at the end of a walking intersection line that lies at a
  pole on a seam, the other surface's parameter where the line runs to
  instead of the arbitrary one a projection onto that surface's pole
  gives: two bowls revolved about perpendicular axes, their apexes and
  poles at one point, were split wrongly and the fuse kept one bowl, the
  cut the target, the common part nothing (mitcad#2934, GitHub
  mitcad/Mitcad#914).
- **2979** handles crossings near the vertex where a closed edge closes
  (an outline of one closed spline): the search of an intersection's
  points on a face's boundary arcs also looks for two roots hidden next to
  an arc's end, an
  edge/edge crossing is kept apart from an edge's end by that edge's own
  parameter resolution, and a point next to a closed edge's vertex is
  classified inside the face: a notch cut and a boss joined at a spline
  plate's closing point left no body or the hollow's walls alone, a pad
  and a tangent boss joined there stayed apart (mitcad#2979, mitcad#2980).
- **3382** builds cuts whose tool runs along a face's seam within
  tolerance: pieces of two edges bounded by a vertex the face/face step
  made are one edge where they coincide, and an edge/face crossing beside
  a seam is inside the face unless it lies within tolerance of the face's
  boundary in 3D: a hole leaving a 1e-7 mm wall on a rounded cylinder's
  seam and a notch across a spline plate's closing point were invalid
  (mitcad#3382, after mitcad#3157).
- **4527** lets the face merge after booleans move the faces of one cone
  whose surfaces have their origins at different places on the axis onto
  the reference face's parameters along the cone's slant line, not along
  its axis: a gear chamfered by a full Revolve Cut whose chamfer line a
  reference line split got each tooth's chamfer merged with its boundary
  1.16 mm off its edges, edges with tolerances longer than themselves, 3 %
  of the volume missing and the shaded chamfers open at the tooth tips
  (mitcad#4527, GitHub mitcad/Mitcad#1578).
- **6132** keeps an open edge that lies whole within its own vertex in the
  outline of the face a boolean splits: a pocket's wall beside the hairline
  strip where the floor's closed chain of roundings meets its start could
  not be cut at all, the body was lost (mitcad#6132).

## 0110: a chain that cannot be concatenated

The patches 0110 and later change OCCT's face merge after booleans
(`ShapeUpgrade_UnifySameDomain`).

### 0110-shapeupgrade-unifysamedomain-chain-not-concatenated

A chain of B-spline edges whose curves cannot be concatenated (the end of
one lies farther from the start of the next than the tolerance of the vertex
between them, which `GeomConvert::ConcatC1` refuses with "Courbes non
jointives") stays as its edges, as chains of other curves that cannot be
merged do (`MergeSubSeq` returns false). Before, the exception ended the
whole merge, and a join whose boolean had given a valid result failed
(`BRepAlgoAPI_BuilderAlgo::SimplifyResult`).

## 0220: seams half a period apart

The patch 0220 makes the `.f3d` import's replay keep one face where the
files have one (mitcad#284).

### 0220-shapeupgrade-unifysamedomain-seams-half-a-period-apart

A join of two coaxial cylinders of one radius, one on the other, leaves two
faces of one cylindrical surface with their own seams. The face merge after
the boolean removes the seams and the circle between the faces and builds
the merged face's seam again from the removed edges
(`ReconstructMissedSeam`); a removed edge that ends at the current vertex
was judged by its far end, taken when that end lay more than half a period
from the current point and dropped when less. Where the seams lie half a
turn apart, the half circle between them ends exactly half a period away:
neither test took it, and the faces stayed apart (a revolution joined onto
an extruded cylinder; the files' bodies have one face). On a surface
periodic in one direction the edge is now turned to start at the current
vertex first and its own end there is compared.

## 0360: the wire splitter at tangent edges

The patch 0360 lets a boolean split a face where two of its new edges
leave a vertex tangentially to each other (mitcad#235).

### 0360-bopalgo-wiresplitter-tangent-edges-measured-at-one-distance

The wire splitter (`BOPAlgo_WireSplitter`) orders the edges at each vertex
by their directions, each measured at a step of its own from the vertex: on
a circle about sqrt(2 R tol) away, on a B-spline a step of its parameter,
often a tenth of that distance. A counterbore cut through an internal thread
whose crest lies on the hole's circle splits its end face by the circle and
by the thread's section, which leaves the circle tangentially: the circle,
measured farther out, had turned more than the section beside it though the
section turns faster, the two came out in the wrong order, and the face
between them came out with a negative area; the cut left the body empty (a
part's counterbores through threaded holes). Edges within 0.1 radians of
each other at a vertex are now measured again by the chord to their points
at one distance from it (`RefineTangentAngles`).

## 0590: a wire repeating itself

The patch 0590 comes from threads whose turns meet in one edge, as the
bodies stored in files have them (mitcad#235):

### 0590-shapeupgrade-unifysamedomain-wire-repeating-itself-given-up

The face merge builds a merged face's wires edge by edge and, where no edge
left goes on from the current vertex, takes a removed seam there
(`ReconstructMissedSeam`). The seven pieces of a cylinder cut by the helix
and the lines along the axis where a thread's turns meet in one edge (the
threaded part intersected with the thread's crest cylinder past a blind
bore's bottom) sent the wire back and forth over the same removed edges
without end, until the memory was gone. A wire runs along each edge left at
most once and each removed edge at most twice; past that count it is given
up as when no next edge is found, and the faces stay unmerged (mitcad#235).

## 0680: faces round a period without winding

The patch 0680 comes from a spiral stair's join of its slabs, treads and
helical stringers (mitcad#400):

### 0680-shapeupgrade-unifysamedomain-faces-round-a-period-without-winding

The face merge takes faces on a surface periodic in u, none of them with a
seam, whose u reach round the whole period to wind round the surface, and
builds their union's wires with seams reconstructed from removed edges
(`ReconstructMissedSeam`). The rim of the stair's slabs, split by the
sketch's lines into 80 pieces each, is cut through from its bottom to its
top by the treads' inner sides rising on it step by step, or by a helical
stringer's band along it: what is left reaches from one side of the cut
round to the other, the whole period, without winding round the cylinder.
Built with seams, the merged face used an edge with two pcurves on its
surface once (`BRepCheck_InvalidMultiConnexity`) and left pieces of the rim
under it; the result was invalid, the union was computed again without the
merge (twice the time), and kept a thousand pieces of the rim, which every
later boolean met. `IntUnifyFaces` now first follows the contours of the
merged face's edges, moving each pcurve by whole periods onto the end of the
one before it (`RelocateContoursNotWinding`); when each contour closes in 2d
and each hole lies inside the outer contour at one place, the face is built
without a seam, its pcurves spanning more than the period, on a copy of the
surface (as faces covering less than the period are built on a trimmed one).
A contour that winds round the surface, a vertex with more than one way on,
a hole that cannot be placed or a surface periodic in both directions take
the seams as before.

## 1040: the signed angle to a reversed axis

The patch 1040 comes from mitcad#642 (the open time of a design of a bin
with a pattern of 372 ribs): an intersection of the bin's body (8 191
faces) with an extrusion going down, whose face merge was invalid, so the
boolean was computed again without it (8 s more) and left 8 208 faces
where the stored body after the item has 6 721; a rounding of seven edges
on that body then failed after the item's 60 s and the item fell back.

The patch 1050, from the same design, is in
[repeated work](repeated-work.md#1050-shapefix-self-intersecting-wire-edges-read-once).

### 1040-shapeupgrade-unifysamedomain-signed-angle-to-a-reversed-axis

The pieces of the bin's rounded corner (radius 2.75) lie on one cylinder
with two parametrisations: the body's, axis up with its X direction along
+y, and the tool's, axis down in an indirect frame with its X direction
along +x, a quarter turn behind. `TransformPCurves` mirrors the pcurves of a
face whose axis or handedness is reversed against the reference face's and
then turns them by the angle between the X directions, which for such faces
was the unsigned angle: they came out half a turn away from where the faces
lie. The edges between the pieces got a seam's two pcurves on the reference
surface, the union seemed to fall into four intervals of u, and each piece's
wire was built as a face of its own with such an edge used once
(`BRepCheck_UnorientableShape`). With the signed angle (about the
reference's X direction crossed with its Y direction) the six pieces lie in
one interval of u and are merged into one face: the intersection is valid
with 6 732 faces at the first try (0.8 s for the merge), the volume within
0.06 mm³ (1.2e-6 of it) of the unmerged result's.

## 1285: the solid classifier where its segments run out

The patch 1285 comes from mitcad#1280 (found by mitcad#1279's profiling of
the reported design of GitHub #133): the union of a machine's 257 bodies
was made with its faces merged (7 458 faces), and the check of the merged
union found a cavity lying outside another (`BRepCheck_SubshapeNotInShape`),
so the union was taken as OCCT left it (8 721 faces). The checker
(`BRepCheck_Solid`) classifies a point on an edge of each closed shell
against the solid of every other one; the point of one cavity lay in the
plane of the bottom faces of two cavities some 300 mm away, and their
classifier gave up on it.

### 1285-brepclass3d-point-classified-along-fixed-lines-once-the-segments-run-out

`BRepClass3d_SClassifier::Perform` classifies a point along a segment from
it to a point of a face, the faces taken one after another from the next
one on (`BRepClass3d_SolidExplorer::OtherSegment`). A segment through an
edge or a vertex, or one whose nearest face it meets on its boundary, is
dropped for the next. A face whose surface holds the point (outside the
face) gives no segment, and a face seen almost edge-on (every segment to it
less than about 12° off its plane) only a weak one, which such a face
later in the shell discards. When the faces ran out (`OtherSegment` started
again from the first face), the classifier ended with its "rejected" state,
which `State()` gives as `TopAbs_OUT`. A point in the plane of a far face
of a shell whose other faces it sees almost edge-on so came out outside
the shell's solid, whatever side it lay on.

With the patch the point is then classified along fixed lines: from it
towards 32 points spread over the shape's box (an additive sequence of
three irrational steps starting at the box's centre, kept a tenth of the
box from its sides, the same on every call), each reaching past the box's
farthest corner. The intersections are those of the segments; a line that
meets no face (it may pass by the shape), touches a face where it meets it
first, ends on a face's boundary or passes through an edge or a vertex is
passed over, and only when every one is the point rejected as before. The
box is computed only then; classifications whose segments did not run out
are unchanged.

A fixed line through an edge is passed over even where the transition
across the edge's two faces is clear, which decides a segment
(mitcad#1881). A flat shell, every face in one plane and its volume 0,
gives a point in that plane no segment (every face's surface holds it),
and its box being flat, every fixed line runs in the plane too; the faces'
transition across an edge met there counted points outside the shell
inside it. OCCT's TKBO GTests BCutSimpleTest1 K1, K5, K7 and L1 cut a
block by such a shell (their translation of the DRAW cases' plane
`p 0 0 -1 1 0 0` is a plane of normal x, so the swept tool lies in its own
plane), and the cut came out empty, the block classified inside the tool;
it is now the block unchanged, as without the patch, which is within the
GTests' area tolerance of the DRAW cases' value.

## 1695: no point read past a walking line's ends

The patch 1695 comes from mitcad#1819: the table of dressups that take a
face away (`geometry/tests/test_dressup_consumes_face.cpp`, its chains
part) builds the reference of a concave two-distance chamfer along a
tangent chain over a cylinder strip by a boolean of the chamfered body with
the body it was made on, and on Linux that boolean crashed with a
segmentation fault in a release build of OCCT; a debug build raised
`Standard_OutOfRange` there instead and the row passed.

### 1695-inttools-wline-decomposition-reads-no-point-past-the-line-ends

`IntTools_WLineTool::DecompositionOfWLine` splits a walking line of a
face/face intersection where it leaves the faces' domains, and moves the
end point of a piece onto a natural boundary or away from a tangent zone.
To do so it looks along the line, from the end's neighbour on, for a point
distinct from that neighbour (more than `gp::Resolution` apart in the
face's parameters): two `while` loops step the index one point on and read
`theWLine->Point(index)` before their condition checks the index. Where
every point up to the line's end lies on the neighbour, the last step read
`Point(0)` or `Point(NbPnts + 1)`: in a release build, without the
sequence's range check, a null node (valgrind: an invalid read at address
0x28 in `DecompositionOfWLine` under `IntTools_FaceFace::MakeCurve`). Each
loop now stops before an index outside `1..NbPnts`, as it ends when it
finds no distinct point within the piece; every case that read only points
of the line keeps its result.

## 2170: a vertex met a period apart

The patch 2170 comes from a reported design (mitcad#2170, GitHub
mitcad/Mitcad#463): a Combine joining a hub with 30 blades, triangles,
rods and a ring, read from a STEP file. Six of the bodies are each a rod
with three thin fins. The rod's side is one cylindrical face without a
seam: its boundary runs down a line of the cylinder at u = 0, round the
rod, and back up beside the fins just short of u = 2 pi; it reaches
u = 2 pi only at the vertex where two fins meet the rod (and at the
rod's end circle), and passes that vertex a second time on the line at
u = 0. A two-edge inner wire, where the third fin's knife edge grazes the
rod, touches the boundary at that vertex, at u = 0. Six edge uses meet
there, at two points of the face's parameters a period apart, and none
of the edges is closed on the face (so the face's vertex is not marked
as one on a seam).

### 2170-bopalgo-wiresplitter-vertex-met-a-period-apart

A union of such a rod with the ring or a triangle that trims its side
face sends the face to the boolean's face builder (a vertex used more
than twice keeps BuildDraftFace from rebuilding the face's wires as they
were). Its wire splitter (`BOPAlgo_WireSplitter`, `Path`) walks the
edges vertex by vertex and closes a loop where it comes back to a vertex
it passed; it compares the points in the face's parameters only at a
vertex with a closed or degenerated edge (`aVertMap`). At the rod's
vertex it closed a loop on coming to its point at u = 2 pi after leaving
it at u = 0, and chose the edge to go on along among those leaving both
points, by angles measured each at its own point: two of the five loops
of the trimmed face were closed in space but a period apart in 2d, and
their faces could not be oriented (`BRepCheck_NotClosed`,
`BRepCheck_UnorientableShape`). The union of the design's 26 bodies
that do not lie inside others was invalid (the other five, bare rods
each inside a finned rod, are left out of the union by mitcad#2053).

`SplitBlock` now marks a vertex used by more than two edges, none of
them closed on the face or degenerated, whose edges meet it at points
more than half a period apart on a surface periodic or closed in u or v
(`aVertCopies`), where the face's own wires (the face given to the face
builder) also meet it at points a period apart. A vertex the boundary
passes once, where an edge whose curve on the face the boolean made (a
section, a split shared with another face's edge, on a face spanning
more than the period) lies a period from the boundary, is not marked:
the patch's first form marked such a vertex in the join of a pad flush
with a body's merged cylindrical walls (mitcad#964's case in
`geometry.suite.boolean`), and the join came out without the pad. The
face's own vertex is matched with the vertex in the split where it is
that vertex or lies within their tolerances of it: where another
argument's vertex coincides with it, the pave filler puts a new vertex in
its place (`MakeSDVertices`), as in a finned rod's common with a union
holding it; matched by identity alone, the reported union of all 31
bodies still missed 24 of them and the finned rods' commons with the
union came out 2 % short. At a marked vertex `Path` closes a loop only at the visit
that left from the point it comes to, and goes on only along edges
leaving that point, as it does at a vertex on a seam with the 2d
tolerance. Planar faces, vertices whose edges meet them at one point and
vertices on a closed edge are split as before.

### The ring's common: its volume, not material, is loose (mitcad#2262)

The join test checks every reported body by its volume in common with the
union (mitcad#2217). The ring's common came out 1.09e-6 relative over the
ring (21135.163943 against 21135.140975 mm³), with nothing of it outside
the ring (the common's cut by the ring empty). Its 40 faces all lie on the
ring's own surfaces, cut where the other bodies cross the torus; edges of
1851 mm carry tolerances above 1e-7 mm, up to 1e-6 mm.

- The excess is not material. Integrated about the middle, a diagonal
  along X and one along Z, the common measured 21135.163838, 21135.164173
  and 21135.077405 mm³, the ring 21135.140975 mm³ about each: the common's
  volume moves by 4.1e-6 relative with the point it is integrated about,
  from 1.1e-6 over the ring to 3.0e-6 short of it, and the 1.09e-6 lies
  inside that spread. A shell that closes has one volume about every
  point.
- The 1e-6 mm tolerances need not measure a gap. Where a body's plane cuts
  the torus, OCCT's face-face
  intersection (`IntTools_FaceFace::MakeCurve`) walks such a section,
  approximates it in the plane's parameters, lifts the 3D curve from
  there, and then raises the curve's tolerance to at least 1e-6 mm for any
  plane–torus pair, whatever the approximation reached
  (`ComputeTolReached3d` then raises it only where the 3D curve lies
  farther from a pcurve). No port patch touches that step.
- The volume integration (`BRepGProp_Vinert`, through `BRepGProp_Gauss`)
  reads no 3D curve: each face is integrated over the domain its pcurves
  bound, from the face's lowest u to the boundary. Two faces on one
  surface share one pcurve of their edge, so their domains meet exactly
  whatever the edge's tolerance; a sliver can only open where the faces
  beside an edge lie on two surfaces. Each face's integral also carries an
  error, relative to the face's own integral, which grows with the point's
  distance from the shape.

A lower tolerance for those sections (a port patch of the 1e-6 mm floor)
would therefore change the edges' numbers, not the volume, and is not
made. The test writes, for the ring, each kind of loose edge (a section
or a piece of the ring's own edge, its curve type, the union's surface
beside it), how far its 3D curve really lies from its pcurves, how many
of them lie between faces on two surfaces and how far apart those faces'
curves are, and the integration's own error bound about each of the three
points (each face's integral times the relative error the integration
reports for it) to `common-volumes.txt` in its build folder: that record
tells whether the spread is the integration's error or slivers between
faces on two surfaces. The ring's limit was then the measured spread
rounded up, 5e-6 relative, until the cause was found and patched (2284,
below); since then the ring is checked within 1e-6 both ways like every
other body.

#### Neither: the joints of a face's pcurves (mitcad#2267)

The record ruled out both causes above. About the three points the
integration's own error bound came to at most 6.5e-10 of the ring (one
face's relative error up to 5.4e-10), some 6000 times less than the
spread; the 8 loose edges between faces on two surfaces (or a face's
seam), pieces of the ring's own circular edges, leave no gap between the
two faces' curves, and the 133 loose section edges (B-splines, tolerance
up to 1e-6 mm, their 3D curves within 8.5e-8 mm of their pcurves) lie
between faces on one surface. So the common's shell does not close for a
reason inside its faces, not between them.

`BRepGProp_Gauss` integrates a face by Green's theorem in its
parameters: along each of the forward face's edges, its pcurve in the
edge's orientation, the integrand is first integrated in u from the
face's lowest u (its UV bounds) to the pcurve's point at the pcurve's v,
and that is integrated along the pcurve against dv. This is exact only
for a loop of pcurves that closes in the parameters. Where one pcurve
ends at (u, v) and the next one starts at (u', v'), the two points within
the vertex's tolerance in space but not equal, the integral leaves out a
strip from the lowest u to u, v' - v wide (a gap along u leaves out
nothing). The strip's flux moves the face's volume with the point it is
integrated about, and its width counts against the strip's whole length:
on a torus face reaching round the ring a joint 1e-6 mm apart along v
leaves out about 1e-6 mm times up to the ring's circumference, of the
order of 1e-4 mm², the size of the net normal integral the spread along
the ring's axis implies. The strips run round the axis, so their parts
across it turn and largely cancel while their parts along it add up, as
in the record, where the spread about the point along Z is 260 times the
one along X. The record confirmed it (the cause found, below, 2284).

The test writes, for each face of the ring's common and of the ring
(`shell_flux`), the vector integral of its normal over its area as the
integration gives it (its volume about the middle and about points along
X, Y and Z), its share of the ring's surface from its edges' 3D curves
(half the integral of (P − O) × dP round them; the shares sum to zero),
the same through its pcurves with chords across the joints, the joints'
largest gaps along u and v and in space, the strips they leave out, and
how much closing them changes its volume; the sums over the faces, the
spread the summed vector gives against the one measured, and the volumes
about the three points with every face's loop closed at its joints. If
the strips account for the spread, the fix is in `BRepGProp_Gauss` (a
port patch integrating across each joint so the loop closes, the shape
left as it is) and the ring's limit returns to 1e-6; if not, the faces
whose integrated vector is off their share of the ring's surface by more
than their strips carry the open part, and the record names them.

## 2284: the joints of a face's pcurves integrated

The record of mitcad#2267 found the cause. For the ring's common:

```
the common's 40 faces summed: their normals over their areas integrated
  (-1.53e-06, 0.000108, 0.000396) mm2, the ring's surface within their
  edges' 3D curves (2.31e-14, -1.87e-14, 4.12e-11), through their pcurves
  with the joints closed (-6.38e-12, -6.66e-14, -4.24e-11), the strips the
  joints leave out (-1.53e-06, 0.000108, 0.000396)
the common's summed vector moves its volume from the middle to the points
  along X and Z by +1.58e-08, -4.09e-06 relative to the body (measured
  +1.58e-08, -4.09e-06); with every face's loop closed at its joints,
  about the three points: common 21135.140974536, 21135.140974536,
  21135.140974539, body 21135.140974537 (each)
the common's face 10 (torus, forward, 12 wires, 159 edges, u 0 to 2pi,
  v pi to 3pi): 159 joints of its pcurves, apart by up to 1.26e-10 along
  u, 4.07e-08 along v, 9.17e-08 mm in space; the strips they leave out
  (-1.57e-06, 0.000108, 0.000397) mm2
```

The common's shell closes in space (its faces' shares of the ring's
surface sum to zero within 4e-11 mm²) and in the parameters once each
loop is closed at its joints; the strips the joints leave out are the
whole of the integrated normals' sum, almost all of it on the one torus
face reaching round the ring, and with them integrated the common equals
the ring within 1.2e-13 about every point. The pcurves meet at their
vertices within the vertices' tolerance (up to 1e-6 mm), up to 9.2e-8 mm
apart in space: each edge's pcurve ends at its own point of the vertex,
and a section curve on the torus is an approximation the face-face
intersection made, so two curves meeting at one vertex end within the
vertex's tolerance of it, not at one point. A valid shape allows that (the
common is valid; the checker accepts pcurves meeting within the vertex's
tolerance), and making them meet would mean moving the curves of a valid
result after the boolean, at every vertex of every such face. Which step
of the boolean put each of the 159 joints apart (the section's
approximation, the split of an edge at a vertex, the pcurve of a split
piece of the ring's own edge) the record does not tell apart; the
integration is fixed instead, which needs none of that.

### 2284-brepgprop-gauss-joints-of-a-faces-pcurves-integrated

`BRepGProp_Gauss` integrates across the joints of each face's loop of
pcurves (`JointNodes`). In each wire of the forward face, each edge use's
end (its pcurve's point at its end, in the edge's orientation) is paired
with the start of a use there at the same vertex not yet paired, the
nearest in the parameters. A joint whose two points and middle lie on the
surface within the vertex's tolerance of it (so not a period apart, not
across the domain) and whose points differ along v by more than 1e-14 of
the face's v range (at least 1e-14; below that the gap is the parameters'
rounding) is integrated as the straight segment from the end to the
start: four Gauss points along the segment and, at each, the integrand
integrated in u from the face's lowest u over the surface's u knot spans
(at least eight points each), the parameters kept within the face's
bounds as the pcurves' points are.
The three `Compute` methods that integrate over a domain (the adaptive
one `BRepGProp::VolumeProperties` and `SurfaceProperties` use with an
epsilon, and the non-adaptive volume and area ones) add those nodes'
integrand to the face's sums after the domain's edges, so every loop
closes in the parameters. A joint apart only along u adds nothing, and
faces whose pcurves meet exactly at their vertices are integrated as
before.

Closing the loops alone measures each face over the domain its pcurves
bound. Where a pcurve lies off its edge's 3D curve, within the edge's
tolerance (an approximated section curve's pcurve on a blend), the face
reaches past the edge or stops short of it, and the face beside it on
another surface, bounded by its own curve of the edge, does not meet it.
The integration along the pcurves alone happened to hide such an offset
where the pcurve runs along u (a v offset of a pcurve along u reads
nothing, and the strips its joints left out took it back). The first form
of this patch closed the joints only, and in the bundle check two
roundings of radius 3 mitred at a short edge
(`geometry.suite.fillet_corners`, `test_two_roundings_mitred_at_a_short_edge`)
measured 16.0707129 mm³ removed against 16.0693324 from booleans of the
analytic shapes, past the test's 5e-5 relative; the port's own test of a
pcurve moved 1e-6 off its arc (`geometry.port.2284`) moved by 4.2e-7 with
the point. So for the volume (and its moments) `RibbonNodes` also
integrates the ribbon from each edge's curve on the face, A(t), to its 3D
curve, C(t): R(t, s) = A(t) + s (C(t) − A(t)), oriented with the face (the
face's orientation in the shape, the edge's in the face), at 8 Gauss
points on each of the 3D curve's C2 intervals (at least 4 pieces, at most
32) and 2 across (exact across: the integrand is of degree 2 in s). Faces
and ribbons together close along the edges' 3D curves, the remaining
holes at the vertices of the order of the tolerance squared, so a shell
closed in space has one volume about every point. Two faces on one
surface sharing their edge's pcurve (the ring's common) have opposite
ribbons that cancel. Only edges whose tolerance is above the confusion
tolerance (1e-7 mm) are looked at, since an edge's curves lie within its
tolerance of each other, and of those only edges whose curve on the face
lies off the 3D curve by more than 1e-7 mm at one of five points;
degenerated edges, edges without a 3D curve and edges not SameParameter
have none; the area gets no ribbons. A shape whose edges all lie within
1e-7 mm costs one tolerance lookup per edge: the patch's second form
looked at every edge, built both curves' adaptors and asked the curve on
the face for its C2 intervals (on a spline face, its crossings with the
surface's knot lines), and a sheet-metal board's script round trip
(`cli.script_round_trip.sheet_board_0427`) ran past its time limit
(900 s then, 400 s now) in the bundle check. The shape is left as it is: no curve is moved, no tolerance
changed, nothing is healed. The Gauss–Kronrod integration
(`BRepGProp_VinertGK`, `BRepGProp::VolumePropertiesGK`) is a separate
integrator and is not changed.

In the OCCT lab (the cases `2284-tube-rim-volumes` and
`2284-stored-bodies-closure`, each body's volume about its rough
barycentre and about points 100 mm away), stored bodies whose volume the
patch changes most moved with the point by 2.07 mm³ (a wall's run-on),
0.148 (a convex mitre), 0.144, 0.132 and 0.087 (a tube's rim before and
after its rounding, and OCCT's rounding of it), 0.097 (a three-face
corner) and 0.024 mm³ (a tube's end) without the patch, and by 4e-6,
0.0026, 3e-5 each, 1e-6 and 4e-5 mm³ with it: what the patch changes is
the part of the volume that depended on the point it was integrated
about. Over the 33 shared cases only volumes change (by up to 4.7e-5
relative, on the wall's run-on); no case's validity, faces or success.

## 2384: a walk's end put on the boundary at any parameter scale

The patch 2384 comes from mitcad#2384 (GitHub mitcad/Mitcad#641): a
three-way pipe made of a loft from a circle of radius 170 at z = 315 to
one of radius 85 at z = 0 centred at x = 225, mirrored about x = 0 and
joined. Mirror3 said ok, but the body was the loft alone (its volume and
box), and the reporter's rounding of the crotch and Shell found no
mirrored half. The loft's side is an oblique cone, a B-spline of degree
8 x 1 parametrized by arc length (u 0 .. 1068.14 round the top circle,
v 0 .. 387.10 along the line at u = 0). It crosses its mirror image in the
plane x = 0 along a curve from (0, 170, 315) down to (0, 0, 142.26) and up
to (0, -170, 315); at both ends the two sides share their tangent plane.

The section of the two sides came out short: the walk from (0, 170, 315)
stopped at (0, -169.9989, 314.9959), 4.288 micrometres from the top
circle's point. The top circle was then not split there, the mirror
image's side was not cut, the boolean classified it inside the loft as a
whole, and the union was a valid solid of the loft's volume. The kernel's
own through-sections loft of the same circles (v over [0, 1]) joined
right, its section ending on the boundary.

### 2384-intwalk-walk-end-put-on-a-boundary-within-a-room-scaled-to-the-parameter-range

`IntPatch_PrmPrmIntersection` calls `IntWalk_PWalking::PutToBoundary`
after each walk: an end of the line that lies within `aTol` of a
surface's boundary in one of its parameters is taken there, and
`SeekPointOnBoundary` looks for the surfaces' common point on the
boundary from it (by distance minimisation, within its own tolerance, or
adds none). `aTol` is a thousandth of a parameter (1e-3 times the
smallest range, at most 1). On a surface over [0, 1] or an angle that is a
thousandth of its size, 0.3 mm on the kernel's own loft; on the loft
parametrized by arc length it was a micrometre, and the walk had stopped
5e-3 in v below the top. The patch gives each parameter of each surface a
room of its own: `aTol` for a range up to 2 pi, as before (analytic
surfaces and those over [0, 1] are unchanged), and `aTol * range / (2 pi)`
for a longer one; `IsParallel` keeps `aTol`. The point put on the
boundary is still the surfaces' common point that `SeekPointOnBoundary`
finds.

## 2623: faces merged across the closure of a surface that is not periodic

The patch 2623 comes from mitcad#2623, a follow-up of mitcad#2538 and
GitHub mitcad/Mitcad#674: a bowl revolved, its top's edge rounded and
shelled, with ribs inside whose ends are replaced onto the outer
rounding, and the reporter's Join of a tab on the rim up to the body.
OCCT's face merge after the Join (the boolean's `SimplifyResult`) threw
"Geom_RectangularTrimmedSurface::V parameters out of range"; since
mitcad#2538 `run_operation` (geometry/src/boolean.cpp) catches that and
runs the operation again without the merge, so the result kept its faces
as the operation left them.

### 2623-shapeupgrade-unifysamedomain-trim-on-the-periodic-bspline-made

`IntUnifyFaces` joins the faces of one surface. With B-spline faces
joined (`ConcatBSplines`, as `SimplifyResult` asks for), when the faces
meet at an edge with two pcurves on their surface, where it closes on
itself smoothly without a seam of a face, and the surface is not
periodic in that direction, it makes the surface periodic: a B-spline by
`SetUPeriodic` / `SetVPeriodic`, any other surface (a surface of
revolution, an offset surface) approximated by a B-spline
(`GeomConvert_ApproxSurface`, 1e-4) first, and builds the reference face
on it. The relocation that follows, when the faces' union falls into two
intervals of the new period, moves their pcurves to a new origin and
trims the surface from there over one period. It took the bounds and the
surface to trim from the surface the faces started from: on an
approximated surface the trim reached past that surface's own bounds and
threw. The patch keeps the surface the merged face is built on (the
periodic B-spline when one was made) and bounds, trims and copies that
one.

A surface that already was a B-spline was made periodic in place: the
faces' surface, which the input shape and the faces not merged share
(the merge's safe input mode copies the topology, not the geometry), changed
under them. The patch makes a copy periodic. MitCad runs its booleans on a
copy of their inputs (`InputCopy`, geometry/src/history.hpp) whose faces
share the inputs' surfaces, so a cached body's B-spline surface could be
made periodic by a later boolean's merge.

## 2934: a line's end at a pole keeps the line's own angle

The patch 2934 comes from mitcad#2934 (GitHub mitcad/Mitcad#914, after
mitcad#2860): two solids revolved a full turn from one profile, a cubic
Bezier from the axis at the origin (poles (0, 0), (50/3, 0), (100/3, 25),
(50, 50) in radius and height, its tangent across the axis), a line across
the top and the axis, one about +Z in the XZ plane, the other about +Y in
the XY plane. Each holds 56250 pi = 176714.59 mm3, their common part
15267.11 mm3. Their walls, surfaces of revolution (u the angle over
[0, 2 pi], v over [0, 1], the pole at v = 0), cross on a loop in the plane
y = z through the origin, where both walls have their pole, and through
(0, 50, 50), where the rims touch each other tangentially: two lines from
the origin to (0, 50, 50). Combine's Join, Cut and Intersect of them were
refused in words since mitcad#2860; OCCT's own fuse gave the first solid
(176714.53 mm3), its cut the same, its common part nothing.

The first point where the boolean went wrong: the walked lines were right
(the one with x > 0 starting at the origin with u = 0 on the first wall,
its seam, and u = 2 pi on the second, its next point u 0.0017 and
6.2814 at v 0.0012), and so were the section's two edges, but the curve
of that line on the second wall began at u = 6.4868, 0.2036 past the
second wall's seam, and dipped below v = 0. The general fuse then split
the first wall into the piece inside the loop (2486.47 mm2) and the rest
cut along its seam (8268.94 and 1927.49 mm2), but left the second wall's
piece inside the loop joined to the strip beside its seam (one face of
4413.96 mm2 with two wires), and every boolean classified the bowls as if
they did not cross.

### 2934-inttools-line-end-at-a-pole-keeps-the-lines-own-angle

`IntTools_WLineTool::DecompositionOfWLine` splits a walked line where it
runs along a periodic surface's seam and recomputes the ends of the parts.
The line's first point lies on the first wall's seam, and its part's end
was recomputed: on the first wall extrapolated from the line's next points
to the parameter box (u 8.8e-7, v 0), on the second wall taken from a
projection of that point onto the second wall. The point is the second
wall's pole: every u gives it, and the projection returned u = 0.2036,
moved into the line's period as 6.4868. The patch looks, after the
projection, whether the point found is a pole of the other surface: on a
boundary of one of its parameters (within its resolution of 1e-7 mm), the
surface's derivative along the other parameter vanishing (below
`Precision::Confusion()`) and along the first not. That parameter is then
free, and it is taken where the line runs to, extrapolated linearly from
the part's two points nearest the end against the other parameter (here
2 pi - 9e-7), kept within the surface's bounds where the line's own point
lies within them. A point on no boundary returns before any evaluation; a
regular point, and one where both derivatives vanish, keep the
projection's parameters as before. With the patch the curve on the second
wall begins at u = 6.283184, v = 0, the two walls are split alike
(2486.47, 8268.94 and 1927.49 mm2 each), and the fuse holds 338162.06 mm3,
the common part 15267.11, the cut 161447.47 (either way round), each one
valid solid.

The other line's end at the pole (u 3.1434 on the first wall and 3.1397
on the second, where the line runs to pi on both) is set by the walk, not
by the decomposition; the 0.0019 it is off is harmless here and the patch
leaves it.

## 2979: crossings near the vertex where a closed edge closes

The patch 2979 comes from mitcad#2979 and mitcad#2980 (stress items of
mitcad#2974). A closed fitted spline in a MitCad sketch is a clamped cubic
B-spline whose first and last pole are the closing point (chord length
parameters over [0, 1], C2 there); a prism of it has one side face with a
seam at that point, and each cap is bounded by one closed edge with one
vertex. Near that vertex three things went wrong, each its own change:

- A plate 1 mm thick of an outline about 2100 mm long (through (500, 0),
  (379, 75.7), (0, 90), (-379, 75.7), (-500, 0), (-329, -65.7), (0, -110),
  (329, -65.7)), a notch 0.48 across and 0.5 deep cut at the closing point,
  its side 0.00002 clear of it. The side x cylinder section was empty, the
  cut left no solid (the hollowed plate: the void's walls alone, of
  negative volume). The implicit/parametric intersection starts from
  points on the face's u range's boundary arcs (the outline at the top and
  bottom) and from inner sample points, which keep away from the u range's
  ends. On the boundary arcs `math_FunctionAllRoots` sampled the cylinder's
  distance at 200 points: smallest at the first sample (0.00002 outside),
  both crossings before the second (21 mm on). Its search for two roots
  between samples looks only at an extremum at an inner sample. Notches up
  to a few mm from the closing point lost their section the same way.
- A boss 0.48 across standing on the plate, its side 0.000001 inside the
  outline at the closing point. The outline's end tangents lean (about 0.1
  against the y axis), so the boss's foot crosses the outline 0.00001 from
  the closing vertex and again 0.048 on, standing out by about 1 micrometre
  between. `BOPAlgo_PaveFiller::PerformEE` took the first crossing as the
  closing vertex: whether a crossing lies on an edge's end was decided by a
  parameter difference against `Precision::Confusion()`, which on this
  outline's parameter is 0.0002 mm. The vertex's tolerance grew to 1e-5,
  took in the boss's own seam vertex 0.000001 away, the edges between them
  were too small to keep, and the plate's outer faces were lost.
- A prism 25 mm tall of an outline about 140 mm long closing at (30, 0), a
  3.8 mm square pad turned 45 degrees on its top, its corner 0.00001 inside
  the outline at the closing point. The fuse kept two solids without a
  warning: the corner and the pad's two edges there were not taken into the
  top face, because the face classifier called the corner ON the boundary.
  `BRepClass_Intersector` gives the edge's domain fixed end tolerances of
  1e-5; the closed edge's end is its vertex, 1e-5 from the corner, and the
  ray from the corner met it at the ray's own start.

### 2979-bop-crossings-near-the-closing-vertex-of-a-closed-edge

1. `IntStart_SearchOnBoundaries` (the search of an implicit/parametric
   intersection's points on the parametric face's boundary arcs) also
   looks, after `math_FunctionAllRoots`, at each end of the arc
   (`EndPairRoots`): when the function goes from that end towards zero
   and turns at the next sample, the extremum between them is the root of
   the derivative there (`math_BracketedRoot`), and a change of sign there
   gives the two roots on its sides, added to the arc's solutions. (The
   same search inside `math_FunctionRoots` itself, for every caller,
   broke ten of OCCT's 2D wire offsets, `offset/wire_*`: extra vertices,
   34 instead of 31; it stays with the boundary search that needs it.)
2. `BOPAlgo_PaveFiller::PerformEE` compares parameters with each edge's
   parameter resolution of `Precision::Confusion()`, or of the fuzzy
   value where that is larger (at least `Precision::PConfusion()`), not
   with the length itself. A fuzzy run merges what lies within its fuzzy
   value: with the confusion length there too, the 1e-5 fuzzy union that
   joins mitcad#964's pad (flush with two tangent walls of its body, over a
   pocket) kept two solids and lost the pad's overlap again.
3. `BRepClass_Intersector::Perform` gives an edge that closes on its own
   vertex end tolerances of that vertex's (and the edge's) tolerance in the
   face's parameters (at least `Precision::PConfusion()`); other edges keep
   1e-5 (applied to every edge, the change moved three roundings' volumes in
   the OCCT lab's shared cases by 1e-8 and turned a chamfer case's invalid
   result into a failure, so it stays with the closed edges it was found
   on).

With the patch the notch's cut is one valid solid of five faces, the
hollowed plate's two shells, the boss joins either plate, the pad joins
the small prism into one solid of eight faces, and a boss 150 across whose
side is 0.000001 inside a 2400 mm outline at its closing point joins a
prism 1000 tall (change 1; it stayed a solid of its own). OCCT's blend,
chamfer, offset, draft and boolean test groups give the same results with
and without the patch (4754 the same, 180 failing in both).
## 3037: parameters measured as lengths at seams and closing vertices

The patch 3037 comes from mitcad#3037 (after mitcad#2969, from the stress
corpus's items): cuts and joins whose tool touches a seam of a periodic face
or the closing vertex of a closed edge were refused ("the cylinder does not
cut into any participant body", "the cut removes nothing though the bodies
overlap", "the boolean operation produced an invalid shape"), each right
with the seam turned away. Each fault was a step that took a parameter for
a length.

### 3037-boolean-near-seams-and-tangency

The notch on a torus's seam. The upper half of a torus 1000 mm across with
a tube 1 mm across, cut at z = 0, and a notch 0.12 mm across and 0.25 mm
deep standing on the flat at the outer edge, its side tangent to the half
plane of the torus's seam (y = 0). The section of the torus and the notch's
side runs within 1e-7 mm of the seam for 0.01 mm up. The walk of the open
line (`IntWalk_IWalking::TestArretPassage`) started at the point on the
flat's edge 0.12 mm from the seam, took one step of 0.0016 mm up and
stopped at the start point on the seam: the vectors from that point to the
previous and the current point made an obtuse angle in the torus's
parameter plane, where u (about the axis) is a thousand times longer than
v (about the tube), though on the surface the point lay 0.12 mm to the
side. The section came out as two curves at a tolerance of 0.034 mm and the
cut kept the material. The patch takes a start point as passed only where
the angle is obtuse on the surface too: each parameter divided by its
resolution of the 3D tolerance, the length it spans there. The walk now
runs over the notch's side (346 points) to the seam, the section is one
curve at 1e-7, and the cut removes 8.32e-4 mm3, valid, as with the torus
turned 1 degree. The closed lines' tests (from interior points) are not
changed.

The hole tangent at the seam's vertex. The upper half of a torus 60 mm
across with a tube 16 mm across and a hole 1.9 mm across and 4 mm deep
standing on the flat, its side tangent inside the outer edge at
(38, 0, 0), where the seam starts. Along the seam the cylinder's function
is -8 (1 - cos t), a double root at the seam's vertex. The boundary search
(`IntStart_SearchOnBoundaries`, `BoundedArc`) refines each root by a
minimum of the function's absolute value, which stops wherever that value
is lost in the rounding: 1.73e-7 of the seam's parameter (1.4e-6 mm) from
the vertex, beyond its tolerance of 1.25e-8 there. The touch came out
twice, at the vertex and beside it; one half of the section ended at the
vertex, the other started beside it, and the cut removed nothing. The patch
moves a root to the nearer end of its arc where the root is no better than
that end and the function nowhere between them rises above its value at the
root (eight samples), and only where that value is a root's (within 0.1
of `Precision::Confusion()`). The touch is now found once, both halves of
the section meet at the vertex, and the cut removes 9.6019 mm3, as with the
torus turned 10 degrees. The same step made the lab's case
2415-seam-on-tangent-edge-and-slot-loft's seam variant (a disk whose seam
lies on the tangent line of an arm, its thick solid with the arc join, 1
mm) give 18704.4 mm3, the volume of its variant with the seam away from the
tangent line, where it gave 18705.1.

The boss crossing an outline before its closing vertex. A plate 1 mm thick
extruded from a closed spline outline 2100 mm around (a cubic over [0, 1],
closing at (500, 0)) and a boss 0.48 mm across on its top at
(499.76001, 0), overhanging the tip by 1e-5 mm. The boss's circle crosses
the outline 1e-4 mm before its closing vertex, at the outline's parameter
1 - 9.4e-8, at an angle of 5.7 degrees. The edge/edge step
(`BOPAlgo_PaveFiller::PerformEE`) decides whether a crossing lies on a pave
by `Precision::Confusion()` taken as a parameter, 1.07e-4 mm of this
outline: the crossing was put on the closing vertex, which grew to a
tolerance of 1.01e-4 to cover it, the outline's split edge kept that vertex
at the parameter 1 - 9.4e-8, and in the plate's side face (periodic in u)
the wire stayed open by 9.4e-8 in u at the seam: BRepCheck_NotClosed and
an unorientable solid. The patch measures a crossing on a pave of one edge
only by that edge's own resolution of `Precision::Confusion()` and the
fuzzy value, never more than before and never less than
`Precision::PConfusion()` (patch 2979, before this one in the chain, makes
the same test in each edge's parameter with that floor; without the floor
here, in bundle-dev-296, the tangent boss of 150 crossing a tall prism's
outline 8e-6 mm from its closing vertex, 1e-6 from the boss's seam vertex,
got a vertex of its own, the three were merged into one moved 4e-6 off the
closing point and the side face's wire did not close:
geometry.port.2979, cli.closing_point_pad_boss_join); a crossing on the paves of both edges
stays the touch of their vertices as before (a boss of 150 tangent inside a
2400 mm outline at its closing point, within 1e-5 mm of both vertices,
would otherwise get a vertex of its own beside them and the same open
wire). The crossing is now a vertex of its own and the join one valid solid
of the plate's and the boss's volume (161284.299 mm3), as with both turned
10 degrees; so is the boss overhanging by 1e-6 mm.

The same edge/edge step changes the lab's cases of mitcad#2979 and
mitcad#2980 at the spline's closing point (2979-closing-point,
2979-rebuilt-outlines, 2980-closing-point-options): the notch cut at the
closing point and the boss joined there now give one solid where they gave
none, and the hollow plate's notch is valid.

## 3382: a tool along a face's seam within tolerance

The patch 3382 comes from mitcad#3382 (after mitcad#3157, from the stress
corpus's items S0033, S6974, S8291, S9079 and S9891): cuts whose tool body
runs along a curved face of the body right on its seam, within 1e-7 to
1e-6 mm, came out invalid and were refused in words since mitcad#3157;
each was right with the seam turned away.

### 3382-bop-seam-edge-along-a-tools-face-within-tolerance

The hole along a rounded cylinder's seam. A cylinder 1200 mm across and
2400 tall about Z, its top edge rounded with 60 mm, and a hole 140 mm
across and 600 deep from z = 1800 at x = 529.9999999: a wall of 1e-7 mm
to the side, on the side's seam (y = 0, x > 0), where the hole's own seam
lies too. The side's seam and the hole's seam are one edge from the
edge/edge step. Above them, the face/face step ends both halves of the
hole's section with the rounding at one vertex 0.0035 mm up the
rounding's seam, where the rounding's seam and the hole's seam lie within
1e-7 of each other, and puts that vertex on both seams. The two pieces
below it, with the same two vertices, stayed two edges (the forced
edge/edge check of pave blocks with the same vertices, `ForceInterfEE`,
runs before the face/face step), each taken as lying on the other's face;
the hole's face and the rounding's face each used the other's piece as its
seam on one side, the solid builder turned the hole's face the wrong way,
and the cut was invalid, 4589017 mm3 larger than the body. The patch runs
the same check after the face/face step on the pave blocks bounded by a
vertex it made: the two pieces are one common block, and as the step has
made their split edges already, the block takes its first piece's edge
(and the block's tolerance) and the faces' information is made of the
blocks' real pave blocks, none of them In or Sc where it is On. The cut is
valid and removes 9177423.81 mm3, as with the hole turned 10 degrees. Only
pave blocks of different arguments are checked there (bundle-dev-434): a
corpus design's dent hole read with both of its stored points is one tool
of two coincident drills; with their edges merged its cut came out whole,
the import took that definition, and the circular pattern of the hole
(each copy's drill twice) could not be cut, where without the merge the
import takes the hole's other definition and builds the pattern.

The notch across a spline plate's closing point. A plate 1 mm thick from a
closed cubic outline 2100 mm around over [0, 1], closing at (500, 0), and
a notch 0.48 mm across and 0.5 deep centred on the outline 0.24 mm from
the closing point, which lies 1.4e-6 mm inside it (the stress corpus's
"0.000001 mm clear of the seam", placed by arc length). The notch's lower
circle crosses the plate's side face 1.4e-6 mm from its seam. The
edge/face step (`BOPAlgo_PaveFiller::PerformEF`) keeps a crossing only
inside the face, and the face's classifier, working in the outline's
parameter (1.29e-9 from its end here), put it ON the boundary: the
crossing was dropped, the circle was not split where the section along the
seam ends, and the notch's face could not be built (its wires crossing).
The patch keeps a crossing the classifier puts ON the boundary when it
lies farther than tolerance from every edge of the face in 3D and on the
face's side of the nearest one (for a seam, of either of its uses; within
the tolerance of a pole's vertex it stays ON). The
cut is valid and removes 0.0450919 mm3, as the notch moved 1e-7 or 1e-5
mm off the closing point does. With the closing point 1e-6 mm outside the
notch instead (its side clear of the seam), the face/face step finds no
section line beside the seam at all; that cut, valid but wrong before
(the whole notch's volume taken out), is invalid with the patch alone;
MitCad's Cut refused it in words (mitcad#3620) until port patch 3638
below. Of the lab's shared set only the two seam cases
change, and OCCT's boolean, blend and chamfer groups give the same results
with and without the patch.

## 3638: a section line 1e-6 mm beside a seam

The patch 3638 comes from mitcad#3638 (follow-up of mitcad#3382 and
mitcad#3620): the notch on the spline plate of 3382 with the closing point
1e-6 mm outside it, whose cut was invalid with port patch 3382 and refused
in words since mitcad#3620.

### 3638-bop-section-line-beside-a-seam-within-tolerance

The notch's side meets the plate's side face along two vertical lines; the
one beside the seam lies at u = 9.35e-10 of the side face (the outline runs
about 1068 mm per unit of its parameter there). The face/face step
(`IntPatch_ImpPrmIntersection`, the cylinder against the outline's
extrusion) found both ends of that line on the side face's top and bottom
edges, but its walk (`IntWalk_IWalking::Cadrage`) took every point within
`Precision::PConfusion()` (1e-9) of a parameter bound for one on the
border and held that parameter at the bound: every step was solved on
u = 0, the seam, 1e-6 mm off the notch's side, where no solution lies, the
step was halved until it collapsed, and the line was dropped (with the
notch 1e-5 mm off, at u = 9.35e-9, it was walked). In a direction where
the surface closes on itself, whose bound is a seam a line can run
beside, the walk's border is now the surface's resolution of the 3D
confusion there (the walk's own tolerance), never more than
`PConfusion`; on an open direction, whose bound is the face's own edge,
it stays `PConfusion`. OCCT's fillets intersect their blend surfaces
through this walk: a first version that took the resolution in every
direction made a three-edge corner of a reported wave band's rounding
fail together with dev's fillet patches 3680, 3484 and 3306 (bundle-dev-570,
`cli.wavy_fillet_reported`).

With the line found the cut was still wrong. The section edge's tolerance
is 5e-6 (the face/face tolerance between a spline face and a cylinder,
`ToleranceFF`), so it lies within its tolerance of the seam's upper part
1e-6 mm away and has to become that part of the seam: a sliver of the
side face narrower than the section's tolerance cannot stay. The pave
filler has a step for an existing edge that lies within a section's
tolerance of the other face: `ProcessExistingPaveBlocks` hands it to
the post treatment of the section edges, a fuse of them that splits the
edge where the section ends and makes the part they share one edge. It
goes by the distance the edge/face step recorded for the edge and the
face when they neither meet nor coincide within their own tolerances
(`PerformEF`, `myDistances`). For the seam, a line parallel to the notch
side's axis, `IntTools_BeanFaceIntersector::FastComputeAnalytic` computed
that distance, 1e-6, and returned without recording it: the seam stayed
whole and the section a second edge crossing it in the side face's wire
(`BRepCheck_SelfIntersectingWire`). For a seam edge (two pcurves on a
closed surface of its own) to which the shortcut gave no distance,
`PerformEF` now measures it (`SeamDistanceToFace`: the largest distance
of the pave block's ends and middle from the face's whole surface) and
keeps it, and `BOPAlgo_PaveFiller::Clear` clears the distances with the
data structure whose indices they use (a filler run again took an
earlier run's distance). A first version recorded the distance of every
analytic shortcut in the intersector itself; only seams need it.

The seam's upper part is then the section's edge, 1e-6 mm beside the
seam, and as a split of the seam it needs a second pcurve a period
away (`BOPTools_AlgoTools3D::DoSplitSEAMOnFace`). That function took
a split for one on the seam only within the surface's resolution of
the bound in the parameters, a resolution that holds for the whole
surface, the fastest the outline's parameter runs anywhere (1.7e-9
for the edge's 5e-6 here): 2e-6 mm beside the seam (u = 1.87e-9) the
part got one pcurve, the face builder lost the side face's main piece
and the cut came out empty, and with the closing point 1.4e-6 mm inside
the notch (the stress corpus's placement) it lost the notch's piece and
the common part was the whole notch. A split now lies on the seam also
where its middle and both its ends are within the edge's tolerance of
the seam's line in 3D (the ends too, as near a pole every point is
close to the seam).

With the notch 5e-7 mm off the closing point the walk finds the line
on the seam itself, and `IsExistingPaveBlock` took the whole seam,
down to the plate's bottom, for the section from the plate's top to
the notch's bottom halfway down: it takes an existing edge when the
section's ends lie on it, at its vertices or not, and the whole seam
went into the notch's face, the whole notch cut away (also before the
patch). `MakeBlocks` now does not take an existing edge of one face
that the edge/face step found within the section's tolerance of the
other face (the distance above) and that runs on, beyond an end of
the section that is not one of its ends, off one of the two faces
(`IsLongerThanSection`); the section is an edge of its own and goes
to the post treatment with the seam as above. Any other existing edge
is taken whole as before: one lying on both faces beyond the section's
end too (a closed rim, a half of whose circular section ends on it: lab
case 2666-capped-rim-to-the-pole, whose dish split into six faces with
a first version that refused every such edge), and one without such a
distance (a section ending a hair inside an edge, whose end vertex the
post treatment fuses into it: OCCT's boolean/volumemaker B1, B2, G7,
G8 and H1 failed their self-interference check with a second version
that refused those too).

The notch placed from 1e-5 mm outside to 1e-5 mm inside the closing point
(4e-6, 3e-6, 2e-6, 1.5e-6, 1e-6, 7e-7, 5e-7, 2e-7 and 0 mm outside,
the stress corpus's 1.4e-6 and 1e-6 and 3e-6 mm inside), each on an
untouched plate and cut non-destructively as MitCad cuts, is a valid
cut of one solid removing 0.0450919 mm3, as the notch 1e-5 mm off does,
and its common part with the plate is the same. The previous round's
versions (candidates selected within the section's tolerance; existing
edges sharing a vertex with the section handed to the post treatment)
took the whole seam on an untouched plate, broke the stress corpus's
placement or emptied the cut 2e-6 mm outside: each of the steps above
is needed (with any one of them left out, some of these places are
invalid, empty or take out the whole notch). Of the lab's shared set
only 3382's case (that notch), this patch's own cases, a notch along
a torus's seam (the same result, its common part integrated 2e-9 mm3
closer to the exact volume) and an offset case (the same shape, its
edges in another order) change; OCCT's boolean, blend, chamfer and
offset groups fix and break nothing (details in the patch tests document).

## 4527: cone faces moved along their slant line

The patch 4527 comes from mitcad#4527 (GitHub mitcad/Mitcad#1578): a spur
gear (13 teeth, module 1, 5 mm wide, its axis along x) whose end was
chamfered by a full Revolve Cut of a triangle about the gear's axis. The
sketch also held a reference line projected from a tooth's tip edge, which
crossed the triangle's 45 degree side 2.8 mm along the axis from the
side's start, so the profile's side was two edges, and the revolution two
faces of one cone, each with its origin at its own piece (MitCad's
revolve, `geometry/src/revolve.cpp`, sweeps the region's face as it is).

### 4527-shapeupgrade-unifysamedomain-cone-faces-moved-along-their-slant

The Cut split each tooth's chamfer into a piece of either cone, and the
face merge after it (SimplifyResult) joined the two pieces into one face.
`TransformPCurves` gave the second piece's edges pcurves on the reference
face's surface by translating them in v by the distance between the two
surfaces' origins measured along the axis. That is a cylinder's v; a
cone's v runs along its slant line, a point's distance along the axis
being v times the cosine of the semi-angle. The pcurves lay
2.8 x (sqrt(2) - 1) = 1.16 mm along the cone from their edges: the edges
across the tooth tips got tolerances of about that size, longer than the
edges themselves (0.52 mm; Check Geometry: twelve collapsed edges, on
twelve of the thirteen teeth), the gear measured
566.66 mm3 instead of 584.24 mm3 (the same Cut by one cone face) with its
centre of mass 0.023 mm off its axis, and the shaded view, triangulated on
the pcurves, left triangles of the chamfers open at the tips. A
reference line crossing anywhere below the tip radius did the same (at
radius 7.0, 7.3, 7.45 and 7.49 of the 7.5 tip, MitCad 0.88.0); above it,
the chamfer lies on one piece and nothing was merged.

The patch divides the distance along the axis by the cosine of the face's
semi-angle where the face's surface is a cone. With the axis reversed
against the reference's, the translation is mirrored as before (1040);
cylinders, spheres, tori and planes, and cone faces whose origins
coincide, are moved as before. The comment in `revolve.cpp` about
touching regions revolved apart and fused, whose shared cone face the
fuse's merge built 2.6 % too big, fits the same fault (not run again
here); regions that touch are still merged before the revolution.

## 4518: a section across a seam narrower than the walk's first step

The patch 4518 comes from mitcad#4518 (follow-up of mitcad#4487): two thin
half-torus stress items of mitcad#4369, a torus 1000 across with a tube 1
across, the part above z = 0, with a hole 0.12 across and 0.25 deep whose
side lies 0.02 or 0.1 micrometres inside the outer rim, on the +x axis.
Their Rounded shells failed; the first thing that went wrong was the Cut of
that hole, before any offset.

### 4518-intwalk-walk-from-seam-crossings-of-a-section-narrower-than-the-first-step

The torus's seam meridian lies on its frame's x axis, through the hole.
The hole's side meets the torus along two closed curves (one above the
flat face, one below it, before the half is taken), each crossing the
seam twice and lying within 0.06 / 500 = 1.2e-4 rad of it in u. The
face/face step (`IntPatch_ImpPrmIntersection`, the cylinder as the
quadric, the torus as the parametric surface) found the eight crossing
points on the seam's two sides (u = 0 and u = 2 pi) but no interior point
(each lay within the resolution of the seam), and its walk
(`IntWalk_IWalking::ComputeOpenLine`) walked no line from them:

- The first step from a crossing point goes along the section's tangent
  there, which is along u, by a thousandth of the parameter range,
  0.00628 in u: 3.1 mm on the ring, while the whole section is 0.12 mm
  across. In the parameters the torus's u runs a thousand times faster
  than its v (ring 500, tube 0.5), so Newton's correction from the step's
  point moved it back along u onto the only root at its v, the start
  itself, and the line was dropped as lost ("the main uv is probably
  lost"). The walk now takes its start points in two passes. The first
  walks as before and notes each start whose line was dropped because its
  first step's point fell back onto it (within the surface's resolution of
  the 3D confusion). The second walks those of them that no line has
  reached by then, halving the first step while its point falls back onto
  the start, up to `MaxDivision` times and while the step stays above the
  tolerance; then as before. The section's lines start with steps of about
  1e-8 and grow from there as the walk's deflection test lets them. A
  first version halved the step in the one pass: the lab's case 3157 (a
  hole along a cylinder's seam under its rounding, 1e-7 from the side)
  then walked the half of its section with the rounding from the
  rounding's seam point, where before that start was dropped and the same
  half walked from the top, and its cut, wrong either way (valid, removing
  more than with the seam turned away), changed its volume. Two passes keep
  every line the first pass finds as it was.
- The two halves of each curve, on either side of the seam, are two lines
  that share their ends a period apart. Once the half on one side was
  walked, `IsPointOnLine` found the other side's crossing point on that
  line (the same point in space) and marked it as done, and that half was
  never walked. In the second pass a start point found on a walked line
  only as the twin of that line's end across the seam (the same point, a
  whole period apart in a parameter, and no line ending there on its own
  side) starts its own line.

Before, the section was empty for a ring of 10 across and more (the
surfaces' own intersection and the faces' alike), and the Cut of the half
torus left the torus face whole and part of the hole's floor outside it,
an edge of three faces (one face too many: 17 faces for the item with six
more holes instead of 16). With the ring 5 across the same first step is
0.03 mm and the section was found through interior points; with the torus
turned so that its seam misses the hole, always. Now the section's curves
are found with the seam through the hole as with the seam turned away
(the same length), and the Cut is valid, of the faces and the volume it
has with the seam turned away.

With the body right, the first item (the hole 0.02 micrometres inside the
rim and a groove 0.2 across along the tube at the centre circle) hollows
0.06 inside with the arc join as one valid solid, its cavity 789.980803
mm3, the set of points 0.06 or more inside the body (counted on a grid,
789.98087); the hole's floor, a strip narrower than the wall whose offset
vanishes beside the tube along its edge, needs nothing more. The second
item (the same hole 0.1 micrometres inside, six holes 0.1 across round the
centre circle's point) still fails in the offset: the six holes alone
crash it and with the hole near the rim it raises
`NCollection_DataMap::Find`, mitcad#4517's two failures.

## 6132: a hairline edge within its own vertex

A closed chain of roundings that comes back to its start a little off its
first section is closed by the fillet with a strip as wide as that gap:
0.002 mm on a drafted pocket's floor. The strip's two short edges each start
and end at one vertex, whose tolerance (0.0031 mm) is larger than the edge
is long. The body is valid, but its face beside such an edge could not be
split.

### 6132-bopalgo-wiresplitter-hairline-edge-within-its-vertex-kept-in-the-outline

The wire splitter (`BOPAlgo_WireSplitter`, `Path`) closes a loop where its
way comes back to a vertex it left at the same point of the face within
twice the vertex's tolerance. The short edge comes back at once: it became a
loop of its own, and the outline went on without it. The strip was then the
only face with that edge, and the solid's builder, which leaves out faces
with an edge no other face shares until none is left, dropped the whole
body. Now `SplitBlock` puts such edges aside before it looks for loops and
puts each back into the loop that passes its vertex, between the edge that
ends there and the one that starts there; where a cut meets that vertex too
and several loops pass it, into the one whose two ends lie nearest to the
edge's own.

Such an edge has the same vertex at both ends, is open (a closed curve's
middle is farther from its start than its end is), has no part outside its
vertex (the boolean's own `IsMicroEdge`) and comes once in the outline. The
patch adds no tolerance. A closed edge stays a loop, however small it is.

The edge stays on all its faces or on none, or a face would have an edge no
other face shares. `BOPAlgo_Builder::BuildSplitFaces` finds the edges to
leave out before it splits any face (`EdgesWithinVerticesLeftOut`) and splits
every face without them, also a face it would otherwise have passed on as it
is:

- an edge that lies inside a face of the operation (one of its In or section
  edges) separates nothing there. That is so where a tool's face lies in the
  wall's own plane, and in the removal of a wedge's strips and roundings
  (port test 3818's body), where the faces round the gap, extended, are
  trimmed by a general fuse.
- a face with no width left is not in the result, and its short edges go with
  it: the strip itself, where a tool's side makes its two long edges one, and
  the strip a tool swept from the wall has on its side. The latter's long
  side is a seam; it counts as a strip only where the face halfway between
  the seam's two curves lies within the vertex's tolerance.

An outline taken whole (a window inside the wall, a tool that only touches
the wall's top) was still lost: `BRepTools_WireExplorer` stopped before the
short edge when it was the last one left at its vertex and its far end was
the nearer one (it lies folded back over the edge before it), so whether
it visited the whole wire depended on the wire's first edge, and the
boolean's classifier takes a wire not visited whole for a hole. It now goes
on along an edge that starts within the wire's room in u and v there, as it
does where several edges leave the vertex.

The strip itself stays as the fillet makes it (mitcad#6156).

## Reports and tests

- 0220: mitcad#284 and the coaxial cylinders' join in
  `geometry/tests/test_boolean.cpp`, which fails without it.
- 0360: mitcad#235 and the split by tangent curves in
  `geometry/tests/test_boolean.cpp`, which fails without it.
- 0590: mitcad#235 and the nut threaded past its bore's bottom, intersected
  with the cylinder inside the bore, in `geometry/tests/test_sweeps.cpp`.
- 0680: mitcad#400 and two slabs of four quarters with treads on their rim
  in `geometry/tests/test_helical_joins.cpp` (the rim merged into one face;
  the slabs alone, a ring with a seam, as before).
- 1040: mitcad#642 and a quarter of a cylinder fused with a sector before or
  after it mirrored top to bottom (its axis down, its frame indirect),
  either first, in `geometry/tests/test_merge_reversed_axis.cpp` (the merge
  valid, one cylindrical face, the volume kept; without the patch the two
  faces stay apart wherever the other face's X direction lies behind the
  reference face's: the sector behind with the quarter first, the sector
  ahead with the sector first).
- 1285: mitcad#1280 and a block with two cavities in
  `geometry/tests/test_classifier_far_plane.cpp`: a thin pointed cavity
  whose bottom face, last in its shell, lies in the plane of a box-shaped
  cavity's bottom beyond its point, every other face of it seen almost
  edge-on from there. Points of the box-shaped cavity's bottom classify IN
  the pointed cavity's solid (without the patch they were rejected, OUT),
  points inside it OUT, and the checker accepts the block (without the
  patch `BRepCheck_SubshapeNotInShape`). The join of the reported design's
  257 bodies in `geometry/tests/test_join_many_bodies.cpp` keeps its merged
  union. mitcad#1881 and a flat shell (a rectangle swept within its own
  plane) in the same test file: points in its plane outside it classify
  OUT, and a pocketed block cut by it keeps its volume (with the patch's
  earlier form three of the points came out IN and the cut empty, as in
  OCCT's GTests BCutSimpleTest1 K1, K5, K7 and L1).
- 1695: mitcad#1819 and the chains part of
  `geometry/tests/test_dressup_consumes_face.cpp` (ctest
  `geometry.dressup_consumes_face.chains`): its third row, a concave
  two-distance chamfer of 0.99 of the strip's width along a tangent chain
  over a cylinder strip, whose reference boolean crashed in a release
  build.
- 2170: mitcad#2170 and `geometry/tests/port/p2170-vertex-met-a-period-apart.cpp`
  (ctest `geometry.port.2170`): such a face built from scratch on a
  cylinder, split by the face builder from its own edges and with a
  section line across it, in every order of the edges; and the reported
  join of 31 bodies in `geometry/tests/test_join_holds_inputs.cpp`. With
  the patch a bare rod's common with a finned rod holding it is the rod
  (mitcad#2217: the test's rods built from scratch, fins beside and over
  the rod's seam, its faces merged or not, joined with a plate, within
  1e-6 both ways; the reported design's five bare rods no more than 1e-6
  short in the union), so no patch of the common was needed. The
  reported ring's common with the union was checked within 5e-6, the
  spread of its volume about different points (mitcad#2262, above), with
  each face's vector integral of its normal and the joints of its pcurves
  recorded (mitcad#2267, above), until 2284.
- 2284: mitcad#2284 and
  `geometry/tests/port/p2284-joints-of-a-faces-pcurves-integrated.cpp`
  (ctest `geometry.port.2284`): half a cylinder built from scratch, one of
  whose edges' pcurves on its side face is changed by 1e-6 mm (the edge's
  and its vertices' tolerances 1e-5 mm), its volume the same within 1e-9
  about its middle and points 100 mm away along X, Y and Z and equal to
  pi R² H / 2 within 1e-9: the side line's pcurve ending 1e-6 short of the
  top (the joint; without the patch the volume moves by 4.2e-7 relative
  along Y), the top arc's pcurve moved 1e-6 above its 3D curve (the
  ribbon; with the joints closed alone it moves by 4.2e-7), and the half
  cylinder as built. `geometry.suite.fillet_corners`,
  `test_two_roundings_mitred_at_a_short_edge`: the removed volume within
  5e-5 of the booleans' (it failed with the joints closed alone). In
  `geometry/tests/test_join_holds_inputs.cpp` (ctest
  `geometry.join_holds_inputs`, from `MITCAD_MITCAD_REPORTED`) the
  reported ring's common with the union is checked within 1e-6 both ways
  like every body, and its volume about each of three points within 1e-9
  of the ring's; the record keeps the strips the joints leave out of an
  integration along the pcurves alone and the volumes that integration
  gave.
- 2384: mitcad#2384 and `geometry/tests/test_mirror_loft_join.cpp` (ctest
  `geometry.mirror_loft_join`): the reporter's loft, alone and with its two
  end extrusions, joined to its mirror image is one valid solid reaching
  both arms' ends with the union's volume (twice the loft's half at
  x >= 0, integrated over the height); without the patch the join refuses
  in words (geometry/src/boolean.cpp, a union that does not reach as far
  as a body it joins). The reporter's design in
  `tools/cli/tests/shell_reported641.json` (ctest `cli.shell_reported`,
  from `MITCAD_MITCAD_REPORTED`). In the OCCT lab, the case
  2384-loft-mirror-join (MitCad's loft and its mirror image as B-rep
  files, written by `test_geometry_booleans mirror_loft_join --write`): without the patch the
  section of the two sides has 4 edges and ends 0.004288 mm from
  (0, -170, 315), and the fuse has 3 faces, the loft's volume and x from
  -171.9; with it 5 edges ending on both points, and the fuse 5 faces,
  27 047 300 mm3 (6 digits), x -310.9 .. 310.9, valid. The 44 other shared
  cases are unchanged; 2384-loft-mirror-join-proxy (the same cone as a
  rational B-spline made in DRAW, by arc length and over [0, 1]) joins
  right with and without the patch.
- 2623: mitcad#2623 and
  `geometry/tests/port/p2623-closed-surface-merged-across-its-closure.cpp`
  (ctest `geometry.port.2623`): the outer half of a ring revolved from an
  exact rational circle (a surface of revolution closed in v, not
  periodic), cut to y >= 0 so that two faces meet at the circle's start,
  merges into one valid face on the trimmed periodic B-spline with the
  volume kept (without the patch the merge throws); and a half tube whose
  side is a rational B-spline closed in u, not periodic, merges into one
  face while the input's surface stays not periodic (without the patch it
  is made periodic in place). The reported design in
  `tools/cli/tests/extrude_replace_reported674.json` (ctest
  `cli.extrude_replace_reported`, from `MITCAD_MITCAD_REPORTED`): the
  reporter's Join up to the body builds with no failed merge in the
  boolean trace, and the rib ends stay merged with the rounding. In the
  OCCT lab, the case 2623-closed-surface-merged-across-its-closure (the
  same two bodies made in DRAW).
- 2934: mitcad#2934 and
  `geometry/tests/port/p2934-line-end-at-a-pole-keeps-the-lines-own-angle.cpp`
  (ctest `geometry.port.2934`): the two bowls with OCCT alone, the walls'
  intersection curves within both walls' parameter ranges, the fuse, the
  common part and the cut both ways one valid solid each of the integrated
  volume. MitCad's Join, Cut both ways and Intersect in
  `geometry/tests/test_perpendicular_revolve_combine.cpp` (ctest
  `geometry.perpendicular_revolve_combine`), and the reporter's design in
  `tools/cli/tests/perpendicular_revolve_combine_reported.json` (ctest
  `cli.perpendicular_revolve_combine_reported`, from
  `MITCAD_MITCAD_REPORTED`). In the OCCT lab, the case
  2934-perpendicular-bowls (the bowls made in DRAW).
- 2979: mitcad#2979, mitcad#2980 and
  `geometry/tests/port/p2979-crossings-near-the-closing-vertex-of-a-closed-edge.cpp`
  (ctest `geometry.port.2979`): the outlines rebuilt with OCCT alone from the
  sketch solver's poles, the notch's section and cut, the boss and the pad
  joined, the tangent boss joined. MitCad's own route in
  `tools/cli/tests/closing_point_notch_boss.json` and
  `tools/cli/tests/closing_point_pad_boss_join.json` (ctests
  `cli.closing_point_notch_boss`, `cli.closing_point_pad_boss_join`), and
  the holes and the 0.0001 mm notch of the stress items run end to end in
  mitcad#3153 in `tools/cli/tests/closing_point_hole_seam.json` (ctest
  `cli.closing_point_hole_seam`). In
  the OCCT lab, the cases 2979-closing-point, 2979-rebuilt-outlines,
  2980-closing-point-options and 2980-pad-located.
- 3037: mitcad#3037 and `geometry/tests/test_seam_booleans.cpp` (ctest
  `geometry.seam_booleans`): MitCad's Cut of the notch on the torus's seam
  and of the hole tangent at the seam's vertex, each removing what it
  removes with the torus turned away from the seam, and the Join of the
  boss crossing the spline outline before its closing vertex (overhanging
  by 1e-5 and 1e-6 mm), one valid solid of both volumes, as with both
  turned. In the OCCT lab, the cases 3037-notch-on-torus-seam,
  3037-hole-tangent-at-torus-seam, 3037-boss-crossing-near-closing-vertex
  and 3037-boss-crossing-near-closing-vertex-rebuilt.
- 3382: mitcad#3382 and
  `geometry/tests/port/p3382-tool-along-a-seam-within-tolerance.cpp`
  (ctest `geometry.port.3382`): the hole along the rounded cylinder's seam
  and the notch across the rebuilt spline plate's closing point with OCCT
  alone, each a valid cut removing what the turned hole or the notch moved
  off the closing point removes. MitCad's Cut of the hole in
  `geometry/tests/test_invalid_boolean_words.cpp` (ctest
  `geometry.invalid_boolean_words`, built since this patch where it was
  refused). In the OCCT lab, the cases
  3382-hole-and-notch-along-a-seam-within-tolerance and
  3157-hole-along-cylinder-seam-under-rounding.
- 3638: mitcad#3638 and
  `geometry/tests/port/p3638-section-line-beside-a-seam-within-tolerance.cpp`
  (ctest `geometry.port.3638`): the notch with the closing point 1e-6 mm
  outside it and its places from 1e-5 mm outside to 1e-5 mm inside, cut
  non-destructively, each a valid cut removing what the notch 1e-5 mm off
  removes and its common part the same, with OCCT alone.
  MitCad's Cut of it in `geometry/tests/test_invalid_boolean_words.cpp`
  (ctest `geometry.invalid_boolean_words`, built since this patch where it
  was refused). In the OCCT lab, the cases
  3638-notch-places-cut-non-destructively,
  3638-notch-with-the-closing-point-just-outside and
  3638-offset-arc-join-volume.
- 4527: mitcad#4527 (GitHub mitcad/Mitcad#1578) and
  `geometry/tests/port/p4527-cone-faces-merged-along-their-slant.cpp`
  (ctest `geometry.port.4527`): a ring revolved from a triangle whose
  slanted side is two edges, merged alone and as the merge after its cut
  from a cylinder, with OCCT alone: one cone face, the volume of the same
  with the side one edge, small tolerances. The reported gear in
  `tools/cli/gear-chamfer-revolve-reported-test.py` (ctest
  `cli.gear_chamfer_revolve_reported`): valid, the volume of the same Cut
  by one cone face, its centre of mass on its axis, as opened, edited and
  reopened, the excluded motor's bodies as before the Cut.
- 4518: mitcad#4518 and
  `geometry/tests/port/p4518-section-across-a-torus-seam-narrower-than-the-first-step.cpp`
  (ctest `geometry.port.4518`): the section of a torus 1000 across (tube 1)
  with the side of a hole 0.12 across on its seam meridian, the same length
  as with the torus turned away, and the Cut of the half torus by the hole
  (40 and 0.02 micrometres inside the outer rim) valid, of 4 faces and the
  volume of the turned cut, with OCCT alone. MitCad's Cut of the two stress
  items' bodies in `geometry/tests/test_torus_seam_hole_cut.cpp` (ctest
  `geometry.torus_seam_hole_cut`). In the OCCT lab, the case
  4518-section-across-a-torus-seam-narrower-than-the-first-step.
- 6132: mitcad#6132 (MitCad Cloud report #2360) and
  `geometry/tests/port/p6132-hairline-edge-within-its-vertex-in-a-split-outline.cpp`
  (ctest `geometry.port.6132`): a face with such an edge on a plane and on
  a cylinder, rebuilt, cut by a notch, by a window and from the edge's own
  vertex, in every order of its edges; its wire explored from every edge;
  the pocketed block with a notch, a touching half cylinder and a window on
  each wall, with tools flush on the wall and with a box along the strip;
  and a wedge's strips and roundings removed, with OCCT alone.
  The reported design in
  `tools/cli/pattern-notch-hairline-wall-reported-test.py` (ctest
  `cli.pattern_notch_hairline_wall_reported`). In the OCCT lab, the cases
  6132-pocket-wall-with-a-hairline-edge-cut and
  6132-wall-with-a-hairline-edge-met-flush.
