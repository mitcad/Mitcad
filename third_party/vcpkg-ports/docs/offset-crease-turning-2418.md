<!-- SPDX-License-Identifier: MIT -->
# A crease turning inside its edge, a crease tangent at both ends, a vanishing tip: 2418, 6146

mitcad#2418, GitHub mitcad/Mitcad#641 (follow-up of mitcad#2384). Back to
the [port's README](../README.md).

## Overview

- **2418** lets the offset's intersection join (Sharp) build walls where:
  1. a crease turns from concave to convex inside its edge, its faces
     tangent at a point between: the branch along the crease is kept on
     both sides of the point and joined across it, the branch crossing it
     there dropped;
  2. a crease (one edge) flattens to tangency at both its ends: only the
     branch into the edge is kept at the offsets of its ends;
  3. a face vanishes to a point at a vertex (a rounding whose crease fades
     out there) where a further face touches it at that point only: the
     vanishing face's offset is cut by the further face's offset.

  Before, the thick solid was not done ("the offset faces do not close up"
  in MitCad) and the closed offset neither.

## The case: a three-way pipe (GitHub #641)

Loft1 from a circle of radius 170 at z = 315 (on the z axis) to one of 85 at
z = 0 centred at x = 225 (an oblique cone, its side a B-spline parametrized
by arc length), a cylinder of 170 pulled 60 up from its top and one of 85
pulled 15 down from its bottom, mirrored about x = 0 and joined (patch 2384
makes the join keep both arms), the crotch rounded 20. The Shell removes the
three end caps, 5 mm inside.

The loft's ruling at angle t round the top circle runs from
(225 + 85 cos t, 85 sin t, 0) to (170 cos t, 170 sin t, 315): its radial
component at the top is 85 - 225 cos t. The rim where the loft meets the top
cylinder is concave where |t| < 67.8 degrees (cos t = 85/225) and convex
beyond, the faces tangent at 67.8 degrees; the bottom rim the same. The
analysis gives each edge the kind at its middle.

### 1. The X at a turn

`BRepOffset_Inter3d::ConnexIntByInt` intersects the enlarged offsets of the
loft and the cylinder once for the pair (the top rim is two edges, split at
the loft's seam). The offsets are tangent at the offset of each turning
point, (62.333, +-152.773, 315) at 5 mm, and their intersection there is an
X: the branch along the rim (concave part dipping to z = 313.94 at t = 0,
convex part rising to 315.66 at t = 90 degrees and running on round the far
side of the periodic loft) and a branch crossing it, running up to the
enlarged cylinder's top (z = 387.6) and down to its bottom (z = 255), joined
by pieces of 1 to 8 micrometres. The convex part was a piece of its own that
ended 5 micrometres from the knot; on the mirrored side the section line ran
from the crossing branch into the rim's branch without a vertex, 19
micrometres off the tangency. `CheckIntersFF` took the connected block
nearest the edge's middle (the concave part with the crossing branch) and
the removal of excess edges (closed surfaces) kept the piece whose middle
lay in the direction of the nearest point: the crossing branch's piece
running down to z = 255, for both edges.

`JoinCreaseAcrossInnerTangency` (`BRepOffset_Tool.cxx`) finds the turns on
the pair's crease edges (the sign of the faces' normals' cross product along
the edge, as the face's boundary runs; a root by bisection where the faces
are tangent, not folded back), splits pieces that run through a tangency,
drops at each tangency the knot's pieces and those leaving it across the
crease (the chord over the first half millimetre; their tangent at the very
end turns off in the knot), joins the two pieces along the crease in one
vertex at the tangency (its tolerance their distance, some micrometres),
and keeps the pieces connected to them. The pieces past a turn are oriented
in the offset faces as of the other kind. Rebuilt pieces get a trimmed copy
of their curve: two pieces of one closed curve of intersection shared a
vertex at the loft's seam, which keeps one parameter per curve, and TrimEdge
then ran one of them back over the crossing branch.

The convex part runs from one edge's end round the far side to the other
edge's end. Patch 2140's distribution gave each piece to the edge nearest
its middle (here equally far from both); now an edge keeps too the pieces
nearest its own points, as a copy of its own, so that each copy is trimmed
at its own edge's neighbour (one piece trimmed at both kept the run round
the far side). `TrimEdges` keeps a piece inside a chain of an image's pieces
(the convex part of the bottom rim, between its two joints), which nothing
meets and which was removed as a piece without intersections.

