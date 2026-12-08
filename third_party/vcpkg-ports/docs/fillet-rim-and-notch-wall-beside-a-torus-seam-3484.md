<!-- SPDX-License-Identifier: MIT -->
# A rim and a notch wall's edge rounded beside a torus' seam (3484)

mitcad#3484, the follow-up of [3304](fillet-rim-beside-a-seam-3304.md):
the stress corpus' items of that family run with MitCad on dev, and the
items 3304 left (the notch wall's edge on a torus, the variable-radius
rims, the thin tori, the torus items of "cannot join roundings at a
vertex"). Back to the [port's README](../README.md).

## The items run with MitCad

The named scripts were run with `mitcad-cli run` on dev 40103d819d (port
patches up to 3689, with 3304 and 3433), each alone, 7.12.2026:

| group | items | on dev 40103d819d |
|---|---|---|
| sphere items of "fillet wider than the face" | the fifteen (constant and variable radius) | each ok, one body |
| "would leave the body open": large tori (1500 and 400) | S2607 S5376 S8051 S8618 S8678 | each ok |
| "would leave the body open": variable-radius cylinders | S5325 S6123 S7471 | each ok |
| "would leave the body open": the small torus (1.8 and 0.6) | S3652 | still refused: the body open |
| "would leave the body open": the notch wall's edge on a torus (30 and 8) | S3849 S4684 S5356 | refused: the body open (solved by this patch, below) |
| "cannot join roundings at a vertex": thin tori (500 and 0.5) with a neck, a sweep or a sphere at the seam | S1100 S6242 S7982 | refused: "an edge met twice" (PerformMoreThreeCorner) |
| "cannot join roundings at a vertex": the small torus | S9202 S9875 | refused: the rim's walk fails |

So the variable-radius items (the cylinders above and the variable sphere
items S2842 S5918 S9250) build with MitCad on dev. In DRAW the same
cylinders rounded with `mkevol` and `updatevol` (r at the notch's vertices
to 2r halfway, [3304's third round](fillet-rim-beside-a-seam-3304.md#third-round-what-is-left-traced-mitcad3484))
are still inside-out solids. MitCad gives a variable set's radii as a law
of its own along the chain (`add_variable` in `geometry/src/dressup.cpp`,
through patch 0920's law of the callers), not as DRAW's points, and builds
one closed body (`cli.fillet_variable_rim_beside_seam`, the volumes of the
run on dev). Which difference of the two laws keeps the DRAW construction
inside out was not traced: no MitCad item shows it.

## The notch wall's edge on a torus

The upper half of a torus of 30 and 8 (60 across, a section of 16), a
notch of 0.95 on the outer rim with its near side 1e-5 over the torus'
seam (S3849) or 2e-5 (S4684) or 1e-5 (S5356) clear of it; both rims and
the notch wall's edge on the torus rounded 0.8. Near the seam the notch's
wall meets the torus in two edges: one from the notch's vertex on the rim
(38, -3.5e-5, 0) up to the seam at (37.974, 0, 0.648), within 1.6e-4 of
the seam's line, and the rest from there over the notch to its far vertex.
The rounding of the wall's edge runs from the notch's vertex across the
seam to the far vertex; its contact on the torus lies 0.8 round from the
wall, on the far side of the seam, and reaches the seam at z = 3.40.

Traced in the OCCT lab (MITCAD_TRACE_FILLET_WALK and prints in the
corners), on dev's chain:

| body (DRAW, `mitcadblend`) | before | with the patch | the notch turned 0.3 rad away |
|---|---|---|---|
| the outer rim and the wall's edge, the notch 1e-5 over the seam | invalid, 38.5348 taken | valid, 38.5176 | valid, 38.5159 |
| both rims and the wall's edge, over | invalid (inside-out, -15389.7) | valid, 61.1716 | valid, 61.1699 |
| the outer rim and the wall's edge, 2e-5 clear | invalid, 38.5346 | valid, 38.5174 | |
| both rims and the wall's edge, clear | invalid (-15389.7) | valid, 61.1714 | |
| the outer rim alone, over | valid, 38.296 | the same | valid, 38.292 |
| the wall's edge alone, over | valid, 0.284044 | the same | valid, 0.28291 |

The first deviation: the corner of the rim's and the wall's roundings at
the notch's vertex beside the seam. The far vertex's corner (away from the
seam) is a bevel (PerformTwoCornerbyInter) and builds. At the near vertex
the rim's stripe ends in the piece patch 3304 walked across the seam
(`WalkedAcrossSeamAtEnd`), its contact on the torus at v = 0.11134 from
u = -0.12416 to +1.7e-5, in the period centred on the seam; the wall's
stripe starts there with its contact on the torus from u = 6.26679 (on
the rim, z = 0) to 6.28319 (the seam, z = 3.40), in the face's own period.
Both ends are AllSame, so PerformTwoCorner asks `ChFi3d_IsInFront` for the
crossing of the two contacts on the torus (at about (37.946, -0.599,
0.889), u = -0.0158 or 6.2674). `ChFi3d_IntTraces` intersected the two
p-curves as they were, 2π apart: no crossing, with the traces enlarged too,
and the corner fell to PerformMoreThreeCorner's filling. Its face cut the
torus face along a curve below the flat face (z = -0.017) and the torus'
wire crossed itself (BRepCheck: a self-intersecting wire, the shell
unorientable, the filling's face a subshape of bad orientation).

The items are built from primitives (no stored file): the lab's body is
the item's, exact, and the before-and-after differ only by the corner.

## 3484-chfi3d-bevel-corner-beside-a-torus-seam

`ChFi3d_IntTraces` takes the common face (`ChFi3d_IsInFront` passes the
face it found). Where two non-periodic traces do not cross as they are and
the face's surface is periodic, `ChFi3d_ShiftIntoPeriodOf` samples both
curves' parameter boxes and finds the whole periods that bring the
second's box onto the first's (the boxes meeting within a tenth of the
larger one's width), and the second trace, moved by them, is intersected
again. The parameters found are the curves' own, so nothing else changes:
the corner builds its bevel, the rim's contact on the torus cut at the
crossing short of the seam and moved into that side's period as patch 3304
has it. Traces that cross as they are, periodic traces and faces whose
surface is not periodic are taken as before.

## Not solved

(Followed up in mitcad#3757,
[fillet-thin-torus-rim-beside-a-notch-3757.md](fillet-thin-torus-rim-beside-a-notch-3757.md):
the thin torus with the notch away from the seam builds with patch 3757;
the first deviation there was the rim's walk stepping over the notch and
the seam, not the end corner.)

- **The thin tori** (500 and 0.5, a notch of 0.06 on the outer rim, both
  rims and the notch's edge rounded 0.05; S1100, S6242, S7982 with a neck,
  a bent tube or a sphere joined at the seam besides): in the OCCT lab on
  dev's chain with this patch, the outer rim alone builds without the notch
  (1.99572 taken) and fails with it, beside the seam and away. With the
  notch 1e-5 clear of the seam the rim's walk runs from the notch round to
  the seam and the piece past the seam drags (one point; the stretch from
  the seam to the notch's near wall, 1e-5, is shorter than a step). With
  the notch 0.4 from the seam the rim is two edges, both walked, and the
  end of the rim's rounding at the notch's wall fails at both of the
  notch's vertices (Corner_End: one blend's end cut by the notch's
  cylinder of 0.06, the rounding 0.05 on a rim of 500.5); with the notch's
  edge rounded too the solid is invalid (1.99615 taken, as in
  [3304's second round](fillet-rim-beside-a-seam-3304.md#the-items-left-after-the-first-merge)).
  So the first deviation is the rim's end at the notch's wall on this thin
  torus, not the seam; the MitCad items' "an edge met twice" is
  PerformMoreThreeCorner taking that failed end. Needed: the end of the
  rim's rounding cut by the notch's wall built at both of its vertices
  (traced to the corner kind only, not into the end corner's steps).
- **The small torus** (1.8 and 0.6; S3652, S9202, S9875): still refused on
  dev with patch 3433 (S3652: the body open; S9202 and S9875: the rim's walk
  fails). Its trace is in
  [3304's third round](fillet-rim-beside-a-seam-3304.md#third-round-what-is-left-traced-mitcad3484)
  (a last stretch of the rim shorter than a walk step between the seam and
  the notch's wall); 3433 carries an analytic piece across a seam, and the
  torus' rim rounding here is walked.

## Reports and tests

- `geometry.port.3484`
  (`geometry/tests/port/p3484-rim-and-notch-wall-beside-a-torus-seam.cpp`):
  the half torus with the notch 1e-5 over the seam (the outer rim and the
  wall's edge; both rims and the wall's edge) and 2e-5 clear of it (both
  rims and the wall's edge), one valid solid each, the volume within 2e-4
  of the notch turned 0.3 rad away.
- `cli.fillet_rim_and_notch_wall_beside_torus_seam`: the stress corpus'
  three items (S3849, S4684, S5356) with MitCad's commands, ok, about 61.17
  taken from each body (the lab's volume, within 1e-4 of the body).
- `cli.fillet_variable_rim_beside_seam`: the variable-radius cylinders and
  spheres (S5325, S6123, S7471, S9250, S5918, S2842) with MitCad's
  commands, ok, with the volumes of the run on dev 40103d819d.
- OCCT lab case `3484-rim-and-notch-wall-rounded-beside-a-torus-seam`; the
  case `3304-seam-items-left-after-the-rim-fix` changes with it (its torus
  row with the wall's edge valid, 61.1716). The before/after proof is in
  [opencascade-patch-tests.md](opencascade-patch-tests.md#3484).
