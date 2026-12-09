<!-- SPDX-License-Identifier: MIT -->
# A kept face's offset on a removed face's plane: 2698

mitcad#2698, GitHub mitcad/Mitcad#800; a chain of vanishing faces since
mitcad#2914, a ring turned inside out since mitcad#2936. Follow-up of
[2433](offset-vanishing-beside-removed-face-2433.md). Back to the
[port's README](../README.md).

## Overview

GitHub #800's design is a cone revolved on a flange 8 high (the flange's
top in the plane z = 8), five pockets cut up from the flange's top into the
cone's foot, shelled 2 mm inside with its top and bottom removed, Sharp
(the intersection join), and one pocket's floor at a wall of its own (with
Tangent Chain, the whole flange top: the floors and the flange's top are one
face). At 7.99 mm the shell built; at exactly 8 mm, the flange's height, it
failed with an invalid shape.

At 8 the inside of the flange top's wall lies in the plane of the removed
bottom, and the inside of the flange's side has no height: its images at the
bottom and at the flange's top coincide. `FindVanishingFaces` (patch 0100)
counts coinciding images as vanishing, so the side vanishes, and since 2433
the removed bottom is the face beyond it: `ContextIntByInt` intersected the
offset of the flange's top with the bottom. That offset lies in the
bottom's own plane; two faces in one plane have no section, the bottom's
edge was listed as failed, and the thick solid came out with the bottom's
cap and the flange top's offset each without their edge to the vanished
side: the cap a full disc, the flange top's offset a disc turned the wrong
way (`BRepCheck_BadOrientationOfSubshape`). At 7.99 the side's inside is
0.01 high and nothing vanishes.

## 2698: closed where the vanishing face's offset meets both

### 2698-brepoffset-kept-offset-on-the-cap-closed-where-the-vanishing-offset-meets-it

- `BRepOffset_Inter3d::ContextIntByInt`: where the face across the
  vanishing face from a removed face's edge has an enlarged offset that lies
  on the removed face's plane (`OffsetOnCap`: both planes, parallel within
  the angular precision, apart by no more than their tolerances), the
  section is the removed face's with the offset of the vanishing face itself
  (`SectionOfVanishedOnCap`): a line on both the cap and the kept face's
  offset. On the cap it is oriented as `Inter3D` orients a section with the
  cap; on the kept face's offset as the vanishing face's offset meets that
  offset along it (`Inter3D` of the two, the side by the edge's concavity as
  `ConnexIntByInt` takes it, matched by tangent). It is the image of the
  cap's edge and of the kept face's edge to the vanishing face, one line for
  each vanishing face beside the cap (a rectangular flange's four sides,
  each its own line), bound as one edge where it is one: `TrimEdges` drops
  a piece of a compound image that no neighbour meets, which a closed
  section all round the cap is.
