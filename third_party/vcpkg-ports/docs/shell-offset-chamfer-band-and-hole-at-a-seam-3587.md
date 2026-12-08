<!-- SPDX-License-Identifier: MIT -->
# Shell of a spline extrusion: a chamfer band or a hole at the side's seam (3587, traced, not fixed)

mitcad#3587 (stress corpus reruns on dev 40103d819d, follow-up of
mitcad#3482, mitcad#3384 and mitcad#3442). Two closed shells (Shell with no
face removed, a sharp wall inside) still fail in the geometry kernel's
offset. Both were traced in the OCCT lab on the bodies Shell gets (written
with `MITCAD_SHELL_DUMP`, the same failure with the 0.83.0 release's
`mitcad-cli`). No port patch changed.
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
