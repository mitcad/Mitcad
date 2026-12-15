<!-- SPDX-License-Identifier: MIT -->
# A removed face beside roundings: the arc join (2463), the wall strips (2462) and the top crossed past its edges (4166, 4372, 4473, 4483, 4482, 4657)

mitcad#2463, mitcad#2462, mitcad#4166, mitcad#4372, mitcad#4473, mitcad#4483, mitcad#4482 and mitcad#4657, GitHub mitcad/Mitcad#645.
Follow-ups of [2433](offset-vanishing-beside-removed-face-2433.md). Back
to the [port's README](../README.md).

## Overview

- **2463** closes a face whose offset vanishes beside a removed face in the
  arc join (Rounded) as patch 2433 does in the intersection join (Sharp): a
  box with its top edges rounded 2 mm, shelled inside with its top open,
  Rounded, by 3 or 4 mm: before, no result; now one valid solid, the same as
  Sharp gives. (OCCT's own `offset/compshape/A3`, an arc-join thick solid
  marked as giving a wrong volume, gives the right one or the wrong one
  from run to run on one build: 3 runs in 8 wrong with both patches,
  whose code does not run there, no face vanishing in it.)
- **2462** opens a removed face that every face round it meets tangentially
  where the wall is no thicker than their rounding: the faces' offsets run
  under it, parallel to it at its edges, and never meet it. The wall now
  ends at each of its edges in a strip along the normal from the edge down
  to its offset, Sharp and Rounded. The same box by 1 mm, and GitHub #645's
  loft with its rounded top open by 1 and 2 mm (the report's shell: 2 mm
  with 2 mm roundings), give one valid solid each. On the way the
  intersection of two roundings' offsets that touch at an end of their
  common edge is cut there (a mitre's offset ran on past that point and
  across, and the offset faces got no loop): OCCT's thickening of an open
  shell with rounded edges, Sharp, gives the right wall now too.
- **4166** keeps such a removed face as the wall's end where the offsets of
  faces past its edges cross it: a notch cut across a rounded top edge
  whose back wall lies within the rounding's reach, nearer the top's edge
  than the wall's thickness. Sharp: before, a thick solid done and invalid
  (about 1.2e15 mm3); now one valid solid, the wall ending on the top's
  plane over the notch and in strips elsewhere.
- **4372** does the same where the top is round (a cylinder's rounded top
  edge, a closed spline's): the back wall's offset crosses the top only
  between the notch sides' offsets, which pass outside it, and meets the
  rounding's offset past the top only along the middle of their edge; and
  on bodies hundreds of millimetres across. Sharp: before, done and invalid
  or not done; now one valid solid of the expected volume.
- **4473** makes the arc join fail, named, where it cannot build such a
  wall: the same cylinder Rounded, whose shallow notch's sides and bottom
  vanish beside the tubes along their edges, or whose top the back wall's
  offset crosses. Before, done and invalid (and a pocket of that kind
  in a plain cylinder done and valid without the pocket); now not done,
  with BRepOffset_VanishingBesideTube or BRepOffset_TangentCapCrossed.
  Building those walls is left to mitcad#4482 and mitcad#4483.
- **4483** builds the crossed top's wall in the arc join: the cylinder at
  back 17.0, inside, Rounded, failed (4473; before that done and invalid,
  9286.59 mm3). Now it gives one valid solid of the expected 8237.354 mm3.
  The top stays the wall's end over the notch. The back wall's offset and
  the tubes along the notch's inner corner edges, carried on past those
  edges' ends, end on the top's plane. Elsewhere the wall ends in the strip
  along the top's edge, which ends on the tubes.
- **4482** drops a face whose offset vanishes beside a tube in the arc
  join: the cylinder's shallow notch at back 18.5 (inside and outside) and
  17.6 (inside), the same notch as a pocket in a plain cylinder, and
  4166's block at 18.5, which 4473 refused. The tube along the face's edge
  is cut by the offset of the face across it instead. Now each gives one
  valid solid of the expected volume. A face beside a tube that vanishes
  otherwise (a thin neck's sides, two slivers meeting at a corner) is still
  refused, named.
- **4657** builds the same wall, Rounded, where the top is a sphere cap
  (mitcad#4591's body with the notch at 17.0 and 17.6) and on 4372's
  spline extrusions (normal, thin and huge): the loops at a point where
  two sections start together take the one the face's outline turns onto
  (`BRepAlgo_Loop`), a section on a whole circle the extended face meets
  is the arc nearer the edge extended (`ExtentFace`), and on a body metres
  across the tube's point on the strip's section is held both ways. Each
  gives one valid solid of the expected volume; before, none was done.

## The cases

A box 40 x 30 x 20, its four top edges rounded r = 2 (their mitres meeting
the box's sharp vertical edges), its top removed, shelled inside by w:

| w | Sharp before | Sharp after | Rounded before | Rounded after |
| --- | --- | --- | --- | --- |
| 1 | no result | 3822.8 mm3, valid | 3822.8 mm3, invalid | 3822.8 mm3, valid |
| 2 | no result | no result | no result | no result |
| 3 | 10010.9 mm3 (2433) | the same | no result | 10010.9 mm3, valid |
| 4 | 12618.9 mm3 (2433) | the same | no result | 12618.9 mm3, valid |

GitHub #645's body (a loft cut to a slot with round ends, its top edges
rounded 2 mm, split at its fillet's crease as MitCad's shell splits it; the
lab's `2415-loft-slot-split.brep`), the loft's top removed:

| w | before, Sharp and Rounded | after, Sharp | after, Rounded |
| --- | --- | --- | --- |
| 1 | no result | 9595.7 mm3, valid | 9595.6 mm3, valid |
| 2 | no result | 18284.9 mm3, valid | 18284.9 mm3, valid |
| 3 | no result | no result | no result |

### 2463: the arc join beside a vanishing rounding

In the arc join the faces whose edges a removed face (a cap) shares are
extended to it (`ToContext`), and `ContextIntByArc` stores each cap edge's
offset as the section of the cap with its neighbour's offset. Where that
neighbour is a rounding whose offset vanishes (w > r, patch 0100), neither
did anything: the face beyond the rounding (the box's side) was not
extended, the cap got no section there, and the offsets did not close.
Now the face across the vanishing faces from the cap's edge (the pairs
patch 2433 has `FindVanishingFaces` give for a cap) is extended to the cap
instead, and its section with the cap becomes the image of the cap's
edge, which `ContextIntByArc` stores with that face. Only where the
section runs inside the cap (its middle inside the cap, not on its
boundary): at w = r it lies on the cap's edge, and the offset fails as
before.

### 2462: strips along the normal where the offsets never meet the cap

Where every edge of a cap bounds a kept face tangent to it there (G1:
the edge's continuity, or `ChFi3d::IsTangentFaces`) whose offset does not
vanish, no kept face's offset meets the cap: at a tangent edge the
offset runs parallel to the cap at the wall's distance. The cap was
intersected all the same, gave no section, and the thick solid failed
(Sharp) or came out invalid with the offset edges stored as sections they
are not (Rounded). Such a cap is now taken out of the caps before the
offset (and out of the images `SetFaces` gave it): its edges are free
edges of the offset, as in an open shell, the offset ends at their
offsets, and `MakeMissingWalls` (the thickening's walls at free edges),
restricted to those edges, builds the strip from each edge to its offset.
`MakeThickSolid` glues the strips with the shape and its offset.
`Clear` empties the walls, which an earlier run left behind.

The intersection join had one more fault at such free edges: two
roundings mitred at a corner (both tangent to the top at the corner's top
vertex) have offsets tangent to each other at that vertex's offset, and
the intersection of their enlarged offsets is two ellipses crossing there.
`CheckIntersFF` keeps all their pieces (one connected block), and with no
cap to trim them the rounding's offset got no loop (an enlarged face kept
whole, or none). `DropBranchesAtTangentEnd` (after
`DropCrossingsPastTangentEnd`, where that changed nothing) cuts the
section at that point: where the faces are tangent at an end of the
reference edge and not at its middle, of the pieces meeting at the end's
offset point only the one going back along the edge is kept, with the
pieces joined to it elsewhere. OCCT's thickening of the box's open shell
(`thickshell`) was wrong in the same way, Sharp: an untrimmed face and a
volume of -2.2e8 mm3; now 3822.8 mm3, valid.

### 4166: the top crossed by the offsets of faces past its edges

A block 60 x 40 x 25, its top edges rounded 4, a notch 4.8 wide and 12.5
deep centred on the top's edge at y 20, its back wall at y = b, shelled
inside by 2 with the top removed, Sharp. With b inside the rounding's
reach (y 16 to 20) the notch cuts the rounding, not the top: every edge of
the top still bounds the rounding tangentially and patch 2462 takes the
top out of the caps. But where b < 18 the rounding's offset vanishes
between the top's edge and the back wall (their offsets would meet at
y b - 2, past the top's edge at y 16), and the offsets of the back wall
(y b - 2) and of the notch's sides (x +-4.4) cross the top's plane inside
its outline. Nothing ended them there: the back wall's offset stopped on
the vanished part of the rounding's offset (z 22.96 at b = 17.6), the
sides' offsets ran on, and the thick solid came out done and invalid.

| b | before | after (one solid) | expected |
| --- | --- | --- | --- |
| 17.6 (the report) | done, invalid, about 1.2e15 mm3 | 13963.82338 mm3, valid | 13963.82339 |
| 17.0 | done, invalid, 13855.0173 mm3 | 14005.02154 mm3, valid | 14005.02155 |
| 17.9 | 13942.96102 mm3, valid | the same | 13942.96103 |
| 18.5 | valid (the strips of 2462) | 13909.37605 mm3, valid (the patch takes no part) | |
| no notch | 13828.7 mm3, valid (the report) | 13828.69602 mm3, valid (the patch takes no part) | |

(The expected volume is the body's less the cavity: the rounded block's
cavity, the box 56 x 36 x 21 from 2 up with its top edges rounded 2 and
the slab 52 x 32 x 2 over it, less its part past the notch's offsets.)

`FindCapsMetTangentially` now looks, for each such cap (intersection join,
inward), for the faces beside the tangent faces whose offsets meet the
tangent face's past the cap's edges (`OffsetsMeetPastCap`: at five
stations along their edge the offsets of the planes tangent there meet
over the cap's inside; the back wall) and the faces beside those and the
tangent face (the notch's sides). With such faces the cap stays a cap,
together with its strips (`MakeCapStrips`: each edge swept along the
inward normal, the faces taken as caps of their own). Then:

- `CutImagesPastTangentCaps`: the images of the past edges (the back wall
  with the rounding, or where those offsets do not meet the faces' own
  offsets of that edge) leave the faces; the images of the edges beside
  them (the notch's sides with the rounding) end where they cross the
  strip, and the other sections that ended on those (the back wall with
  the notch's sides) end where they cross the cap's plane.
- `ContextIntByInt` intersects the cap and the strips with the offsets of
  the faces crossing them, and `TrimSectionsOnTangentCaps` trims those
  sections between the ends made above and the cap's edges, cut there into
  pieces: the cap keeps the pieces between the sections, the strips the
  others. The caps' own 2D intersections leave these out (the caps are
  built the other way round, and would orient the vertices they find the
  other way).
- `MakeLoops` takes the cap's tangent edges as edges between caps,
  `MakeThickSolid` puts their pieces into the kept faces beside them and
  `SelectShells` counts the pieces among the free edges.

The wall then ends on the top's plane over the notch (between y b - 2 and
16, x -4.4 to 4.4) and in strips along the top's edges elsewhere.

### 4372: the top crossed only between the sides' offsets

The same notch on a cylinder of radius 20, 25 tall, its top edge rounded
4 (the flat top a disc of radius 16), walls 2, the top removed, Sharp.
With the back wall at y = b = 17.6 its offset (y 15.6) crosses the disc
only between x -3.55 and 3.55, inside the offsets of the notch's sides
(x +-4.4), which pass outside the disc and cross neither the top nor, over
it, the strip; it meets the rounding's offset outside the top beside them
(x 3.55 to 4.4, the corner the sharp join grows round the notch). 4166's
trim found no vertex made on the back wall's section with the top (its
ends lie on the top's edge), left the sides' sections with the top and the
strip whole, and dropped the back wall's image with the rounding entirely
(its faces' offsets meet past the top along the edge itself): done,
invalid, two shells. With b = 17.9 the offsets of the back wall and the
rounding meet past the top only along the middle of their edge (four of
the five stations), and the top was not kept as a cap at all (the strips
of 2462 alone): done, invalid, -4.4e14 mm3.

| body | before | after (one solid) | expected |
| --- | --- | --- | --- |
| cylinder, b 17.6 (the report) | done, invalid, 2 shells, 28200.4 mm3 | 8229.24 mm3, valid, 18 faces | 8229.2 |
| cylinder, b 17.9 | done, invalid, -4.4e14 mm3 | 8210.31 mm3, valid | 8210.3 |
| cylinder, b 17.0 | 8270.15 mm3, valid | the same | 8270.2 |
| cylinder, b 18.5 | 8178.11 mm3, valid (the strips alone) | the same | 8178.2 |
| the cylinder a fifteenth as large (radius 1.5, walls 0.15) | done, invalid, 26.75 mm3 | 6.35172 mm3, valid | 6.3518 |
| 4166's block forty times as large | not done | 8.93564e8 mm3, valid, 33 faces | 8.9356e8 |
| a closed spline extruded 25, rounded 3.2, notch 3.8, walls 1.6 | not done | valid, 18 faces | the construction, within 1e-5 |
| the same 1000 tall, rounded 130, notch 150, walls 64 | not done | valid, 18 faces | the same |
| the same 1 tall, rounded 0.4, notch 0.48, walls 0.2 | not done | valid, 18 faces | the same |

(Expected: the body's volume less the cavity's, the cavity being that of
the same body without the notch less the notch grown by the wall; on the
cylinder built exactly, a cylinder of radius 18 from 2 up, its top edge
rounded 2, and the disc of radius 16 to the top. The volumes integrated
by Gauss-Kronrod, `vpropsgk`: `vprops` scatters by percents on the spline
offsets, where the thick solid and the construction leave nothing of each
other in a boolean cut.)

What changed:

- `OffsetsMeetPastCap`: the offsets meeting past the cap at one of the
  five stations is enough (on the round top they do so along the middle of
  the edge only).
- `CutImagesPastTangentCaps`: an image of an edge past the cap with
  vertices kept (outside the cap) is not dropped: between two vertices kept
  it is cut out where it lies past the cap's edges, and the pieces left,
  each ended where it crosses the strip at a vertex made there, stay the
  edge's images (the edge leaves the edges without image). Every vertex
  made where an image crosses the strip is taken onto the strip's surface
  itself (`CrossingOfCapEdges`: the classification of its foot in the cap
  settles it only within the classifier's tolerance), and two vertices past
  the strip on one side make one vertex.
- The offsets of the faces past the cap's edges are intersected with the
  strips too, every section kept (no reference edge: the back wall's
  offset crosses the cylindrical strip once each side of the notch).
- `TrimSectionsOnTangentCaps`: a section with no vertex made on it ends
  where it meets the cap's edges round its longest stretch lying on the
  cap when it is the cap's section with the offset of a face past the
  edges (`EndsOnCapEdges`); any other such section (of a notch's side
  passing outside the top, or on a strip) leaves the faces. A section's
  ends lying on the cap's edges count among its crossings with them
  (`SectionCrossings`: the extrema between curves leave out the ends of
  the ranges, and a section of the cap is bounded by it; on a closed
  spline's edge the side's section was trimmed to the far crossing).
- `PutMadeOnStripSections`, after the 2D intersections: a vertex made on a
  strip that the 2D intersection on the tangent face's offset did not put
  on the strip's section with that offset (on the block forty times as
  large, the rounding's offset 80 round, the crossing at the very end of
  the image lay outside their tolerance in the surface's parameters) is put
  there, oriented as `EdgeInter` orients it, so that the section is cut
  there and its piece past the notch dropped.

### 4473: what the arc join cannot build fails, named

The cylinder of 4372 (radius 20, rounded 4, the notch 4.8 wide and 12.5
deep, its back wall at y = b), its top removed, by 2: inside with the arc
join, outside with both joins. The notch reaches only 1.5 (b 18.5) to 3
(b 17.0) into the cylinder's side at its middle.

- Inside, Rounded, b 18.5: the notch's sides (their offsets at x +-4.4,
  between the tube along their edge to the back wall at y 18.5 and the
  cylinder's offset, radius 18, at y 17.45: turned inside out by 1.05)
  and its bottom (its offset at z 10.5, between that tube's line at
  y 18.5 and the cylinder's offset at y 18 at its middle, 17.84 at its
  ends: by 0.5 to 0.66)
  vanish. The arc join keeps every face with a tube along an edge
  (`FindVanishingFaces`: "the tube would lose a side"): the faces' offsets
  stayed with their own outlines, the cylinder's offset got no edge at
  its top (z 21) and the result was done and invalid, 8151.65 mm3 (the
  wall's volume 8153.148: the body less the plain cavity less the notch
  grown by 2 with round edges and corners).
- Inside, Rounded, b 17.6: the sides vanish (by 0.15), the bottom stays
  (a strip 0.24 to 0.4 wide); the back wall's offset (y 15.6) crosses the top
  too. Done and invalid, 9211.36 mm3 (expected 8199.571).
- Inside, Rounded, b 17.0: no face vanishes (the sides' offsets a strip
  0.45 wide); the back wall's offset (y 15) crosses the top, which only
  the intersection join keeps as the wall's end (4166): the top's strip
  (from 2462) stayed open where the tubes along the notch's inner corner
  edges (ending at z 24.83, where those edges meet the rounding) and the
  back wall's offset cut the rounding's offset under it. Done and invalid,
  9286.59 mm3 (expected 8237.354).
- Outside, Rounded, b 18.5: the notch's bottom (its offset at z 14.5,
  between the back wall's offset at y 20.5 and the tube along its edge to
  the cylinder's side at y 20.0: by 0.5) and sides (between y 20.5 and
  the tube along their edge to the side at y 19.86: by 0.64) vanish. Done
  and invalid, 10489.88 mm3 (the closed offset of the same body, outside,
  is not done either).
- Outside, Sharp at 18.5, 17.6 and 17.0, and Rounded at 17.6 and 17.0:
  valid, the closed offset's volume less the body's less the slab over the
  top (10543.43, 10586.93, 10616.71; 10444.14, 10472.09 mm3).

The same notch as a pocket in a plain cylinder (z 12.5 to 20), closed,
inside, Rounded, at b 18.5 and 17.6: done and valid, 21375.4 mm3, the
volume of the plain cylinder's offset (radius 18, 21 tall): the pocket's
faces left out with their tubes. At b 17.0: 21128.38 mm3, exactly the
cylinder less the pocket grown by 2.

`FindVanishingFaces` now judges, with the arc join, the faces with a
tube along an edge as it judges the others (`VanishesBetween`: the images
at the tube's edge moved along the normal, at the other edges where the
offsets meet); one vanishing between two opposite edges of kept faces is
not taken as vanishing but fails the offset
(`BRepOffset_VanishingBesideTube`, a new value of `BRepOffset_Error`).
Not across an edge of a removed face (the face is extended to it, and the
removed face gets no offset to vanish against: the branch of two pipes
joined, its end removed), nor between a seam and itself (the sides of a
closed face in chains of edges: the main pipe there, lab cases
`2770-equal-pipes-joined`, `2850-equal-pipes-joined-rounded` and
`2418-pipe-shell`, whose Rounded walls stay valid). A cap met only
tangentially whose tangent faces have neighbours whose offsets meet
theirs past its edges
(`FindOffsetsPastTangentEdges`) fails an inward offset with the arc join
(`BRepOffset_TangentCapCrossed`). Removed faces are not judged. The
intersection join is untouched, and so is the complete intersection
(`Inter` true, which intersects every offset with every other and builds
OCCT's `offset/shape_type_a/A2`, a closed arc join offset of that kind;
MitCad's Shell does not ask for it).

| case | before | after |
| --- | --- | --- |
| inside, Rounded, 18.5 | done, invalid, 8151.65 | not done, VanishingBesideTube |
| inside, Rounded, 17.6 | done, invalid, 9211.36 | not done, VanishingBesideTube |
| inside, Rounded, 17.0 | done, invalid, 9286.59 | not done, TangentCapCrossed |
| outside, Rounded, 18.5 | done, invalid, 10489.88 | not done, VanishingBesideTube |
| outside, Rounded, 17.6 and 17.0; Sharp | valid | the same |
| pocket, closed, inside, Rounded, 18.5 and 17.6 | done, valid, 21375.4 (no pocket) | not done, VanishingBesideTube |
| pocket, closed, inside, Rounded, 17.0 | valid, 21128.38 | the same |
| pocket, open, inside, Rounded, 18.5 and 17.6 | done, valid, 7952.51 and 7920.11, 10 faces (no pocket) | not done, VanishingBesideTube |
| 4166's block, inside, Rounded, 17.6, 17.0, 17.9 | done, invalid | not done, TangentCapCrossed |
| 4166's block, inside, Rounded, 18.5 | done, invalid, 13196.91 | not done, VanishingBesideTube |
| lab case 3384, the neck at 0.24, Rounded | done, invalid | not done, VanishingBesideTube |

What building them would need (mitcad#4482 and mitcad#4483): for a face
vanishing beside a tube, the tube's edge on the face's offset replaced by
the tube's section
with the offset of the face across (patch 2433's `ConnexIntByArcAcrossVanished`
taking a tube as a face across), and the tubes of two vanished faces'
edges meeting where they met at a vertex of no sphere; for the crossed
top, 4166's cap and strips in the arc join (`ContextIntByArc` with the
crossing faces' and tubes' sections), the tubes along the notch's inner
corner edges carried on past those edges' ends to the top's plane
(built by [4483](#4483-the-top-crossed-past-its-edges-in-the-arc-join)
and [4482](#4482-a-face-vanishing-beside-a-tube-dropped)).

### 4483: the top crossed past its edges in the arc join

The cylinder of 4473 at b 17.0, and 4166's notched block (60 x 40 x 25,
its top edges rounded 4), inside by 2 with the arc join, the top removed.
Expected: the body less the cavity. The cavity is the plain body's: the
cylinder of radius 18 from z 2 (or the box 2 in), its top edges rounded
2, with the top's prism down to z 23. The notch grown by 2 with round
edges and corners is taken out of it.

| case | before (4473) | after | expected |
| --- | --- | --- | --- |
| cylinder, b 17.0 | not done, TangentCapCrossed (before 4473: done, invalid, 9286.59) | valid, 8237.354, 25 faces | 8237.354 |
| block, b 17.6 | not done, TangentCapCrossed | valid, 13931.52, 40 faces | 13931.52 |
| block, b 17.0 | not done, TangentCapCrossed | valid, 13970.45, 40 faces | 13970.45 |
| block, b 17.9 | not done, TangentCapCrossed | valid, 13912.51, 40 faces | 13912.51 |

The wall ends on the top's plane over the notch. There the cap is
bounded by its edge's piece between the tubes, the tubes' sections and
the back wall's offset's. The back wall's offset and the tubes along the
notch's inner corner edges reach the top's plane. Those edges end at
z 24.83, where they meet the rounding; their tubes are carried on past
those ends. Elsewhere the wall ends in the strip along the top's edge.
The strip is cut where the tubes cross it and ends at the rounding's
offset (z 23).

Three things stood in the way once those faces were extended and
intersected:

- the points where three faces meet (the cap, its strip and a tube; the
  strip, a tube and the rounding's offset) came onto the edges there
  with one orientation, or with the wrong one, and the loops dropped
  pieces;
- the rounding's offset's closed edge at z 23 was held twice at its
  closure, and its piece from there to the first tube was lost;
- with every piece of the top's edge, the cap closed the whole disc and
  the strip no loop.

### 4482: a face vanishing beside a tube dropped

The cylinder of 4473 (radius 20, its top edge rounded 4, the notch 4.8
wide and 12.5 deep at y = b), its top removed, by 2 inside and outside with
the arc join; the same notch as a pocket in a plain cylinder (z 12.5 to
20), closed and open, inside; 4166's notched block at b 18.5, inside.
Expected inside: the body less the cavity (as in
[4483](#4483-the-top-crossed-past-its-edges-in-the-arc-join), the plain
body's cavity less the notch grown by 2 with round edges and corners; for
the pocket the cylinder of radius 18 from z 2 to 23, or to 25 with the top
open, less the pocket grown by 2). Outside: the closed offset less the
body less the slab over the top.

| case | before (4473, 4483) | after | expected |
| --- | --- | --- | --- |
| cylinder, b 18.5, inside | not done, VanishingBesideTube | valid, 8153.148, 17 faces | 8153.148 |
| cylinder, b 17.6, inside | not done, VanishingBesideTube | valid, 8199.571, 23 faces | 8199.571 |
| cylinder, b 18.5, outside | not done, VanishingBesideTube (closed: not done) | valid, 10404.19, 19 faces (closed: valid, 42942.24) | 10404.19 |
| pocket, b 18.5, closed / open | not done, VanishingBesideTube | valid, 21272.8 / 8055.11 | 21272.8 / 8055.11 |
| pocket, b 17.6, closed / open | not done, VanishingBesideTube | valid, 21187.03 / 8108.477 | 21187.03 / 8108.475 |
| block, b 18.5, inside | not done, VanishingBesideTube | valid, 13881.29, 32 faces | 13881.29 |
| cylinder, b 17.6, outside | valid, 10444.14 (closed: valid, 42930.83) | the same | 10444.14 |
| pocket, b 18.5, outside, closed / open | not done, VanishingBesideTube | valid, 43846.6 / 9558.129 | 43846.62 / 9558.144 |
| pocket, b 17.6, outside, closed / open | valid, 43843.9 / 9587.83 | the same | 43843.92 / 9587.845 |

The pocket's outside volumes are expected from booleans: the cylinder
grown by 2 (with a ball's edges) less the pocket's region where the
offset does not reach (the pocket eroded by 2, built from boxes and
cylinders); they agree to 2e-6 relative, the closed offsets to 5e-7.

Inside at b 18.5 the notch's sides (their offsets at x +-4.4, between the
tube along their edge to the back wall at y 18.5 and the cylinder's offset
at y 17.45) and its bottom (z 10.5) vanish. Their offsets are dropped,
and so is the tube along the edge between them, which lies past both. The
tubes along the back wall's edges and the spheres at its corners are cut
by the cylinder's offset (radius 18) and, above z 21, by the rounding's.
At 17.6 the sides vanish and the bottom stays; the back wall's offset
crosses the top too, and the cap's strip is then crossed only by those
tubes. Outside at 18.5 the bottom's and the sides' offsets vanish
between the back wall's offset (y 20.5) and the tubes along their edges
to the cylinder's side, which the back wall's offset cuts and which meet
each other at the notch's lower outer corners (no sphere there).

Three things stood in the way:

- the arc join kept every face with a tube along an edge, and the faces
  across it were found only by the shared edge's other face (the back
  wall), not the tube;
- in the rounded body a side's edge to the back wall runs on up the
  rounding (to z 24), its edge on the cylinder only to z 21; the station
  past that end was compared with the end point, where the images do not
  cross, and the side was taken as vanishing in parts only;
- at 17.6 the vertices where the tubes cross the top's edge came onto it
  one way only: the strips crossed only by tubes (the sides' offsets no
  longer cross them) left it so in their 2D intersections, the piece of
  the top's edge between the tubes was lost, and the cap closed the rest
  of the disc (done, invalid, -51386.42 mm3);
- outside with the top open, the cylinder's offset is extended to the
  removed top (`ToContext`), and there its edges to the tubes beside the
  pocket's vanished faces were left out as edges to vanished faces: the
  offset had no dent at the pocket's mouth (valid, 9574.426, 16.3 mm3 too
  much).

Dropping is held to what the arc join builds right; otherwise the offset
still fails with BRepOffset_VanishingBesideTube:

- a face is dropped only where each pair it vanishes between is a tube's
  edge and an edge where the offsets meet by intersection, the tube's
  other face kept (lab case 3384's neck at 0.24, whose sides vanish
  between their edges to each other, and lab case 2383's round notch's
  0.01 mm slivers stay refused: dropping them left invalid solids);
- a face whose offset vanishes at some stations and turns inside out at
  others is refused (lab case 4372's cylinder at b 17.9, inside: its
  bottom; dropped it left an invalid solid), unless it shares an edge
  with a removed face or is next to such a face (the cylinder at 17.0,
  whose sides turn partly inside out near the rounding, built by 4483);
- when faces were dropped and a kept face got no offset (it turned inside
  out), the walls collapse and the offset is refused (lab case 4517's
  boss thinner than twice the offset, Rounded: three shells
  otherwise);
- a side is judged a second time, with the stations past the opposite
  edge's end left out, only where the stations do not all vanish.

## Not covered

(Follow-up: [2494](offset-chained-rounding-and-seam-run-2494.md) builds
#645's body at 3 mm Sharp, refuses the wall as thick as the rounding in
MitCad's words, and opens the loft without its rounding Rounded.)

- **The wall as thick as a circular rounding there** (the box at w = r =
  2): the rounding's offset is its axis, `FindVanishingFaces` takes it as
  vanishing, and the side's offset meets the top's plane on the top's edge
  itself (a rim of no width), which neither route takes. GitHub #645's
  B-spline roundings at 2 mm are not found vanishing and take the strips.
- **GitHub #645's body at 3 mm** (wall thicker than the rounding): of the
  five rounding faces beside the top only the three with four edges are
  found vanishing. The rounding along the slot's round end and both sides
  (182.3 mm2, one face of 47 edges: its boundary split where the crease
  split and the slot's faces cut it) and the crease's 0.4 mm2 sliver (13
  edges) are not, since `FindVanishingFaces` (patch 0100) takes only faces
  of exactly four edges; their offsets turn inside out and the offsets do
  not close. Closing it needs the four sides of such a face found as chains
  of edges, and the pairs across them given edge by edge to the
  intersections.
- A cap met tangentially by some neighbours and at a crease by others
  stays a cap (the strips would have to be cut by the walls of the creased
  edges).
- **The top crossed past its edges** (4166): the intersection join
  inward, and since [4483](#4483-the-top-crossed-past-its-edges-in-the-arc-join)
  the arc join inward, keep such a cap. Where the strips cannot be made
  the arc join fails, named (BRepOffset_TangentCapCrossed, patch
  [4473](#4473-what-the-arc-join-cannot-build-fails-named)). Only
  the cylinder and 4166's block are tried with the arc join; the rest of
  4372's stress bodies (the spline extrusions, the bodies hundreds of
  millimetres across) are not. Outward the offsets
  past the edges do not cross the top (the cylinder below: the
  intersection join outward valid at 17.0, 17.6 and 18.5, the arc join
  at 17.0 and 17.6). The cap must be planar.
  (The same notch on a cylinder, which 4166 left invalid, is closed by
  [4372](#4372-the-top-crossed-only-between-the-sides-offsets).)
- **A face whose offset vanishes beside a tube** (the arc join): since
  [4482](#4482-a-face-vanishing-beside-a-tube-dropped) such a face is
  dropped where each pair of edges it vanishes between is a tube's edge
  and an edge where the offsets meet by intersection, the tube's other
  face kept. Otherwise it still fails, named
  (BRepOffset_VanishingBesideTube, [4473](#4473-what-the-arc-join-cannot-build-fails-named)).
  Two cases fail that way: lab case 3384's thin neck at 0.24, whose sides
  vanish between their edges to each other in a ring, and lab case 2383's
  round notch, Rounded, whose 0.01 mm slivers at the notch's corner
  vanish on both sides of one tube.
- A failed thick solid may leave its input's edges with changed
  tolerances and curves; MitCad offsets a copy. The lab's case
  `2462-top-open-met-tangentially` takes a fresh copy per run;
  `2433-rounded-top-open` reuses its bodies, so that after its failed 3 mm
  runs the loft's Rounded runs come out invalid there.

## 2463: the arc join closes a face vanishing beside a removed face

### 2463-brepoffset-arc-join-face-vanishing-beside-a-removed-face

- `BRepOffset_MakeOffset.cxx`, `BuildOffsetByArc` and `ToContext` (a new
  optional argument, the pairs across vanishing faces): a cap edge whose
  ancestor vanishes extends the kept face across it to the cap; its
  section with the cap, where it runs inside the cap, bounds that face and
  becomes the image of the cap's edge (`myInitOffsetEdge`).
- `BRepOffset_Inter3d::ContextIntByArc` (a new optional argument, the
  pairs): for such an edge, the kept face across is the face the image
  lies on.

## 2462: wall strips at a removed face met tangentially

### 2462-brepoffset-wall-strip-at-a-removed-face-met-tangentially

- `BRepOffset_MakeOffset.cxx`, `MakeOffsetShape`: `FindCapsMetTangentially`
  finds the caps whose edges each bound one kept face, tangent to the cap
  there, whose offset does not vanish; they leave the caps (and the images),
  and after the faces are built `MakeMissingWalls` builds the walls at their
  edges (`FillContours` and `MakeMissingWalls` take an optional set of
  edges). `MakeThickSolid` glues the walls in. `Clear` empties the walls.
- `BRepOffset_Tool.cxx`, `Inter3D`: `DropBranchesAtTangentEnd`, as above.

## 4166: the top crossed by the offsets of faces past its edges

### 4166-brepoffset-thick-solid-tangent-cap-crossed-past-its-edges

- `BRepOffset_MakeOffset.cxx`, `MakeOffsetShape`: with the intersection
  join inward, a cap met tangentially whose tangent faces have neighbours
  whose offsets meet theirs past the cap's edges
  (`FindOffsetsPastTangentEdges`, `OffsetsMeetPastCap`) stays a cap with
  its strips (`MakeCapStrips`); the edges, faces and strips are kept in
  new members, emptied by `Clear`. `BuildOffsetByInter`:
  `CutImagesPastTangentCaps` after `IntersectEdges`, `TrimEdges` makes no
  image of the past edges, `TrimSectionsOnTangentCaps` after it, and the
  caps' 2D intersections leave the trimmed sections and pieces out.
  `MakeThickSolid` and `SelectShells`: the pieces of the cap's edges, as
  above.
- `BRepOffset_Inter3d` (`SetCrossedTangentCaps`, `CrossingSections`):
  `ContextIntByInt` skips the strips' far edges, stores the cap's tangent
  edges with the cap, and intersects the cap and each strip with the
  offsets of the faces crossing them (the strips' sections reversed: the
  wall's end on a strip meets them at a reflex corner).
- `BRepOffset_MakeLoops` (`SetTangentCapEdges`): `BuildOnContext` leaves
  the cap's tangent edges out of its own edges; they come as edges between
  caps.

## 4372: the top crossed only between the sides' offsets

### 4372-brepoffset-thick-solid-tangent-cap-crossed-inside-the-sides-offsets

- `BRepOffset_MakeOffset.cxx`: `OffsetsMeetPastCap` (one station past the
  cap is enough); `CrossingOfCapEdges` (a crossing of the strip taken onto
  the strip's surface); `CutImagesPastTangentCaps` (the images of a past
  edge keep their pieces outside the cap, `thePartlyKept`, which leave
  `myEdgesPastCap`); `MakeOffsetShape` gives the faces past the edges to
  the strips' crossings with no reference edge; `SectionCrossings`,
  `VertexOnCapEdge` and `EndsOnCapEdges` in `TrimSectionsOnTangentCaps`
  (the sections with no vertex made on them); `PutMadeOnStripSections`
  after `FuseVertices` in `BuildOffsetByInter`.

## 4473: what the arc join cannot build fails, named

### 4473-brepoffset-arc-join-face-vanishing-beside-a-tube-or-tangent-cap-crossed-fails-named

- `BRepOffset_Error.hxx`: `BRepOffset_VanishingBesideTube` and
  `BRepOffset_TangentCapCrossed` at the end of the enumeration;
  `BRepTest_FeatureCommands.cxx` reports them.
- `BRepOffset_MakeOffset.cxx`: `FindVanishingFaces` (a new optional
  argument, the faces beside a tube whose offset vanishes; given with the
  arc join without the complete intersection, which then judges those
  faces instead of leaving them out);
  `MakeOffsetShape` fails with the first error where such a face is kept
  (removed faces not counted), and with the second where an inward arc
  join offset (not the complete intersection) has a cap met only
  tangentially that `FindOffsetsPastTangentEdges` finds crossed.

## 4483: the top crossed past its edges in the arc join

### 4483-brepoffset-thick-solid-tangent-cap-crossed-arc-join

- `BRepOffset_MakeOffset.cxx`, `MakeOffsetShape`: 4166's cap and strips
  with the arc join inward too (not the complete intersection). Each face
  past the cap's edges is recorded with the edge it is extended across to
  the cap, and so is each tube along a concave edge of such a face from an
  end of that edge (a vertex with no sphere), with that vertex
  (`myExtendedToCap`). The tubes join the faces crossing the strips. 4473's
  refusal stays only where the strips cannot be made (a cap that is not
  planar).
- `ToContext`: the faces and tubes recorded are extended to the cap
  (`ExtentFace` with the cap bound to the edge's or vertex's image, so the
  tubes run on past the edges' ends to the cap's plane), and so are the
  faces beside those tubes. Their sections with the cap are kept for the cap
  (`myCapSections`: the section and the face it bounds). Sections on one
  cap that share a vertex are kept out of each other's 2D intersection,
  which would put a second vertex at their common end.
- `BRepOffset_Inter3d` (`SetSectionsOnCaps`): `ContextIntByArc` skips
  the strips' far edges, stores the cap's tangent edges with the cap and
  its strip (with a curve of the edge's image on the strip), stores the
  cap's sections with it (oriented with `OrientSection`, against the face
  they bound), and intersects each strip with the offsets of the faces and
  tubes crossing it (the sections reversed, as in 4166).
- After the 2D intersections, `CutPointsRoundTangentCaps` puts the points
  where three faces meet (the cap, its strip and a tube; the strip, a tube
  and the tangent face's offset) on the edges there as the loops need them:
  - a vertex the 2D intersections made at another edge's end becomes that
    edge's own vertex;
  - a vertex inside a section crossing a cap or strip is held both ways,
    and one at an edge's end with that end's orientation only;
  - the closure of a closed edge is held once;
  - inside a strip's edge running to the strip's end (its seam), the piece
    toward that end is dropped.
  The cap's tangent edges are then cut once into all their pieces
  (`myImageOffset`).
- `MakeLoops`: the strips are built before the other caps
  (`BRepOffset_MakeLoops::SetStripsFirst`). `BuildOnContext` gives a strip
  only the pieces of the cap's edge along which it goes on from the
  sections crossing it (`stripLeftPieces`), and the cap only the pieces
  the strips did not take. With all of them, the cap's edge and its
  sections close two loops, the cap's part and the whole of its outline,
  and the strip gets no loop.

### 4591: tops that are not planar (in patch 4483)

mitcad#4591 extended the same patch to tops that are not planar: a
cylinder of radius 20 whose top is a sphere cap of radius 100 or a cone
rising 3 to its apex, the top's edge rounded 4, shelled 2 inside with the
top removed.

- `FindCapsMetTangentially`: a top's seam (a sphere cap, a cone to its
  apex) is skipped like a degenerated edge. Before, it counted as an edge
  "to another removed face", the top was no cap met only tangentially, and
  the offset was not done even without a notch. The 2462 walls are made
  along the top's real edges only (not its seam).
- `MakeMissingWalls`: the wall on a cone through two circles of a closed
  edge (the seam case `E3 == E4`) is no longer flagged same-parameter
  before `BRepLib::SameParameter`: a circle made by a rounding lies a few
  micrometres off its vertices, and the seam kept 1e-7 and was invalid
  (`BRepCheck_InvalidCurveOnClosedSurface`) on the sphere cap.
- 4166's cap machinery for a top that is not planar: `PastCapEdges` takes
  the foot of a point on the cap's own surface (within its bounds) instead
  of on a plane; `CapStripSurface` gives, for an edge that is a circle
  about which the cap's normal turns, the cone (or cylinder) its normal's
  lines sweep, with the circle's parameter as u and the length along the
  normal as v; `CrossingOfCapEdges` intersects with that surface; the
  section of an edge past the cap ends where it crosses the cap's surface
  (`CutImagesPastTangentCaps`); `MakeCurvedCapStrips` builds the strips on
  those surfaces with the cap's own edges, the lines from the vertices as
  sides (the seam of a closed edge's strip) and the iso-line at the depth
  as the far edge. Only with the arc join: the intersection join keeps its
  2462 walls for such tops (with the strips its `BuildOffsetByInter` did
  not end). A curved top whose strips cannot be made (its edges not such
  circles, as the loft of 2462) keeps its 2462 walls with either join; 4473's
  refusal stays for planar tops only.

Results (lab case `4591-curved-tangent-cap-arc-join`, 13.12.2026, on dev's
chain with patch 4482 after this one; "before" is the chain without these
changes):

| Body | Before | Now | Expected |
|---|---|---|---|
| sphere top, plain, Sharp and Rounded | not done | valid, 8173.664 | 8173.663 |
| cone top, plain, Sharp and Rounded | not done | valid, 8155.968 | 8155.968 |
| cone top, notch at 17.0, Rounded | not done | valid, 8291.620, 25 faces | 8291.620 |
| cone top, notch at 17.6, Rounded | `BRepOffset_VanishingBesideTube` (without 4482) | valid, 8250.938, 23 faces | 8250.938 |
| sphere top, notch at 17.0 and 17.6, Rounded | not done; `BRepOffset_VanishingBesideTube` at 17.6 (without 4482) | not done | - |

At 17.6 the notch reaches only 2.26 mm into the side at its sides, and the
sides' offsets vanish beside the tubes; patch 4482 drops them (on the
chain before it, 4473's refusal). The expected volumes are the body less
its exact cavity, a revolved profile (the cylinder of radius 18 from z 2,
the rounding's offset of radius 2, the line along the top's normal from its
edge, the top), less the notch grown by 2 with round edges and corners.

4372's other bodies, Rounded (only their Sharp rows were covered before):

| Body | Now | Expected |
|---|---|---|
| block huge | valid, 8.915077e+08, 40 faces | 8.915077e+08 |
| cylinder small (wall 0.15) | valid, 6.333771, 23 faces (patch 4482) | 6.333773 |
| splines normal, thin | not done (`SelectShells` removes the shell) | - |
| spline huge | not done (fewer faces than the body) | - |

The small cylinder's notch reaches 0.17 mm into the side at its sides with
a wall of 0.15: the whole flat part of the side's offset lies in the notch
grown by the wall and vanishes beside the tube along the back wall's edge;
4473 refused it, 4482 drops that face. Its expected volume is taken with
the plain body's own offset (the stress case's way), 3e-7 relative off.

Still not done, the same failure in both: the sphere top (17.0, 17.6) and 4372's
spline extrusions (normal, thin, huge) Rounded. The cap machinery now
engages for them (the strips are made, the back wall's offset crosses the
top), but the offset shell is left with a hole over the notch: the
rounding's offset keeps a piece between the tubes, and its section with
the strip is not cut where the tubes cross the strip (on the sphere top at
x = -4.02 and 4.02, z 23.65), while the strip's own section is. The shell
has free edges round that piece, `SelectShells` removes it (normal, thin),
or the glued thick solid has fewer faces than the body (huge). The cone
top cuts the rounding's offset there into two faces. On the sphere top the
back wall's extended offset also met the sphere in a whole circle, and
`ExtentFace` bounded it by the long arc between its vertices (it trims a
section as if its curve were not periodic); taking the arc nearer the
edge extended fixes that face but not the hole. Follow-up: mitcad#4657,
done by patch 4657 (below): the hole was the loops' choice at that point,
not a missing vertex.

## 4482: a face vanishing beside a tube dropped

### 4482-brepoffset-arc-join-face-vanishing-beside-a-tube-dropped

- `BRepOffset_MakeOffset.cxx`, `FindVanishingFaces`: with the arc join
  (not the complete intersection) a face beside a tube keeps the pairs it
  vanishes between (not a removed face, nor across an edge of one, nor
  between a seam and itself), judged with `VanishesBetween`'s new
  `theSkipPastEnds` where the stations do not all vanish: a station whose
  nearest point of the opposite edge is one of its ends is not counted (at
  least three counted). It is dropped (`theDropped`) where each pair is a
  tube's edge (`IsTubeEdge`) and an edge where the offsets meet by
  intersection, the tube's other face kept; otherwise it stays in the set
  that fails the offset with `BRepOffset_VanishingBesideTube` (4473), and
  so does a face whose offset vanishes at some stations and turns inside
  out at others (`VanishesBetween`'s `thePartlyInsideOut`), unless it
  shares an edge with a removed face or is next to such a face. Across a
  tube's edge the face across is the tube (its key, the edge).
- `MakeOffsetShape`: where faces were dropped, a kept face without an
  offset image after the build fails the offset with
  `BRepOffset_VanishingBesideTube` (the walls collapse).
- `BuildOffsetByArc`: a tube's edge on a vanished face's offset is not
  stored; a tube between two vanished faces is not stored; a kept face's
  edge to a tube stays where the face across the tube vanishes, and so
  does it in `ToContext` on a face extended to a removed face.
- `BRepOffset_Inter3d::ConnexIntByArcAcrossVanished`: a tube across a
  vanished face is intersected with the offset of the face across (no
  reference edge, as at a vertex of no sphere), and so are the spheres at
  the tube's ends. `ConnexIntByArc` skips faces with no offset at a vertex
  of no sphere.
- `CutPointsRoundTangentCaps` (4483): a vertex inside an edge a cap shares
  with its strip is held both ways.

## 4657: curved and spline tops crossed in the arc join

### 4657-brepoffset-arc-join-tubes-crossing-the-strips-of-a-curved-or-spline-cap

mitcad#4657, follow-up of mitcad#4591. With 4591's extension of 4483 the
cap machinery engaged for the sphere-cap top with the notch and for 4372's
spline extrusions, Rounded, but the thick solid was not done. In the lab
(the asDes edges and vertices of the cap, its strip and the faces crossing
them after the 2D intersections, and the loops' choices) the triple points
(strip, tube, rounding's offset) were on the rounding's offset's section
with the strip, both ways, on the sphere top as on the cone top; the
causes lay elsewhere:

- `BRepAlgo_Loop.cxx`, `SelectEdge`: at the triple point two edges of the
  rounding's offset start at the same point, its section with the strip
  running on between the tubes and the tube's section turning down. The
  loop took the edge whose start was nearer in the surface's parameters:
  on the cone top both lay at 0 and the later one, the tube's section, won
  by `<=`; on the sphere top the other lay 8.9e-16 away, on the thin spline
  extrusion 1.6e-7 (its rounding's offset runs about a thousand parameter
  units per millimetre). The wire ran on between the tubes, never closed,
  and the rounding's offset got no face. Now the starts within the
  vertex's tolerance of the nearest one (the surface's resolution in each
  parameter) are tied, and their tangents decide: the face lies left of
  its edges, so the wire takes the edge turning furthest left from the one
  it arrives on (the method's comment had named a discrimination on
  tangents that was never written). Exact ties went to the last such edge
  before; of the lab's shared set (318 cases) only the 4591 case changed
  for this patch (the bodies above), besides two cases that differ from
  run to run or fail both ways (the patch-tests page lists them).
- `BRepOffset_Tool.cxx`, `ExtentFace` (`UnwrapPeriodicSection`): the back
  wall's offset (a plane) extended to the sphere top meets it in a whole
  circle; the section between its vertices was taken from the lower
  parameter to the higher, the long way round the sphere, and the top's
  piece over the notch got two false crossings at x -7.26 and 7.26. The arc
  whose middle lies nearer the middle of the edge extended is taken now:
  the lower parameter moves up by the period, with the vertex's parameters
  on the section's curves, and the section's curves on surfaces that do not
  run on with it (its B-spline on the sphere) are made again over the new
  range by projection (without that, the solid was invalid,
  `BRepCheck_InvalidRange` on the top's piece).
- `BRepOffset_MakeOffset.cxx`, `CutPointsRoundTangentCaps`: on the huge
  spline extrusion (2.4 m long) the point where a tube crosses the strip
  lay on the strip's section with the rounding's offset one way only (one
  face's 2D intersection missed it within its tolerance, as patch 4372 saw
  on large bodies): the piece from the strip's seam to it was lost, and
  neither the strip nor the top's piece was done. A vertex inside a
  section of a cap or strip with a face that is not a cap (and not a
  section crossing them) is now held both ways.

Results (lab case `4657-curved-and-spline-caps-arc-join` and
`4591-curved-tangent-cap-arc-join`, 13.12.2026; before: the chain with
4591's extension):

| Body, Rounded | Before | Now | Expected |
|---|---|---|---|
| sphere top, notch at 17.0 | not done | valid, 8311.440, 25 faces | 8311.439 |
| sphere top, notch at 17.6 | not done | valid, 8270.303, 23 faces | 8270.302 |
| spline extrusion, normal | not done | valid, 8990.861, 25 faces | 8990.861 |
| spline extrusion, thin | not done | valid, 32319.90, 25 faces | 32319.90 |
| spline extrusion, huge | not done | valid, 576533882.9, 25 faces | 576533885.6 |

The rest of the 4591 case is as before (the cone tops, the plain tops,
the small cylinder, the huge block). The huge spline extrusion's own thick
solid without the notch (either join) is not valid, a seam's curves on the
surface lying apart by more than its tolerance, as before this patch; its
volume, the same with both joins, gives the expected cavity (follow-up:
mitcad#4764; patch 4764 gives the strip's seam its measured tolerance, and
that solid is valid since).

## Reports and tests

- `geometry.port.2463` (`p2463-arc-join-face-vanishing-beside-a-removed-face.cpp`),
  OCCT alone: the box with 2 mm roundings, its top open, Rounded, 3 and 4
  mm: one valid solid of the body's volume less the cavity.
- `geometry.port.2462` (`p2462-wall-strip-at-a-removed-face-met-tangentially.cpp`),
  OCCT alone: the same box, 1 and 1.5 mm, Sharp and Rounded: one valid
  solid of the body's volume less the cavity computed from the inner
  roundings, the strip under the top's edge.
- OCCT lab case `2462-top-open-met-tangentially`: the box at 1 and 2 mm and
  #645's body at 1 to 3 mm, both joins, as in the tables above.
- MitCad's own input for #645 (its shell splits the body's C0 faces at
  their creases with `ShapeUpgrade_ShapeDivideContinuity`) held 26 edges
  flagged same-parameter but not same-range, an invalid input
  (`BRepCheck_InvalidSameParameterFlag`) that a closed offset drops but a
  thick solid keeps in the outside of its wall: MitCad's result came out
  invalid where the lab's input (another split of an exported body) did
  not. MitCad's shell now puts those edges' curves on their 3D range
  (`BRepLib::SameRange`) after the split (`geometry/src/faceops.cpp`,
  `split_at_creases`); found with `MITCAD_SHELL_DUMP`, which writes the
  kernel's thick-solid input and result.
- `cli.shell_sharp_reported` (`shell_sharp_reported645.json`): #645's design
  with the top open as reported, 2 mm Sharp and Rounded and 1 mm Sharp, the
  strips named `<shell>:offset_cap(<top>)`.
- `geometry.port.4166` (`p4166-thick-solid-tangent-cap-crossed-past-its-edges.cpp`),
  OCCT alone: the notched block with its back wall at y 17.6 and 17.0,
  Sharp: one valid solid of the body's volume less the cavity, in the wall
  over the notch at the top's plane, in the cavity just before it.
- `geometry.shell_rounded_top_notch` (`test_shell_rounded_top_notch.cpp`):
  MitCad's Shell of the same block (box, fillet of the top's edges, cut,
  the top removed, 2 inside): one valid solid of that volume.
- OCCT lab case `4166-rounded-top-notch-open`: the block without the notch
  and with its back wall at 17.6, 17.0, 17.9 and 18.5, as in the table
  above.
- `geometry.port.4372` (`p4372-thick-solid-tangent-cap-crossed-inside-the-sides-offsets.cpp`),
  OCCT alone: the cylinder with its back wall at 17.6 and 17.9, the same a
  fifteenth as large, 4166's block forty times as large (each against its
  cavity built by booleans, 1e-6 relative) and the closed spline extruded
  25 (against the cavity of its own thick solid without the notch, 1e-4):
  one valid solid, points in the wall over the notch and in the cavity.
- `geometry.shell_round_top_notch` (`test_shell_round_top_notch.cpp`):
  MitCad's Shell of the cylinder at 17.6: one valid solid of that volume.
- OCCT lab case `4372-round-top-notch-open`: the cylinder at 17.6, 17.0,
  17.9 and 18.5 (Sharp and Rounded), the stress corpus's other bodies of
  the kind (the cylinder small, the spline extrusions normal, huge and
  thin, the block huge), as in the table above.
- `geometry.port.4473` (`p4473-arc-join-face-vanishing-beside-a-tube-or-tangent-cap-crossed.cpp`),
  OCCT alone: the cylinder at 18.5, 17.6 and 17.0, inside Rounded and
  outside Rounded at 18.5 not done with the named errors; outside Sharp
  and Rounded at 17.6 and 17.0 one valid solid of the closed offset's
  volume less the body's less the slab over the top (1e-6 relative); the
  pocket closed inside Rounded at 18.5 not done, at 17.0 of the exact
  cavity's volume.
- OCCT lab case `4473-round-top-notch-arc-join`: the cylinder inside
  Rounded and outside with both joins, the pocket open and closed inside
  and outside Rounded, and 4166's block inside Rounded, as in the table
  of [4473](#4473-what-the-arc-join-cannot-build-fails-named) (since 4483
  as in the table of [4483](#4483-the-top-crossed-past-its-edges-in-the-arc-join)).
  `geometry.port.4473` checks the cylinder at 17.0 inside Rounded as a
  valid solid of the body less the cavity since 4483. Since 4482 it
  expects one valid solid of the expected volume (1e-6 relative) for every
  case it named as refused: the cylinder inside Rounded at 18.5, 17.6 and
  17.0, outside Rounded at 18.5 (with its closed offset), the pocket closed
  and open inside Rounded at 18.5, 17.6 and 17.0, and 4166's block at 18.5
  inside Rounded; and the pocket open outside Rounded at every back as the
  closed offset less the body less what it holds above the top (1e-5).
- OCCT lab case `4482-shallow-notch-vanishing-beside-tubes`: the cases of
  the table of [4482](#4482-a-face-vanishing-beside-a-tube-dropped) with
  their expected volumes.
- `geometry.port.4483` (`p4483-thick-solid-tangent-cap-crossed-arc-join.cpp`),
  OCCT alone: the cylinder at 17.0, inside, Rounded, the top removed:
  one valid solid of the body's volume less the cavity's, built by
  booleans (1e-6 relative).
- `geometry.port.4657` (`p4657-thick-solid-curved-and-spline-caps-crossed-arc-join.cpp`),
  OCCT alone: the sphere-cap top with the notch at 17.0 and 17.6 and 4372's
  three spline extrusions, Rounded: one valid solid each of the expected
  volume of the table of [4657](#4657-curved-and-spline-tops-crossed-in-the-arc-join)
  (1e-6 relative).
- OCCT lab case `4657-curved-and-spline-caps-arc-join`: those five bodies
  with their expected volumes.
- The strip's seam (patch 4764, mitcad#4764): `MakeMissingWalls` builds a
  strip along a closed edge (the rounding's top edge of 4372's spline
  extrusions) by thrusections; its seam runs on the isos at both ends of
  the surface's range, which lie as far apart as the edge's curve is from
  closed. The seam kept 1e-7 and its same-parameter flag, and on the huge
  extrusion (1.015e-6 apart) the plain thick solid, either join, was
  invalid. The flag is now cleared, so `BRepLib::SameParameter` gives the
  seam the tolerance it measures, as 4591 does for the cylinder or cone
  wall's seam. `geometry.port.4764`
  (`p4764-thrusections-wall-seam-of-a-closed-edge.cpp`), OCCT alone: the
  three extrusions without the notch, both joins, each one valid solid of
  the body's volume less its cavity in closed form (1e-7 relative; the
  huge one 572455697.7 mm3); OCCT lab case
  `4764-huge-spline-plain-wall-seam`.