### 2. The crease between the two lofts (without the rounding)

The crease where the loft meets its mirror image runs in the plane x = 0
from (0, 170, 315) down to the crotch and up to (0, -170, 315), the sides
tangent at both ends (patch 2384). `DropCrossingsPastTangentEnd` takes a
crease with one tangent end only; with both, the offsets are tangent at the
offsets of both ends, (0, +-165.173, 316.303) at 5 mm, where the crease's
branch meets its continuation past the end (up to z = 386) and a branch
round the top (the two lofts' extensions cross along the whole top circle).
The block kept was the knot's piece of 2 micrometres. Now only the branch
into the edge is kept at both ends.

### 3. The rounding's tip

Fillet5's rounding vanishes to a point at (0, +-170, 315), where both lofts
and the cylinder meet; the cylinder touches it only there. The offsets of
the two lofts meet the cylinder's offset at (+-0.059, 165, 315.665), the
rounding's offset ends at the offset of the vertex (0, 165.173, 316.303),
0.64 mm past the cylinder's offset. No edge of the shape joins the rounding
and the cylinder, so their offsets were never intersected, and the loops of
the loft's offset could not close. Now the rounding's offset (enlarged) is
intersected with the cylinder's, and the piece nearest the tip, from
(0.059, 165, 315.665) to (-0.059, 165, 315.665), is the image of the
rounding's degenerated edge there, an edge of both faces' offsets; in the
cylinder's offset the images of the two rim edges at the vertex meet it,
not each other (`BRepOffset_Inter2d::ConnexIntByInt`).

## Results

The OCCT lab's case `2418-pipe-shell` (the thick solid as MitCad's Shell
calls it: tolerance 1e-6, no complete intersection, the three end caps
open):

| body | join | without 2418 | with 2418 |
|---|---|---|---|
| reported (crotch rounded 20) | Sharp 5 mm | not done | 2.51223e6 mm3, 15 faces, valid |
| reported | Sharp 2 mm | not done | 1.01575e6, 15 faces, valid |
| reported | Rounded 5 mm | 2.5118e6, 21 faces, valid | the same |
| without the rounding | Sharp 5 mm | not done | 2.52132e6, 13 faces, valid |
| without the rounding | Sharp 2 mm | not done | 1.0185e6, 13 faces, valid |
| rounded by the kernel's fillet | Sharp 5 mm | not done | 2.5131e6, 15 faces, valid |

