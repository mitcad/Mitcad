<!-- SPDX-License-Identifier: MIT -->
# Shell of a spline extrusion: a chamfer band or a hole at the side's seam (3587 traced, 3725, 3844 and 3879 fixed)

mitcad#3587 (stress corpus reruns on dev 40103d819d, follow-up of
mitcad#3482, mitcad#3384 and mitcad#3442). Two closed shells (Shell with no
face removed, a sharp wall inside) still fail in the geometry kernel's
offset. Both were traced in the OCCT lab on the bodies Shell gets (written
with `MITCAD_SHELL_DUMP`, the same failure with the 0.83.0 release's
`mitcad-cli`). No port patch changed in mitcad#3587; port patch 3725
([below](#3725-brepoffset-shell-offsets-at-a-closed-sides-seam)) fixes both
(mitcad#3725). The same extrusion without the notch, its single top edge
chamfered (the band one closed face), is fixed by port patch 3844
([below](#3844-brepoffset-shell-offset-of-a-closed-chamfer-band-at-a-sides-seam),
mitcad#3844), and the same body's outward offset (a Shell with an outside
thickness) by port patch 3879
([below](#3879-brepoffset-outward-offset-of-a-closed-chamfer-band-at-a-sides-seam),
mitcad#3879).
Back to the [port's README](../README.md).

## S1595: a chamfer band over the extrusion's seam

The body: a closed periodic cubic spline through (1200, 0), (909, 606),
(0, 720), (-909, 606), (-1200, 0), (-789, -526), (0, -880), (789, -526)
extruded 1000 mm, a 150 x 150 notch 500 deep at +Y, the top's outer loop
chamfered 128 across the top and 64 down the side; Shell 77 inside.

- OCCT's offset (`PerformByJoin`, intersection join, with or without the
  complete intersection) gives 11 faces for the 12 and no solid; the side's
  offset face is unorientable, its only wire runs round the top (z 423 to
  888) and is not closed on the periodic surface; the bottom's offset face
  (z 77) is not in the result. Rounded joins and an outward offset fail
  too; every wall from 10 to 90 mm fails the same way. Tightening the
  1e-4 tolerance of the vertex where the chamfer meets the seam changes
  nothing.
- Narrowed in DRAW: the plain extrusion and the extrusion with the notch
  offset to valid shells at -77; the plain extrusion with only its top edge
  chamfered (two distances, or a distance and an angle) fails. The chamfer
  is the trigger, not the notch, the size or the wall.
- The first deviation (BRepOffset_MakeOffset::BuildOffsetByInter, the side's
  edges in the intersection's AsDes after Inter3d, after TrimEdges and after
  MakeLoops): the chamfer band is two B-spline faces (degrees 1 x 14) that
  both end at the extrusion's seam (1200, 0). EnLargeFace extends each
  past that end by the length of its cross-section along its end tangent
  (`GeomLib::ExtendSurfByLength`, continuity 1). Next to the seam, the
  side's offset therefore also crosses the extensions. Inter3d gives the
  side two extra branches that start at the seam's image (1123.6, 9.65,
  888.4) and climb to z 948 within 80 to 150 mm (the true line is at
  888.41 all round), and TrimEdges keeps them. The image of the side's
  seam, which TrimEdges cuts at the bottom and top loops in the body
  without the chamfer (z 77 to 923), stays untrimmed (z -936 to 1872).
  The loop builder then makes the side's offset from the top edges alone
  (5 edges, no seam, no bottom loop), and the bottom's offset has no
  partner.
- What a fix needs: the side's intersection with an enlarged face must not
  keep the part beyond the face's end where the face is followed by
  another face of the same band (an edge between the two chamfer faces
  that the analysis does not treat as tangent, or an extension that leaves
  the band), so that the seam's image is trimmed by the top loop. Not done
  in this round.

## S6718: a hole that opens the side next to the seam

The body: the plate of mitcad#3442 (a closed periodic cubic spline through
(500, 0), (379, 75.7), (0, 90), (-379, 75.7), (-500, 0), (-329, -65.7),
(0, -110), (329, -65.7), extruded 1 mm), a hole of 0.48 x 0.5 centred
(499.75999, 0), its top offset 0.4 (Offset Face, which builds since patch
3442); Shell 0.24 inside.

- The outline is not upright at (500, 0): the spline's tangent there leans
  (about 0.1 in X per unit of Y), so the hole does not leave a wall of
  0.00001 but breaks through the side: a slit from y = 0.0001 to 0.0478,
  z 0.5 to 1.4, with knife-edge wedges of about 6 degrees beside it. The
  item's text ("only a 0.00001 mm wall remains") holds only for an outline
  upright at that point. A valid shell exists all the same: the plate's
  inside wall less the hole grown by the wall.
- OCCT's offset ends with `BRepOffset_UnknownError` (MitCad: "the offset
  faces do not close up"). The trace: the side's offset meets the grown
  hole along two upright lines (499.799, -0.478) and (499.703, 0.477), and
  the floor's offset (z 0.26) along a line that crosses the seam's image at
  (499.761, -0.024). That image lies inside the grown hole. TrimEdges cuts
  it at the bottom and top loops only (z 0.24 to 1.16), not at z 0.26 where
  the two pieces of the floor's line meet on it, so MakeLoops builds no
  face for the side's offset and none for the floor's.
- MitCad's cavity route cannot build it either: OCCT's defeaturing
  (`BRepAlgoAPI_Defeaturing`) cannot remove the hole (warning "unable to
  remove the feature"), so the cut is not filled (`shell_by_filled_cuts`:
  "no cut along a cylinder can be filled exactly"). The volumes the cavity
  compares are taken with `BRepGProp::VolumeProperties`, which measures
  this plate badly (225 789 or 268 756 mm3 for the true 224 787); here that
  does not decide, since the defeaturing failed first.
- What a fix needs: the seam's image of a closed face, cut at its crossings
  with the other new edges on the face (the floor's line), its part inside
  the removed region dropped. That is the area of patch 3442 (the seam of a
  closed side beside a hole). Not done in this round.

## S4659 and S9026

Both refuse the chamfer of the top loop ("wider than the face beside its
edge ... cannot meet the face beyond it"): the chamfer is 128 (3.2) across
the top, and the holes' edges are 63 (1.6) from the outline, so the
chamfer's top line runs through the holes' centres and its face would have
to cut through the hole walls. That refusal is mitcad#3306's (a worker on
it); not repeated here.

## 3725-brepoffset-shell-offsets-at-a-closed-sides-seam

mitcad#3725 fixed both offsets above in the geometry kernel. Traced again
in the OCCT lab on the same two bodies, with the side's offset edges dumped
after each step of `BuildOffsetByInter` and the loops of
`BRepAlgo_Loop::Perform`, the first wrong points were not all where the
first trace put them.

### S1595: the seam's image gets its top vertex

The analysis takes the band's edge at the seam (between its two faces) as
tangent, as it is: it is not among the edges whose faces' offsets are
intersected. The two branches past the seam are the band faces' sections
with the side's offset running on across the offset side's seam (the
section crosses the periodic surface's seam, so it comes in two pieces,
the true line and the branch, joined at the seam's image); they stay
dangling and the loops drop them. The first wrong point is
`BRepOffset_Inter2d::ConnexIntByInt` at the seam's top vertex: the seam's
image is intersected with the band's piece that ends on it, and
`RefEdgeInter`'s 2d intersection finds no crossing at the end of a curve.
The seam's image then had one vertex only (at the bottom's line),
`TrimEdge` left it whole (z -936 to 1872), and the side's loop was its top
edges alone. Now, where one edge is a seam's image and the 2d intersection
finds nothing, an end of the other edge lying on the seam's curve is where
they meet: the seam's image gets its vertex at z 888.41, is trimmed from
z 77 to 888.41, and the side's offset is one face with the bottom's line,
the seam twice, the two band lines and the notch's lines.

### S6718: the top's image trimmed and the floor's piece kept

The seam's image is cut at the floor's offset (z 0.26: the 2d intersections
of all the face's new edges, `BRepOffset_Inter2d::Compute`, put the vertex
there), unlike what the first trace said. Two other points were wrong:

- The image of the top's long edge (from the slit's far side round the
  plate to the seam) is a whole closed section, its vertices the crossing
  with the hole's offset (y = 0.477) and the seam's image (y = -0.024). The
  hole grown by the wall takes the stretch of the edge next to the seam, so
  both arcs between the vertices lie over the edge by their middles, and
  `TrimOverOrigins` gave up: the image stayed whole round the plate. Now,
  where every arc lies over the one edge the image is of, the arc kept is
  the one whose ends and middle project inside the edge's range in that
  order (the long arc: from the edge's end at the seam round to the
  crossing near its other end); the arc over the vanished stretch turns
  back. Port patch 3576's merge then takes the short top edge's image (from
  the seam's image to the crossing at y = -0.478) into it, and the long
  image ends at that crossing.
- The floor's section crosses the seam's image at z 0.26 as two pieces,
  one ending there and one starting there, both running the same way in
  the face's parameters. `EdgeInter` orients a crossing by the tangents, so
  both pieces got the crossing as an end (REVERSED), and `BRepAlgo_Loop`'s
  `CutEdge` (a piece from a FORWARD vertex to the next REVERSED one) made
  no piece of the one starting there: the side's loop lost it, and with the
  side's face not built the floor's lost its pieces too. Now a crossing with
  a seam's image at an end of an edge not closed on the face takes that
  end's side.

The seam's image above z 0.26 is no piece (its vertex at 0.26 is
REVERSED), so nothing hangs there.

### Proof

In the OCCT lab: the case 3587-shell-offsets-at-a-seam (the bodies Shell
gets) gives, without the patch, 11 faces and no valid shell for the band
and no result for the hole; with it the band's offset is one closed valid
shell of 12 faces and the hole's one valid solid of five faces, every face
77.000000 (0.240000) from the body's faces. The case
3725-shell-offsets-at-a-seam-synthetic builds both bodies from scratch, as
the port test does (the spline extrusion with the notch, its top's outer
loop chamfered; the plate of p3442 with the hole, its top offset 0.4): the
same both ways, without the patch 11 faces and no valid shell, and no
result; with it the band's faces 76.99995 to 77 from the body's. Of the
lab's shared set (159 cases) only these two cases change, and
3638-offset-arc-join-volume, whose edge order varies from run to run (the
same edges, the volume and area to 1e-8). OCCT's blend, chamfer and offset
groups against the chain without the patch: nothing fixed or broken (1351
the same, 167 failing both ways, 1240 skipped; offset/compshape/A3 random;
offset/shape_type_a/A1 OK both ways, its default integration's volume
0.0709518 against 0.0709586, as section 3443 of the patch tests found). The
port test geometry.port.3725
([opencascade-patch-tests.md](opencascade-patch-tests.md#3725)) and the CLI
tests cli.shell_chamfer_band_ending_at_a_seam and
cli.shell_hole_opening_a_side_beside_its_seam (the two stress items' own
commands, the Shell expected ok).

### What it does not do

The extrusion without the notch, its single top edge chamfered (the band
one closed face with a seam of its own at the side's seam), still gave no
offset; that is another topology (no band edge at the seam), traced and
fixed in mitcad#3844 (port patch 3844, below).

## 3844-brepoffset-shell-offset-of-a-closed-chamfer-band-at-a-sides-seam

mitcad#3844: the body of the case above without the notch. The closed
periodic cubic spline through the eight points extruded 1000, its single
top edge chamfered 128 across the top and 64 down the side, gives four
faces: the side (a surface of linear extrusion, periodic round the body),
the band (a B-spline of degrees 2 x 14, closed round the body but not
periodic, its seam at the side's seam (1200, 0), closing within its seam's
tolerance 9.8e-6), the bottom and the top. Its inward offset (Skin,
intersection join, tolerance 1e-7, as MitCad's closed Shell asks) gave no
result at every wall from 10 to 90; with the complete intersection it gave
a shell of three faces without the band (a face 46.06 from the body's).

Traced in the OCCT lab with the offset faces' edges dumped after each
step of `BuildOffsetByInter` and the boolean's section steps traced:

- The first deviation is `BRepOffset_Tool::EnLargeFace` on the band's
  offset. `BRepTools::DetectClosedness` finds the face closed in v (its
  seam), but the face's closedness is dropped for every direction that is
  not periodic whenever extension lengths are given, also their default
  (-1) that `ConnexIntByInt` passes, though `EnlargeGeometry` never
  extends a closed surface across its closure (here only across, in u).
  The enlarged face so has two boundary edges where the band had its seam,
  their vertices about 1e-4 apart (the extension re-approximates the
  surface, whose isos at both ends of v then lie 9.5e-5 apart).
  `Geom_OffsetSurface::IsVClosed` does not tell it either: it reports an
  offset of a B-spline as not closed.
- The side's offset and the band's meet along a closed curve at z 888.41
  that starts and ends on both seams (found by the face/face
  intersection, its ends 9.2e-5 apart, its tolerance with the curves on
  the faces 0.0426). The boolean put a vertex on each of the band's two
  boundary edges, made the section an edge from one to the other, and its
  post treatment merged the two vertices; `BOPDS_DS::InitPaveBlocks` then
  kept one pave of the merged vertex (`AppendExtPave` takes a vertex
  once), the edge had no pave block, and the section was lost: the side's
  offset had its bottom line and its seam's image only, the seam untrimmed
  at the top (z 77 to 936, the original vertex).
- The band's offset and the top's meet along a closed curve at z 923
  crossing the band's seam; its edge ran open between the vertices on the
  two boundary edges (not merged), so the top's loop could not close.

The fix: a face closed in U or V whose range in that direction is not
enlarged keeps its closedness where the enlarged surface's isos at both
ends of that range coincide within 0.001 all along its enlarged range in
the other direction; the enlarged face's seam gets the widest gap found as
its tolerance (at least the face's own seam's). The band's enlarged offset
then has one seam; each section crossing it gets one vertex there and is
one closed edge (the side's at z 888.41, the top's at z 923), the side's
seam image is trimmed from z 77 to 888.41 and the band's from 923 to
888.41, and the loops of all four faces close.

`BOPDS_DS::InitPaveBlocks` losing an edge whose two vertices merged is a
fault of its own (a long edge closed within its vertices' tolerance
vanishes from a boolean's result); it is not reached here once the band
keeps its seam, and this patch does not change it.

### Proof of 3844

In the OCCT lab, the case 3844-shell-offset-closed-chamfer-band-at-a-seam
(the body built from scratch, as the port test does): without the patch no
result at the walls 10, 30, 77 and 90, and at 77 with the complete
intersection three faces, 46.063 to 77 from the body's; with it each is one
valid shell of four faces, every face 9.999999 to 10.000000 (30.000000,
77.000000, 90.000000, and 77.000000 with the complete intersection) from
the body's faces. The case 3725-shell-offsets-at-a-seam-synthetic's band
without the notch changes from none to four faces, valid, 77.000000 from
the body's; its other bodies are unchanged. Of the lab's shared set (183
cases) only these two cases differ, and 3638-offset-arc-join-volume, whose
edge order varies from run to run (the same edge lengths), and
3784-half-torus-rim-chamfered-wide-across-beside-the-seam, which gives no
result within the lab's time limit on either side (as section 3798 of the
patch tests found; a chamfer does not reach the code changed). OCCT's
blend, chamfer and offset groups against the chain without the patch:
nothing fixed or broken (1352 the same, 167 failing both ways, 1240
skipped; offset/compshape/A3 random, as section 3725 found).
The port test geometry.port.3844
([opencascade-patch-tests.md](opencascade-patch-tests.md#3844)) and the
CLI test cli.shell_closed_chamfer_band_at_a_seam (the body built with
MitCad's sketch, extrude and chamfer, Shell 77 inside expected ok).

### What 3844 does not do

The body's outward offset (77, sharp joins) still gives no result, with
the patch as without it; it is not what MitCad's closed Shell inside asks
and was not traced here. Port patch 3879 fixes it (below, mitcad#3879).

## 3879-brepoffset-outward-offset-of-a-closed-chamfer-band-at-a-sides-seam

mitcad#3879: the body of 3844 (the side, the band one closed B-spline face
with its seam at the side's seam (1200, 0), the bottom and the top) offset
outside (Skin, intersection join, tolerance 1e-7), as MitCad's closed Shell
with an outside thickness asks: no result at every wall from 10 to 90, with
patch 3844 as without it (rounded joins built it). Traced in the OCCT lab
with the offset faces' edges and vertices dumped after each step of
`BuildOffsetByInter` and the boolean's interferences and pave blocks
traced; three faults, each the first deviation at a range of walls.

- Wall 10: the first deviation is `BRepOffset_Inter3d::ConnexIntByInt` on
  the side and the band: their enlarged offsets meet along a closed curve
  at z 942.18 (found by the face/face intersection), but the curve got no
  vertex and no pave block, and the section was lost; the side's offset
  kept its own edge at z 936, the band's its own at z 944.94, and no loop
  closed. The curve passes where the side's seam crosses the band's (7.8e-11
  apart); inward that crossing is an edge/edge interference whose vertex
  goes on the curve, outward the edge/edge step found none, also for the
  two seams alone in DRAW. `IntTools_EdgeEdge::FindParameters` walks along
  the band's seam towards the side seam's box (1.5e-7 thick) and doubles
  its step where the distance changes by less than a tenth. The band's
  enlarged seam is a degree 13 B-spline of 362 poles over 215 mm, its
  parameter running about 0.022 mm per unit across the band and about 1 mm
  per unit on the extensions; the step grew over the slow stretch and,
  carried into the extension, passed the box: outward the crossing lies
  5.5 mm into the extension past the band's own end (inward it lies on the
  slow stretch). Now a grown step is taken only where the box of its ends
  and its middle keeps clear of the other edge's box; else the step that
  cannot pass the box (the curve's resolution at the distance) is taken.
  The side's section with the band then gets its vertex, and the offset at
  10 builds.
- Wall 30: the side's section is found, but the band's offset gets no
  loop. The top's section with the band, a closed curve whose ends lie
  3.7e-5 apart (the enlarged band closes within that gap there, patch
  3844), crosses the band's seam on each of the seam's two curves on the
  face; `BRepOffset_Inter2d::ConnexIntByInt` intersects it with the
  extended copy of the offset's seam (`ExtentEdge`, `MES`), which kept the
  offset seam's own tolerance (not the gap 3844 puts on the enlarged face's
  seam), so the two crossings stayed two vertices, `TrimEdges` cut the
  section open between them, and the band's loop could not close (inward
  the two crossings fell within the tolerances and fused). Now the copy of
  a seam gets the enlarged face's seam tolerance, the two crossings fuse
  into one vertex and the section stays closed.
- Walls 77 and 90: the band's enlarged offset does not reach the side's.
  `EnlargeGeometry` extends a B-spline or Bezier surface by a quarter of
  its size (here 143 across the band, 35.8), whatever the offset; the
  offsets of two faces meeting at a convex edge at an angle a between
  their normals move apart by d tan(a/2) beyond the edge's offset (63.4
  degrees here: 47.6 at 77, 55.6 at 90). Now `ConnexIntByInt` asks
  `EnLargeFace` for a least extension of each face whose offset is an
  offset surface: at the middle of each convex edge where the offset moves
  outwards (the offsets of its two faces move apart), d tan(a/2), a fifth
  more for curved faces, a capped at 0.85 pi; `EnlargeGeometry` takes it as
  the least default extension of a B-spline or Bezier surface (a new last
  argument of `EnLargeFace`, 0 by default: every other caller as before).
  The symmetric case, a concave edge offset inwards, is left as it was:
  with it the lab case 3384-neck-thinner-than-twice-the-wall (a lofted neck
  0.4 thick on a plate, offset inside) gave at the wall 0.2 a shell of four
  faces and no volume round the neck where it gave no result (at 0.24 it
  gave the plate's own offset, 47.1278, correct, where it gave none).

### Proof of 3879

In the OCCT lab, the case 3879-outward-offset-closed-chamfer-band-at-a-seam
(the body built from scratch, as the port test does): without the patch no
result at the walls 10, 30, 77 and 90 and at 77 with the complete
intersection; with it each is one valid shell of four faces, every face
10.000000 (30.000000, 77.000000, 90.000000, and 77.000000 with the complete
intersection) from the body's faces. The inward offsets of
3844-shell-offset-closed-chamfer-band-at-a-seam are as they were. The
shared set and OCCT's groups:
[opencascade-patch-tests.md](opencascade-patch-tests.md#3879). The port
test geometry.port.3879 and the CLI test
cli.shell_outside_closed_chamfer_band_at_a_seam (the body built with
MitCad's sketch, extrude and chamfer, Shell 77 outside expected ok, eight
faces).