- Only where the kept face's edge is an edge of the vanishing face beside
  the cap or of the vanishing faces in a row from it (`VanishedChainHolds`,
  mitcad#2914, below); elsewhere as before.

### A chain of vanishing faces (mitcad#2914)

The flange with its outer top corner chamfered 1 (the section ... 59 0,
59 7, 58 8, 52.7 8 ...): between the open bottom and the flange's top lie
the side (a cylinder, z 0 to 7) and the chamfer (a cone). The chamfer's
offset turns inside out at any wall over 0.7 and `FindVanishingFaces`
finds it; the side's image at its edge to the chamfer was the point where
the side's offset meets the chamfer's (z 6.17), well above the bottom's
plane, so the side was kept. At 8 its offset, between the bottom (z 0) and
the flange top's offset beyond the chamfer (z 0), had no height: the thick
solid came out invalid, the flange top's offset with a self-intersecting
wire (`BRepCheck_SelfIntersectingWire`), the side's offset a face of no
height.

- `BRepOffset_MakeOffset.cxx`, `FindVanishingFaces`: after the faces are
  judged one by one, a face beside vanishing faces is judged again, its
  image at the edge to them taken on the offset of the face kept beyond
  them (`KeptAcross`: across the vanishing face by its pair holding the
  edge, and further vanishing faces in a row, to the first kept face and
  its edge to them; `ImageOnOffsetBoundary` then meets that face's offset
  at the nearest point of that edge, whatever the kind of the edge, so a
  rounding tangent to both counts too). Repeated while faces are added;
  the intersection join only (the arc join's tubes stay as they were). At
  8 the side's images at the bottom and beyond the chamfer coincide and it
  vanishes; at 7.99 they are 0.01 apart in the right order and it stays.
- `BRepOffset_Inter3d.cxx`, `SectionOfVanishedOnCap`: the kept face's edge
  may belong to a vanishing face reached from the one beside the cap across
  edges between vanishing faces only (`VanishedChainHolds`); the section is
  still the cap's with the offset of the vanishing face beside it, which
  lies on the kept face's offset too.

### A ring turned inside out (mitcad#2936)

The flange with its outer top edge rounded 1 instead (the section ... 59 0,
59 7, the quarter circle about (58, 7), 58 8, 52.7 8 ...). The rounding is
tangent to the flange's side and top, and the offset gives faces met
smoothly one offset (`UpdateFaceOffset`, OCCT's own rule): the side and the
rounding take the top's own wall too, not the shell's 2 (MitCad does the
same with Tangent Chain, and refuses the different thicknesses without
it). The first point where the offset went wrong: the side's offset lies
at r = 59 - own (51.01 at 7.99), past the cone's offset where the flange
top's offset meets it (r 53.83 at z = 8 - own, z 0.01 at 7.99). The
rounding's offset turns inside out (radius 1 - own) and `FindVanishingFaces`
finds it, but the top's offset turns inside out too: between its image at
the rounding (on the side's offset beyond, r 51.01) and its image at the
cone (r 53.83) it runs the wrong way, 2.82 mm across. The top is a ring (a
flat annulus, two wires), not a strip of four edges, and was never judged:
it was kept, the cone's offset ran down to it, and the thick solid came out
invalid (`BRepCheck_BadOrientationOfSubshape`: the top's offset a whole
disc turned over, r 53.83, beside a disc r 51.01 at the same height) and
3152 mm3 light: its cavity took the wall between the side's offset and the
cone's (the triangle 51.01 to 53.83 by 0.01 to 6.85 about r 52). The 2914
lab case's "about 20 mm3 more" was measured against a cavity with the side
at 2, which the offset never builds. The same at 8, with or without
2698's closing (the top's offset on the cap, but the top vanishes).

- `BRepOffset_MakeOffset.cxx`, `FindVanishingFaces` (`RingSides`): a face
  of two wires is judged between them as a strip is between two opposite
  sides (`VanishesBetweenSides`, the edges of each wire but seams), the
  intersection join only. The top's pair is its two circles; across it the
  side's offset meets the cone's (at r 51.01, z 6.852 at 7.99; r 51, z
  6.876 at 8) and the side keeps its height down to the bottom.
- The faces beside vanishing faces are judged a round at a time against
  the faces found before the round, and where some of them turn inside
  out (their images apart in the wrong order, `theNbInsideOut`), those
  alone are added in the round: a face whose offset merely has no height
  may get one once they vanish. At 8 the side's images at the bottom and
  on the top's offset coincide (z 0) and it would vanish with the
  rounding alone; with the top vanishing its image beyond is on the cone's
  offset (z 6.876), and it stays. The chamfered flange of 2914 is as
  before: its top does not turn inside out (the edges are not tangent, the
  side keeps the shell's 2, and the top's images, 57 beyond the chamfer
  and 53.84 at the cone, run the way its edges do) and the side vanishes
  at 8.

Not covered:

- A wall thicker than the flange is high (its inside past the removed
  face's plane): the side's offset turns inside out, the kept face's offset
  is parallel to the cap but off it, and there is still no section. In
  MitCad the shell then fails and says that the wall reaches through the
  opening of a removed face, and by how much (mitcad#2914,
  `wall_through_opening` in `geometry/src/shell_cavity.cpp`), painting the
  face and the opening.
- A ring whose offset turns inside out only in part of it, or whose wires
  are not the ring's two sides (a ring judged at stations along both
  wires: where some stations keep, it stays, as a strip does).

## The cases

The OCCT lab's case `2698-flange-wall-to-opening`, 2 inside, Sharp, top
and bottom removed, the faces in the plane z = 8 at 7.99 and 8 (mm3):

| Body | 7.99 | 8 before | 8 after |
|---|---|---|---|
| vase revolved about z (boss r 15 z 80 to 92, cone r 23 at z 80 to 52.7 at z 8, flange r 59 z 0 to 8) | 58878.851092, valid | 58889.873391, invalid | 58889.873391, valid |
| the vase with five pockets r 9.5 about r 49.5 cut up from z = 8, faces unified | 70321.471725, valid | 70347.350639, invalid | 70347.352012, valid |
| plate 60 x 40 x 8 with a block 30 x 20 x 22 on it | 19904.000000, valid | 19920.000000, invalid | 19920.000000, valid |

Of the lab's shared set (65 cases) only this case differs from the chain
without the patch.

By hand: the vase's wall by Pappus over its r-z section is 58878.851092 and
58889.873391; the plate's 32400 less the cavity 26 x 16 x 30 and, at 7.99,
the plate's inside (56 x 36 less 26 x 16) 0.01 high: 19904 and 19920. At 8
the volume grows by 0.01 times the area of the flange top's inside, and a
point in the flange 0.005 above the bottom is in the wall.

The lab's case `2914-chamfered-flange-wall-to-opening`, the same shell, the
faces in the plane z = 8 at 7.99 and 8 (mm3):

| Body | 7.99 | 8 before | 8 after |
|---|---|---|---|
| the vase with the flange's outer top corner chamfered 1 | 58694.544323, valid, 13 faces | 58705.566622, invalid, 13 faces | 58705.566622, valid, 12 faces |
| the chamfered vase with the five pockets, faces unified | 70137.166577, valid | 70163.048297, invalid | 70163.047048, valid |
| the vase with that edge rounded 1 | 58819.923147, invalid, 14 faces; since 2936 61971.698247, valid, 12 faces | 58810.619973, invalid | the same before 2936; since 2936 61993.696541, valid, 12 faces |

By hand the chamfered vase's wall is the vase's less the chamfer's ring (the
triangle of area 0.5 about r 176/3: 176 pi / 3 = 184.3068 mm3), 58694.544323
and 58705.566622. Of the lab's shared set (78 cases) only this case and
`2698-flange-wall-to-opening` (as above) differ from the chain without the
patch; OCCT's offset group: 681 same, 130 failing in both, nothing fixed
or broken (offset/compshape/A3 random; offset/shape_type_a/A1, the arc
join, 1e-4 of its mass apart, which three runs of it in one session differ
by too).

The lab's case `2936-rounded-flange-chain-wall-to-opening`, the same shell
on the rounded vase, the own wall given on the flange's top alone (the
chain takes it) and on the top, the rounding and the side (mm3):

| Own wall given on | 7.99 before | 7.99 after | 8 before | 8 after |
|---|---|---|---|---|
| the top | 58819.923147, invalid, 14 faces | 61971.698247, valid, 12 faces | 58810.619973, invalid | 61993.696541, valid, 12 faces |
| the top, the rounding and the side | the same | the same | the same | the same |

By hand (Pappus): the body is the vase less the rounding's corner (the unit
square less the quarter disc about (58, 7), the integral of r over it
58.5 - 14.5 pi - 1/3); the cavity's section is (0 0, r 0, r z1, 21.6615 78,
13 78, 13 92, 0 92) with r = 59 - own and z1 where the cone's offset is at
r (6.852181 at 7.99, 6.876424 at 8): 61971.698247 and 61993.696541, as
built. A point at r 52.3, z 3 (between the side's offset and the cone's)
is in the wall; before it was in the cavity. Of the lab's shared set (79
cases) only this case, `2914-chamfered-flange-wall-to-opening` (its
`rounded` body, as above) and `2698-flange-wall-to-opening` differ from the
chain without the patch; their other bodies are as before the extension.

