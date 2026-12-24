<!-- SPDX-License-Identifier: MIT -->
# A face joined only along smooth edges: its loops from its edges' images (3599)

mitcad#3599 (feedback reports #1243 and #1262: Shell of a plate whose
corner cuts are rounded to a full round, its four end faces open, 2 mm
inside with sharp joins).
Back to the [port's README](../README.md).

## Overview

- **3599** builds the thick solids and offsets with sharp joins where a
  kept face meets its neighbours only along smooth edges while the
  neighbours' offsets meet other faces or the removed faces: the face's
  loops are made again from the images of its edges that the neighbours
  extended and cut, as an enlarged face's are.
- The cases: a plate 80 x 80 x 20 whose corners are cut by cylinders of 30,
  the cuts' top and bottom edges rounded with 10, half the thickness (a
  full round: each corner's two roundings are one torus (40, 10) about the
  corner's axis at mid height), shelled 2 mm inside with its four end faces
  (discs of 10 between the cuts) open; and a box 40 x 30 x 20 whose bottom
  edges are rounded with 4 and its upright edges not, its top open. Neither
  thick solid was done with sharp joins; with rounded joins the plate's
  was.

## The case

The intersection join without the complete intersection
(`BRepOffset_MakeOffset::BuildOffsetByInter`) works on the faces' offsets
in four steps: `BRepOffset_Inter3d` intersects the offsets of faces that
meet at an angle and the offsets with the removed faces, enlarging each
offset face it intersects (the map `MES`);
`BRepOffset_Inter2d::ConnexIntByInt` extends, at each vertex of a face
where one of its edges has such an intersection, the images of the face's
smooth edges there (the offset edge shared by the two faces' offsets, also
in `MES`); the edges are trimmed and cut where they cross each other; and
`BRepOffset_MakeLoops::Build` builds the loops of the faces that
`GetEnlargedFaces` lists, the enlarged ones, from those pieces.

On the plate the top's edges are the four roundings' smooth edges, and the
top meets each end face only at a point, the tip of a cusp between two
roundings. No intersection enlarges the top's offset. The roundings' offsets
are enlarged (they meet the end faces), and at the tip they extend the
images of their edges with the top. The roundings' loops took the pieces of
those extended images; the top's offset, not listed, kept its own offset
edges. Traced in the OCCT lab: the images were still one edge per smooth
edge after the 2D intersections; after `MakeLoops` the roundings' faces had
new edges along the top's and the top kept the old ones. The inside of the
wall came out as three shells (the roundings with the end faces' rings, the
top's offset, the bottom's) open along those edges; `SelectShells` dropped
every shell (free edges that are not the removed faces' edges), and the
thick solid ended with `BRepOffset_UnknownError` (MitCad's Shell: "the
offset faces do not close up").

The box with its bottom edges rounded is the same: the bottom meets only
the roundings, which meet each other in mitres at the corners (an
intersection), so they are enlarged and extend the images of their edges
with the bottom at the corners; the bottom's offset is not enlarged. This
is a common body; where the thick solid failed, MitCad's Shell went on to
the cavity (`shell_cavity.cpp`).

The rounded join builds the loops another way (`BuildOffsetByArc`, no
enlarged faces) and was not affected: on the plate it gave the wall the
sharp join gives now (every edge between the plate's kept faces is
smooth, so both joins give the same wall).

## 3599-brepoffset-face-of-smooth-edges-loops-made-of-their-images

`GetEnlargedFaces` also lists, for `MakeLoops` (not for the splits of the
complete intersection on planar bodies, `BuildSplitsOfExtendedFaces`,
which works on the enlarged faces only), an offset face that is not
enlarged when its edges in the intersection's `AsDes` are not all its own
offset edges: a neighbour replaced one by its extended image. Its loops are
made from those edges as an enlarged face's are, sharing the pieces with
its neighbours, and the faces' history (`myInitOffsetFace`,
`myImageOffset`) takes the images of its loops. A face whose edges no
neighbour changed is left as it was (its own offset, its own edges).

Only where no face has an offset of its own (`myFaceOffset` empty). With
offsets of their own (`SetOffsetOnFace`), `UpdateFaceOffset` gives a face's
offset to every face joined to it smoothly, and the images of the smooth
edges are then not those of the offsets the caller asked for. MitCad's
Shell builds its cavity with such offsets (the removed faces pushed out,
faces nearer to them than the wall pushed deeper); unguarded, the patch
cost the cavity of a block 40 x 30 x 20 whose top edges are rounded with 2,
shelled 2 with the top open (cli.shell_rim_of_no_width: the cavity's
warning became the thick solid's rim error). The thick solids the patch is
for (Shell with one thickness) give no face an offset of its own.

## Reports and tests

- The port test geometry.port.3599
  (`geometry/tests/port/p3599-face-of-smooth-edges-in-the-loops.cpp`) and
  the MitCad test geometry.shell_full_round_ends_open
  ([opencascade-patch-tests.md](opencascade-patch-tests.md#3599)).
- The MitCad test geometry.shell_patterned_full_round_ends
  (`geometry/tests/test_shell_patterned_full_round_ends.cpp`, mitcad#3740,
  feedback report #1368): the same plate built as a joined Circular
  Pattern of a rounded quadrant (each end's disc made of two halves, one
  half picked and Tangent Chain on), shelled 2 mm inside with one, two
  beside each other, two opposite, three and all four ends open, Sharp and
  Rounded. The joined plate is the exact full round; all four ends open
  builds with both joins. With an end kept, Sharp builds since port patch
  [3740](offset-smooth-face-met-at-a-cusp-tip-3740.md) and Rounded since
  port patch [5510](offset-arc-join-smooth-face-met-at-a-cusp-tip-5510.md)
  (mitcad#5510), each checked in full. Where the kernel still cannot build
  such a wall, MitCad's Shell finds two kept faces that meet only at a
  point, at an angle, one of them joined smoothly to every face beside it
  there (`geometry/src/faceops.cpp#point_meeting_error`), and refuses
  saying so, painting both faces and the point and suggesting to remove
  such faces too. The reporter's own design (MitCad Cloud report #1368,
  under `MITCAD_MITCAD_REPORTED` in cloud-1368/; its three archives hold
  the same design) is run by cli.shell_full_round_ends_reported: all four
  ends open, Sharp and Rounded, previewed and committed, the wall checked
  by sections; one, two beside each other, two opposite and three ends
  open build with Sharp and with Rounded (checked by volume and
  sections).
- Why a kept end failed before port patches 3740 and 5510 (OCCT lab case
  `3740-full-round-plate-kept-ends`, the geometry kernel alone, sharp and
  rounded joins, also the closed offset; the sharp join is solved by
  [3740](offset-smooth-face-met-at-a-cusp-tip-3740.md), which takes the
  new edge's ends from the top's side, where they are crossings, and puts
  them on the end's side as given points, the rounded join by
  [5510](offset-arc-join-smooth-face-met-at-a-cusp-tip-5510.md), which
  gives them to the edges meeting there): the kept end meets the top
  only at the tip of the cusp, where the top is tangent to both roundings
  and the end square to them. At
  2 mm their offsets cross along an edge 0.1 mm long that the body does
  not have. The intersection of neighbours never builds it, as it
  intersects offsets only along common edges; its vertex-connected
  intersection is made only for planar bodies. The complete intersection
  built the closed offset with rounded joins only. Tried in the lab, not
  kept: the pairs at such tips intersected as the planar bodies' vertex
  pairs are. The section is then built and cut where it crosses the
  top's offset edges, but on the end's offset it only touches the
  roundings' sections. The 2D intersection misses that touch and cuts
  those sections where they cross each other, 0.0002 mm below. The end's
  loop then closes without the section, which is left free on the top's
  offset. Storing the section's cuts on the end's other edges, and on
  the roundings' edges through those points, broke the loops of the
  enlarged faces.
- The OCCT lab case `3599-face-of-smooth-edges-thick`: the plate and the
  box, inside 2 mm, sharp and rounded joins.
- MitCad's Fillet cannot build the plate's full round at its exact radius
  (the geometry kernel's fillet fails where the roundings take the cuts'
  faces away on open chains, as it did on closed ones before patch 3578);
  it builds it 0.1 % smaller and removes the strips left between the
  roundings. That body (the roundings meeting at a crease of about 0.1
  degree, the top meeting each end face along a short edge) was shelled by
  the geometry kernel with and without this patch in the lab; the
  reported body itself was not at hand (no attachment), so whether
  MitCad's Shell of it failed for this reason on 0.82.0 is shown by
  geometry.shell_full_round_ends_open's first test, which runs the
  reported feature sequence.
