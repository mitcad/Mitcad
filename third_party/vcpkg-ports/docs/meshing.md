# Meshing: 1070, 1080, 1081, 1082, 4726

Patches to the triangulation BRepMesh takes a plane's base triangulation
from with its Delabella algorithms, and to the check of a face's wires
before it is triangulated. Back to the [port's README](../README.md).

## Overview

- **1070** makes Delabella's in-circle and orientation signs exact, so
  that nearly cocircular boundaries no longer crash it or loop it forever,
  and ends a hull that still comes out inconsistent as a failed
  triangulation (mitcad#846).
- **1080** evaluates 1070's exact signs without the heap, and from the
  differences directly where they are exact: the same triangulations in
  less than half of Delabella's time on a perforated plate (mitcad#884).
- **1081** skips, in the healer's search for crossing segments of a
  face's wires, the pairs of wires whose boxes are apart: the same
  crossings, a tenth of the time on a plate with many holes (mitcad#884).
- **1082** takes, at Delabella's start, a cocircular point beyond any edge
  of the contour, not only beyond the two at the point added last: a
  rectangular plane, whose corners 53-bit rounding could order so, is
  triangulated instead of failing (mitcad#1919).
- **4726** speeds up the mesher's two searches on a long, thin face: the
  grid of circumcircles in cells about as long as wide, huge circles bound
  only where they reach into the face or kept apart, and the classifier's
  segments indexed by bands. The same meshes; a screw's thread face of 160
  turns in a quarter of the time, a twentieth at finer angles
  (mitcad#4726).

## 1070: Delabella on nearly cocircular points

### 1070-brepmesh-delabella-exact-signs

Delabella (`delabella.cpp`, the sweep-hull Delaunay triangulation of
`BRepMesh_DelabellaBaseMeshAlgo`) lifts a plane's boundary points, with
four corners of their enlarged box, onto the paraboloid z = x² + y² and
builds their convex hull a point at a time: the faces the new point sees
are deleted, and new faces join the point to the silhouette of the deleted
ones. MitCad's view meshes planes through it in the interactive tier and,
checked, in `mitcad-cli mesh-compare`'s `checked` variant (mitcad#635,
mitcad#644).

Whether a face sees a point is the sign of an in-circle determinant, which
Delabella computed in `long double`: 64 bits of mantissa with GCC and
Clang on x86-64, 53 with MSVC and on ARM. A building's plate, a square of
1 650 mm with a concave arc of 1 200 mm radius cut from a corner, never
finished meshing on Windows: on the arc's nearly cocircular points the
rounded signs contradicted each other, and the faces a point sees were no
longer one disk (a vertex twice on the silhouette, an unseen face inside
it). The silhouette then had fewer edges than the new faces need, the face
taken as the last one added had not been written in that step, and the
walk round the silhouette followed `next` and `sew` links left from earlier
steps or never set: a null or stray pointer, or a loop that never came back
to its start (`while (pr != entry)`). With Delabella's `long double` as
`double`, the plate's points crashed it in three of the plate's four
copies; with 64 bits, a sweep of the radius from 400 to 1 550 mm at
0.01 mm deviation crashed on 12 of 230 radii and looped on 2, through
BRepMesh alone and through MitCad's meshing alike.

- `incircleSign` and `orientSign` give the determinants' signs exactly: the
  floating-point value when it exceeds Shewchuk's error bound for it
  (doubled, for fused multiply-adds), else the exact value as an expansion
  of non-overlapping doubles (J. R. Shewchuk, "Adaptive Precision
  Floating-Point Arithmetic and Fast Robust Geometric Predicates", 1997),
  with `std::fma` for the products' errors. `Face::dot` is the in-circle
  sign of the input coordinates (the lifted z no longer rounded), and the
  z of `Face::cross` the orientation's sign, which picks the Delaunay
  faces. With exact signs every point is a vertex of the lifted hull and
  the faces it sees are a disk.
- Guards, for a hull that still comes out inconsistent: a silhouette vertex
  met twice in one step, new faces other than the deleted ones plus two, a
  silhouette that is not one loop through every new face's first vertex
  (checked before anything is sewn), a missing back link, and no face that
  sees a point end the triangulation with an `[ERR]` message and 0, as
  when out of memory. The walk round the last point is bounded by the
  number of faces, the fall-back search runs over the faces on the hull,
  and vertices and faces are allocated zeroed.
- All points on one circle: the point retracted to become the cone's top is
  unlinked from the start's contour (the cone took more faces than there
  are; BRepMesh's box corners keep its input from this case).
- `BRepMesh_DelabellaBaseMeshAlgo::buildBaseTriangulation` throws
  `Standard_Failure` when Delabella returns 0: the face fails (MitCad's
  checked planes then triangulate it by the default insertion) instead of
  going on without a base triangulation.

## 1080, 1081: perforated plates

A plate with 1,187 round holes (the repo's `perf_holes` design: two such
planes, 172,924 boundary nodes each) took 2.8 s per plane in BRepMesh
alone (one thread): 1.0 s in the healer's check of its wires and 1.7 s in
its triangulation, 1.1 s of that in Delabella. With both patches 1.1 s
(the check 0.1 s, the triangulation 0.9 s, Delabella 0.49 s), the same
triangulations; in the application the design's display meshing on a cold
open fell from 2.7–2.9 s to 1.3 s, the open from 4.6–5.1 s to 3.1–3.3 s.

### 1080-brepmesh-delabella-exact-signs-in-place

Of the plate's 14 million in-circle tests, 334,000 (the points of one hole
are nearly cocircular) are too close to call in floating point and are
evaluated exactly (1070). Each such evaluation built its expansions in
`std::vector`s, dozens of heap allocations a test.

- The expansions are held in place (`Expansion<N>`, N the most components
  the operation can give), with the same operations in the same order.
- The exact evaluations are functions of their own, not inlined, so that
  their frames (the expansions in place, tens of kilobytes) are set up
  only when the floating-point filter cannot decide.
- When the six differences of the points are exact in floating point (as
  between near points), the determinant is evaluated from them directly,
  (adx² + ady²) bc + (bdx² + bdy²) ca + (cdx² + cdy²) ab with every product
  exact, far fewer components than from the differences' expansions.
- The faces made once the hull is no longer flat get only the sign of
  their normal's z (`Face::turn`), all that is read of them.

The signs are exact before and after, so the triangulations are the same;
on the plate's planes, every triangle's nodes the same, Delabella took
0.49 s instead of 1.1 s.

### 1081-brepmesh-face-checker-wire-boxes

`BRepMesh_FaceChecker` (the healer's search for crossing segments of a
face's wires) searched every segment of a wire in the box tree of every
later wire of the face: on the plate 1,187 × 593 pairs of wires, about
145 searches each, nearly all rejected at the tree's root. A wire's tree is
now searched only when the box of the wire's own segments (its tree's
root) meets it. A segment's box lies in its wire's box, and both have at
least its gap, so the searches left out would have been rejected at the
root anyway: the crossings found are the same. The plate's check took
0.1 s instead of 1.0 s.

## 1082: a rectangle's corners at Delabella's start

### 1082-brepmesh-delabella-cocircular-start-beyond-any-contour-edge

Delabella sorts its points by their lifted z = x² + y² (BRepMesh scales
each coordinate into -0.5 to 0.5, so that z is the square of the distance
from the middle of the points' box) and, while the points so far are
cocircular, grows their contour, expecting each next point beyond one of
the two edges at the point added last. A rectangular plane's four boundary
points are cocircular round the middle (an axis-aligned rectangle stays one
when scaled), so their z's are equal but for their rounding, and the
rounding orders them. With 64-bit `long double` (GCC and Clang on x86-64)
the order is that of the exact values, in which the third corner is never
opposite the fourth; with 53 bits (MSVC, ARM) it can be, the fourth corner
then lies beyond the contour's first edge, and 1070's guard ended the
triangulation as failed ("a cocircular point on neither side"). The plane
was left without a triangulation, and MitCad's checked planes made it
again by the default insertion: `cli.perf_holes_mesh` reported five planes
redone on Windows (the five square notch walls between holes centred on
the notch's sides), and of the 10 mm cube `mitcad-cli mesh-compare` meshes
first, all six. Of a sweep of 9,415 squares and as many rectangles, 287
squares and 91 rectangles failed with 53 bits, none with 64.

- A cocircular point the two edges at the last point do not take is added
  on the edge a -> b of the contour it lies beyond (the orientation sign of
  a, the point and b equal to the contour's), found by walking the
  contour; the contour goes on from it as from a point added at the last
  point (tail a, head b, the face (b, a, point) in the contour's
  orientation). The contour of cocircular points is convex, so the point
  lies beyond exactly one edge; when it does not, the guard ends the
  triangulation as before.
- Only the points the old start refused reach the walk: every
  triangulation Delabella made before is the same.

## 4726: long, thin faces

### 4726-brepmesh-long-thin-faces-delaunay-search

A screw 800 mm long (GitHub mitcad/Mitcad#1629) has a thread of five
helical B-spline faces of about 160 turns. BRepMesh measures a face's
length along each parameter with 20 chords; along a helix of 160 turns a
chord spans 8 turns, so the length came out about ten times short, and the
parameter box it triangulates in was about 3 x 785. MitCad's view meshed
the design in 8.3 s, 7.4 s of it two of these faces (mitcad#4726, the
bundle check of `app.view_thread_reported`); OCCT's meshing of the face
alone took 1.3 s at the view's settings for it and 84 s at 12 and 15
degrees. Timed in the OCCT lab, the time went to two searches:

- **The circles' grid.** `BRepMesh_Delaun::initCirclesTool` cut the box
  into 5 x 5 cells (`BRepMesh_GeomTool::CellsCount` gives few cells, at
  least 5 a side), each a fifth of the strip's length, so that every point
  inserted was tested against thousands of circumcircles: 86 million for
  29,000 nodes. Cells more than 4 times longer than wide are now cut along
  their length into cells about as long as wide, at most one cell a node in
  all and never fewer than before (5 x 1,102 for the face).
- **Huge circles.** Cutting the cells alone made the face slower (2.8 s)
  and its memory 7.7 GB: `BRepMesh_CircleTool` bound a circle to the cells
  of its box clipped to the face's box, and the triangles on the hull of
  the points inserted so far, with a vertex of the super mesh, have huge
  circles that reach into the face only along a side or ahead of the
  points; each was bound to every cell. A circle is now bound to the cells
  of the box of its part within the face's box, and one that would still
  cover more than 64 cells is kept in a list of its own that every point is
  tested against. Such circles are few at any time (the points are
  inserted along the strip, so its front is short), and a deleted one
  leaves the list when it is met. The circles found for a point are the
  same; only the order in which they come may differ.
- **The classifier.** `CSLib_Class2d::SiDans`, which BRepMesh asks for
  each surface node, tested the point against every segment of the
  boundary, five times (the point and its four corners at the tolerance):
  0.48 s of the face's 0.81 s once the circles were fast. A polygon of 64
  points or more now indexes its segments by bands of V: half as many
  bands as points, each segment in every band its V range, widened by the
  tolerance, reaches into (at most 8 entries a segment in all, else no
  index). A segment outside the point's band can neither cross the
  point's horizontal ray nor its corners' nor lie within the tolerance of
  it, so the answer from the band's segments is the whole polygon's.
  `SiDans_OnMode`, whose tolerance is the caller's, tests the whole polygon
  as before.

| The reported thread face, OCCT alone | before | after |
|---|---|---|
| at the view's settings for it (0.5 mm, 57 and 28.6 degrees) | 1,292 ms | 341 ms |
| circles inspected | 86 million | 3.2 million |
| at 0.5 mm, 12 and 15 degrees | 84 s | 4.6 s |
| the second large thread face, at 12 and 15 degrees | 115 s | 6.2 s |

Every face of the design gets the same nodes, triangles and largest
deviation as before.

## Reports and tests

- 1070: mitcad#846 and `test_nearly_cocircular_planes` in
  `geometry/io/tests/test_io.cpp`: the plate with discs of 1 200 mm and
  three radii that crashed or looped on Linux, meshed by both of the
  view's Delabella tiers, each plane's triangles covering its boundary and
  none made again. Without the patch the test crashes on Linux at the
  second radius. The patch's own validation (not committed): random,
  integer-grid and arc point sets, each triangulation checked for its area
  against the convex hull's and for empty circumcircles, with 64- and
  53-bit `long double`.
- 1080, 1081: mitcad#884. `test_face_checker_wire_boxes` in
  `geometry/io/tests/test_io.cpp`: a square with 64 holes apart has no
  crossing segments, and with two holes that overlap each other exactly
  their two edges cross. `cli.perf_holes_mesh` meshes the `perf_holes`
  design's body by the view's final tier, every face triangulated and no
  plane made again by the default insertion. The patches' own validation
  (not committed): the plate's two planes meshed through BRepMesh before
  and after, the triangulations compared (every triangle's nodes and
  every node's coordinates), and Delabella's triangulation of their nodes
  compared triangle by triangle.
- 1082: mitcad#1919. `test_rectangular_planes` in
  `geometry/io/tests/test_io.cpp`: a 10 mm cube, a 5 mm cube placed as
  `perf_holes`' notch walls and four rectangles of the sweep that failed,
  meshed by both of the view's Delabella tiers, every plane triangulated,
  its triangles covering its boundary, and none made again;
  `cli.perf_holes_mesh` expects no plane of the design redone. Without the
  patch the test fails where `long double` has 53 bits (MSVC, ARM) and
  passes with 64 (GCC and Clang on x86-64). The patch's own validation
  (not committed): Delabella alone on the sweep's squares and rectangles
  with their box corners as BRepMesh gives them, with 64- and 53-bit
  `long double` (`-mlong-double-64`), each triangulation 10 triangles
  covering the box; and on every subset of at least four of twelve exactly
  cocircular points with a box, the same results before and after.
- 4726: mitcad#4726 and `geometry.port.4726`
  (`geometry/tests/port/p4726-long-thin-faces-delaunay-search.cpp`):
  `CSLib_Class2d` answers as the whole polygon (the algorithm before the
  patch, written out in the test) for 20,000 random points and the
  vertices, middles of segments and points a fraction of and a few
  tolerances off them, on a star of 3,000 points and a strip of 6,000 three
  wide and 785 long; `BRepMesh_CircleTool` finds for 8,000 points the
  circles each lies in, tested one by one, among 3,000 small circles and
  220 huge ones centred far beside or beyond a box of 3 x 785, before and
  after a third of them is deleted; a helical strip of 160 turns, 800 mm
  long, as a B-spline surface, meshes whole (its triangles' area within
  1 % of its own). No test bounds the patch's time alone;
  `app.view_thread_reported` bounds the view's meshing of the reported
  design. The patch's own
  validation (the OCCT lab, not committed): every face of the reported
  design meshed alone by `incmesh` at 0.5 mm with the view's angles for its
  thread (57 and 28.6 degrees) and with 12 and 15 degrees, the same nodes,
  triangles and largest deviation before and after. Of the shared set's
  326 cases three differ from the chain without the patch, none of them
  through it: 3638-offset-arc-join-volume and
  4661-half-torus-holes-shell-bodies-offset-30-times vary from run to run
  (as noted under 4764), and the chain's log of
  4066-seam-cut-apart-from-the-notch-wall-edge was empty (its run was
  stopped); with the patch that case gives the lines the other chains give.