## Reports and tests

- `geometry.port.2698` (`p2698-kept-offset-on-the-cap.cpp`), OCCT alone:
  the three bodies at 7.99 and 8, one valid solid each, the vase's and the
  plate's volumes by hand, the notched vase heavier at 8 by less than the
  flange's inside 0.01 high, the point in the flange; since mitcad#2914 the
  chamfered vase (by hand, 13 and 12 faces) and the chamfered vase with the
  pockets; since mitcad#2936 the rounded vase (by hand, 12 faces, the point
  between the side's and the cone's offsets in the wall).
- `geometry.shell_own_thickness_to_opening`
  (`test_shell_own_thickness_to_opening.cpp`), MitCad's shell: the vase,
  the plate and (mitcad#2914) the chamfered vase with their flange top in a
  row of its own, the volumes, the inside of the flange top's wall at
  8 - own, and at 8 no note (since mitcad#3891: the faces whose inside the
  flange top's wall fills lie within it; before, noted as left solid); at 8.01 the vase and the plate refused in words, the wall reaching
  0.01 mm through the opening (mitcad#2914); the rounded vase (mitcad#2936,
  Tangent Chain: the side and the rounding take the top's wall), its
  volume by hand, the side's inside at r = 59 - own, no inside of the
  flange's top or the rounding.
- `cli.shell_sharp_reported` (`shell_own_thickness_reported710.json`): the
  reported design at 7.99, previewed and set to exactly 8 and recomputed:
  the parameter stays 8, one body within 1e-3 of the volume at 7.99; set to
  8.01 it is refused with those words, and at 8 again it builds.