The closed offsets 5 and 2 mm inside (MitCad's cavity) of both bodies are
valid solids too. Without the rounding, Rounded 5 mm gives an invalid solid
before and after (not this patch's).

## 2418: a crease turning inside its edge, a crease tangent at both ends, a vanishing tip

### 2418-brepoffset-crease-turning-inside-its-edge-joined-across-the-tangency-and-a-vanishing-tip-cut

- `BRepOffset_Tool.cxx`, `JoinCreaseAcrossInnerTangency` (new; `Inter3D`
  calls it before `DropCrossingsPastTangentEnd`, its pieces taking the
  cut pieces' way out of `Inter3D`, those of the other kind with their
  orientations reversed): the turns, the end tangencies of a crease tangent
  at both ends, the split, the dropped and joined pieces, the trimmed
  copies of the pieces' curves (above).
- `BRepOffset_Inter3d::ConnexIntByInt`: the pieces nearest an edge's own
  points (16 inside it) are kept by it too, as a copy of its own
  (`MakeSplitEdge`, stored for both faces as the piece is there) where
  another edge is nearest the piece's middle; after the post-treatment, the
  tip of a face vanishing to a point (above), its piece stored with
  `Store` and bound as the image of the degenerated edge.
- `BRepOffset_Inter2d::ConnexIntByInt`: two built edges meeting at a vertex
  where such an image is among the face's edges meet it each.
- `BRepOffset_MakeOffset.cxx`, `TrimEdges`, `InsideChainOfPieces`: a piece
  inside a chain of an image's pieces gets its joints as its ends.

## Reports and tests

- The reporter's design: `cli.shell_reported`
  (`tools/cli/tests/shell_reported641.json`: the Shell Sharp 5 mm, and with
  Fillet5 suppressed; skipped without the design).
- `geometry.port.2418`: the pipe built from MitCad's loft and the kernel's
  cylinders, union and fillet, shelled by the kernel alone
  ([patch tests](opencascade-patch-tests.md#2418)).
- The OCCT lab: `2418-pipe-shell` (before and after),
  `2418-offset-group-samples` (OCCT's offset cases whose logged result
  changed in one group run: the same with and without the patch).

## Known limits

- A turn is joined only where exactly one piece along the crease leaves the
  tangency on each side; a crease turning back and forth within a tenth of
  a millimetre, or one whose X has a crossing branch running along it
  (within 25 degrees), is left as before.
- The vanishing face is cut only where its other edges at the vertex are
  tangential and the further face's edges at the vertex have images.
- The arc join (Rounded) is not this patch's: the valid solid of the table
  above crossed itself along the convex parts of the rims. Patch 6761 splits
  such an edge at its turns there
  ([patch tests](opencascade-patch-tests.md#6761)).

## 6146: the section along the crease computed on both offsets

### 6146-brepoffset-crease-join-on-unevenly-parametrised-sections

mitcad#6146: a tube of radius 50, a loft from its end to a stadium and the
stadium extruded on, shelled 2 mm inside with both ends open. The loft's
edges with the tube and with the stadium's sides each turn at four points.

At a turn the offsets of the two faces touch. The walk along two surfaces
that touch is near both of them all along but not near their intersection,
since they part so slowly there:

- it ran microns beside it: 2.6 at a corner of the stadium 0.25 mm from the
  turn, 5 on the stadium's straight sides, whose creases turn just past
  their ends. The offset faces' edges trimmed by it ended microns apart,
  more than their vertices' tolerances, the faces beside the corner lost
  their wires, and the wall came out closed over its open ends;
- it crept in steps of hundredths of a micron, and its approximation keeps
  the walk's parameter: a hundred millimetres of the section in the last
  hundred-millionths of it, or half of it within microns of a turn;
- it ended up to 0.09 mm short of the turn, swung past it and came back, or
  gave one stretch twice;
- it left 35 mm of a rim out, the gap closed by a vertex as wide as that, or
  the 11 mm from a turn to the corner beside it;
- it crossed the seam of a face at another point from either side, leaving
  slivers of 20 to 75 microns there.

Which of these it is changes with the body's proportions and with the way
the loft's surface runs, by the last digits: a body rebuilt with a surface
1e-7 off passed where the original failed, and with other patches below this
one, which change the walk's steps, other bodies failed.

So the walk is not used for the curve there any more. In the plane across
the crease the two offsets cross at one point, at an angle, and Newton's
method on both surfaces finds it to the last digits (`OnBothInPlane`). In
`BRepOffset_Tool.cxx`:

- `StretchOfCrease`: the section of a crease that turns is found along the
  crease's own edges, from the middle of a stretch, where the crease's
  nearest points on both offsets start it, outwards: from one turn to the
  next, or from the last turn to the crease's end.
- `OnwardsToBounds`: past the crease's end it goes on along the direction
  across both normals, in steps as short as it bends, to a bound of the
  enlarged offsets, as the walk's section does.
- `EdgesThrough`: where it crosses the seam of a face it is split, at the
  point of that seam on the other offset (`OnBothAtParameter`), one point
  for the pieces on both sides. Only a face that goes all the way round its
  surface has a seam (`GoesRound`). The round end of an extruded stadium at +X
  runs from -90 to 90 degrees of its cylinder, over the parameter where the
  cylinder starts again; its enlarged offset runs from 252 to 468 degrees.
  Split there, as it first was, one part got its curve from 0 to 108 degrees,
  a turn beside the face. That face got no loop, and the wall came out closed
  over its open ends or broken: with the turns in the round ends (radius 50
  and 60), not with them on the straight sides (40).
- Where every edge of the crease is reached so, these edges are the section,
  and none of the walk's pieces is used; since port patch 7807 the walk is not
  made then ([repeated work](repeated-work.md#7807-the-section-along-a-crease-that-turns)). Where not, the stretches between
  two turns are taken so and the rest from the walk's pieces: the offsets
  may touch again just past the crease's end, where the next crease turns
  within hundredths of a millimetre of the corner.
- `ExactPiece`: there a piece of the walk that ends at a turn (past the last
  turn, or across a seam) tells which stretch it is; points along it are put on
  both offsets in the planes across it. The same for the pieces of a crease
  with no turn inside it that goes on past an end in one that turns
  (`FadesIntoATurn`), where `SectionOfFadingCrease` (below) does not find
  their section: the straight sides beside a turn in the half circles, or the
  half circles beside one on the straight sides (a tube of radius 40). Its
  faces are nearly tangent at that end (a sine of a quarter at most, half the
  middle's), and the edge that runs on from it there turns. Not elsewhere: at
  a wide angle the walk is as exact as it says, and the edges
  beside it are fitted to that (the shared cases 3725, 4249 and 4257 lost
  their walls). The small angle alone was asked first, and lost two bodies:
  - a plate, loft and tube split where the loft's rim turns, 2 mm outside
    with arcs (6339-outside-section-kept-short-of-touch): each piece of the
    rim ends where the offsets touch, to a sine of 1e-10. The walk stops
    0.0007 short of that point, within its tolerance of 1e-4 to 5e-4; the
    curve computed again ended at the same place, exact to 1e-6, and no
    longer reached it. Port patch 6339 puts that end on the touch;
  - a plate 60 x 30 x 4 under a tilted loft, 2 inside with port patch 6614:
    its rounded corners have a sine of 0.18 and 0.21 at an end and no turn is
    near.
- `SectionOfFadingCrease` (mitcad#7260): the whole section of such a crease,
  found along it from its middle past both its ends to the bounds of the
  offsets, as `StretchOfCrease` finds that of a crease that turns. Its edges
  are the chain of all edges common to the two faces (the half circle at +X
  is two, split at the loft's seam). See
  [a turn within microns of a corner](#a-turn-within-microns-of-a-corner).
- `EdgeThrough`: the curve in space and those on both offsets go through the
  points over the curve's length. The points lie closer where the curve
  bends and towards a turn (`PointsAlong`), and more are added until the
  curve is within 5e-7 of the offsets' intersection between them. The last
  0.05 mm to a turn, or a quarter of the way to the crease's end where that
  is nearer, runs straight on to the offset of the turn itself, a point of
  both offsets. The curves are 1e-5 or less apart, which is the
  edge's tolerance; the walk's were up to 5e-3.
- Where a point is not found, the walk's curve is no B-spline, or the result
  is no nearer to the offsets than the walk was, the walk's piece is taken as
  before.

And the walk's pieces are told apart by length:

- `OwnRun`: a piece's curve and its curves on both offset faces are the runs
  of the section's B-splines between the piece's ends, their knots moved by
  one linear map to the piece's length, the same points exactly. As a trimmed
  part of the section its end was read 0.15 mm off the vertex it was cut at
  (an adaptor takes a parameter within 5e-10 of its range's end for the end).
- A piece's direction at a turn is the chord to the point half a millimetre
  away, or half as far as the crease's end where that is near: past it the
  enlarged offsets' section turns off at once (tubes of radius 47 to 49,
  where the turn is 0.1 mm beside the stadium's corner). It was the chord to
  a point tens of millimetres round the crease, or to one still in the X's
  knot, and the piece along the crease was dropped as a crossing one.
- A piece given twice is taken once, the one whose curves agree better
  (`GapOfCurves`, `ParamsAlong`).
- A turn in the last thousandth of an edge counts too, unless the faces are
  tangent at that end (to a sine of 1e-4) and the turn is within 1e-4 mm of
  it: with a tube of radius 47 it is 0.011 mm beside the corner, with one of
  46.849 it is 0.0005 mm beside it and the sine at the corner is 3e-6.
- The piece's kind, concave or convex, is read at the point farthest from
  its ends, not at the middle of its parameter, from samples of the crease
  that close in on each turn from both sides.

The loft from the stadium down is another body: it starts at a corner of the
stadium, on the ray through that corner on the circle, so its side is
twisted a little and its offset's seam lies 0.02 to 0.05 mm beside the
corner. The section past the last turn is split at that seam, and the
faces' edges have to meet there:

- Where the walk's pieces are taken, a piece of the walk that joins on to a computed one is computed too. Its
  end on a seam is put on both offsets there (`OnBothAtSeam`), an end inside
  both faces in the plane across both normals (`OnBothInside`); the shared
  vertex moves with it.
- `TangentCorner` (`BRepOffset_Inter2d.cxx`): a corner of a face where the
  faces beyond its two edges run on into each other along a tangent edge, as
  the stadium's straight side and round end do. An edge's image is the whole
  section of two enlarged offsets; past such a corner the two images run on
  side by side, microns apart. The pieces that hang on the far end of the
  one that passes the corner border no face, and `PiecesPastCorner` takes
  them out for all faces before `BRepOffset_MakeOffset::IntersectEdges`
  intersects anything. Left in, one of them was taken for the piece at the
  corner.
- `SeamBesideTangentEdge`: the seam ends on the image that crosses it before
  the tangent edge's offset; the other one crosses it past that, where it
  borders nothing. The seam ended where the two images touched, 1.4 microns
  or 8 mm off the offset face's border.

The finished offset faces are intersected once more, a pair once for each of
its edges, and a section they have already is not stored again
(`RunsOnPieces` in `BRepOffset_Inter3d.cxx`). Patch 5367 finds the walk's
section between two turns there. It ends 0.7 of a micron off the computed
one: within the tolerance of its end's vertex, but not within its edge's
(0.06 of a micron), by which the two were compared. Stored beside the first
it crossed that 50 times, the loft's offset lost its wires and the wall of a
tube of radius 60 came out closed. An end is compared by its vertex's
tolerance now.

Tests: `geometry.port.6146` ([patch tests](opencascade-patch-tests.md#6146)),
`geometry.shell_round_to_stadium` and the OCCT lab
case `6146-round-to-stadium`.

### A turn within microns of a corner

mitcad#7260. The turns of the loft's edge with the stadium lie on the straight
sides with a tube narrower than 46.85, and in the half circles with a wider
one. Near that radius they are close beside the corner between the two:

| Tube's radius | Turn from the corner, mm | On | Sine at the corner |
|---|---|---|---|
| 46.8 | 0.026 | straight side | 1.8e-4 |
| 46.84 | 0.0052 | straight side | 3.5e-5 |
| 46.849 | 0.0005 | straight side | 3.2e-6 |
| 46.86 | 0.0009 | half circle | 3.6e-5 |
| 47 | 0.013 | half circle | 5.3e-4 |

The walls of 46.8 to 46.86, 1 mm, came out closed over their open ends, for
three reasons:

- Of 46.8 the turn was found and the straight side's section was right. The half
  circle at +X, which has no turn, had its section from the walk in two
  pieces, split at the loft's seam. One had a tolerance above 1e-4 and was
  computed again; the other's was below, and it stayed as the walk made it.
  Past the corner the two sections run on side by side, so microns
  there move the point where they meet by hundredths of a millimetre. A
  tolerance does not say how near a walk is to the intersection where the
  surfaces nearly touch, so it is not asked any more.
- From 46.84 to 46.86 the turn was not counted, as the faces were tangent at the
  corner to a sine of 1e-4. The crease was then taken for one tangent at
  both its ends (2418's second case). `OnwardsToBounds` gave up there by the
  same limit; now it goes on where the points come from a touch
  0.1 mm away or less, down to a sine of 1e-7.
- There the neighbour's walk ran from its section into the branch that
  crosses it at the turn, or the pave filler joined both in one vertex. No
  piece of it was the section past the corner, so the section is
  not taken from the walk (`SectionOfFadingCrease`).

MitCad's cavity (the body less its closed inward offset, tried where the
kernel's wall is refused) built nothing on these bodies for the same
reason: that offset is made by the same join of the same creases, with the
removed ends moved out. With the patch it is a valid solid too (46.8, 1 mm).

The reported body's Rounded wall, 2 mm: the arc join gives an edge one kind,
a tube or the offsets' intersection, and these edges are each in part. The
kernel's wall and the closed offset of the body as it is are not valid.
MitCad's shell splits such edges where they turn since mitcad#5367
(`geometry/src/changing_edges.hpp`), before the cavity's own offset, and the
kernel builds the wall of that body: valid, 23 faces, 113784.936 mm3 (113784.943
integrated with the tubes). Nothing of this patch is needed for it.

The 1 mm Rounded wall of the split body needs it. A stretch of the loft's rim
between two turns has offsets that touch at both its ends. From about 1.2 mm
down the walk gave nothing along some of them, so patch 5367's
`SectionBetweenTouches` had no curve to take, the loft's inside kept its
untrimmed border and the wall was not valid. The section is then found along
the edge from the one touch to the other (`SectionFromTouchToTouch`), only
where the walk left the edge without a piece.

Round the stadium's ends the walk gave pieces, but one could stop short of the
touch at the turn: by 1.5e-4 mm with radius 50 and the stadium extruded from
its profile, by 1.3e-3 with radius 60. Its end and the end of the section on
the other side of the touch were two vertices, and the tube between them did
not close. Such a piece is computed again on to the touch, and so is
one joined on to it, so that both meet at one point of the loft's seam
(`PiecesOnToTouches`). A piece that reaches the touch within the vertices'
tolerances is not changed.

The walls of radius 40, 46.8, 48, 50 and 60, 1 mm, are valid now, within 1e-6 of
the integrated volumes; the 2 mm ones are the same as before.

Known limits: a turn within 1e-4 mm of the crease's end where the faces are
tangent is taken for the end. A section
whose curves are not B-splines is joined from the walk's pieces as before.
Where the section is joined from the walk's pieces and the walk leaves the
crease for millimetres beside a turn, its piece is not known for the one
along the crease and the thick solid is not done.

### Round the ends of a short stadium

mitcad#7284, port patch 7284. With the stadium's centres 60 from the axis
instead of 90, the Rounded walls of the split body (radius 50, 1 and 2 mm) were
not valid with patch 6146 alone: the tubes at the stadium's rim and the insides
of the stadium were missing, and the loft's inside was not trimmed. The first
face without a closed wire was the inside of a round end of the stadium. Its
section with the loft's inside stopped short of the points where the two touch,
and the edges of the rim's tubes start at those points:

| Wall, mm | Short of the touch, mm | Sine of the offsets there | A ten-thousandth of the piece, mm |
|---|---|---|---|
| 2 | 0.00255 | 6.3e-5 | 0.00253 |
| 1 | 0.00388 | 8.9e-5 | 0.0027 (the undivided end), 0.0017 |

The walk ends where the surfaces' normals are parallel to a cosine of
0.999999999, a sine of 4.5e-5. How far that is from the touch depends on how
slowly the surfaces part, and `PieceOnToTouches` asked for a ten-thousandth of
the piece's length. Now an end where the offsets are tangent, to the sine of
1e-3 that tells a touch, is computed on to the touch within the last 0.05 mm,
the stretch that `ExactPiece` replaces in any case.

### Round an end cut by the loft's seam

mitcad#7352, port patch 7352. With the centres 45 from the axis and a tube of
radius 45 or 50 the Rounded walls, 1 and 2 mm, were still not valid. No section
stopped short of a touch there: the walk gave none at all round the stadium's
ends, since the offsets part so slowly. Round the undivided end the section was
found along the edge from touch to touch (`SectionFromTouchToTouch`, mitcad#7260;
with radius 45 and 2 mm the walk gave that one). The other end is cut in two by
the loft's seam, each half has a touch at one end only, and neither was taken:
the inside of that round end was the first face without a closed wire. Now the
edge is followed, at an end that is no touch, into the one other common edge
that goes on from there, up to a touch at either end. The section is computed
along all of them and split at the seam, as the walk's own is.

The search also replaces pieces of the walk that do not lead from the one touch
to the other (`RunFromTouchToTouch`). How near to a touch the walk comes depends
on its steps, so a change of the walk elsewhere moved the fault from wall to
wall: the section along the tube's end stopped 0.037 mm short of the touch, under
a vertex the pave filler had widened to 0.074, and counted as reached. The bound
is now that of `SectionBetweenTouches`: ten times the piece's own tolerance, or a
ten-thousandth of its length.

Not where the two offsets share an edge along that stretch already: the Sharp
join cuts them to each other, and then each pair is intersected once more. A
second section there, microns beside the first, left the wall not done.
