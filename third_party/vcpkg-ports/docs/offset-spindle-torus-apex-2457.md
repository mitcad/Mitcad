<!-- SPDX-License-Identifier: MIT -->
# A spindle torus enlarged up to its apexes, and no shape reported: 2457

mitcad#2457, GitHub mitcad/Mitcad#678. Back to the
[port's README](../README.md).

## Overview

- **2457** stops the enlarged face of a spindle torus (its major radius
  smaller than its minor one, so that it meets itself at two apexes on its
  axis) at the apexes on the face's side, as the offset already stops a
  cone's at its apex; and it makes an offset whose unwinding keeps no shell
  an error (`BRepOffset_UnknownError`) instead of success with no shape.
- The reported body (a shelled block's top with rounded edges and a rounded
  bead ending at a corner in a spindle torus of major radius 0.6 and minor
  1.4) gave no shape for any offset of its faces, also of faces far from
  that corner; with the patch it closes up, and with patch 2418 before it
  (MitCad's port) the result is valid (see
  [Without patch 2418](#without-patch-2418)).

## The case

MitCad's Offset Face moves whole faces by the kernel's offset of the body
(`BRepOffset_MakeOffset`, Skin, the intersection join, each moved face its
own offset, every other face 0), which rebuilds every face of the body. To
intersect the faces' offsets with each other, `EnLargeFace` enlarges each
face; on a periodic surface by a tenth of the rest of the period on each
side. The spindle torus face at the corner runs in v from 3pi/2 to 2pi (from
the tube's bottom to its equator); its apex is at v = -acos(-0.6/1.4), so
the enlarged face (v from 4.24) passed it by 0.03 rad into the torus' other
part. There its offset met its neighbours' a second time (a loop of
B-spline edges round the apex), its own loop did not close, the outer
rounding beside it was left as its untrimmed enlarged face (edges 1e7 mm
long), and the unwinding (`SelectShells`, `Deboucle3D`) dropped the shell
with these free edges: `MakeOffsetShape` then reported success with an empty
shape. MitCad read that as "the offset produced no solid" on Linux, and the
reported 0.72.0 on Windows ended in an access violation at address 0x60.

With the patch the enlarged face stops at the apex (a spindle torus also
given as a `Geom_OffsetSurface` of one, its minor radius with the offset);
`MakeFace` takes the iso there for a point, a degenerated edge. The four
faces moved 2 mm give 23808.4 mm3 in DRAW on the chain without patch 2418,
the sum of their moves.

## Without patch 2418

On the chain without patch 2418 one edge of that result comes out with a
tolerance of 2.9 mm: the tangent edge between two faces whose offset is 0
(a sloped plane and a swept band, a B-spline whose parameter runs 38 times
faster than the edge's), trimmed where the moved faces' new positions meet
them. `BRepOffset_Inter2d`'s `ExtendPCurve` makes the band's straight curve
under the edge (a two-pole B-spline over [-2.72, 0]) a line of unit speed
from its first pole, which puts the curve at the other end of the band.
With patch 2418 before this one, as in MitCad's port, the result is valid:
the Offset Face of the four faces builds, 23801.198 mm3 (MitCad's measure),
as does the torus with Tangent Chain, which grows to the same four faces.

## 2459: a local extension for the torus's remaining wall

Offsetting just the large inner torus leaves a curved wall beside the
sloped band and three steps at tangent seams. The wall to remove is
narrow but spans a half circle. Defeaturing extended all its neighbours
by the wall's bounding-box diagonal (74.59 mm on the reported design).
The extended faces crossed distant parts of the body, so MakerVolume
failed to keep the original body and the opposite planar face.

For one B-spline wall beside a single moved torus, Offset Face lets OCCT
try an extension of at most three times the offset distance first. The
neighbours are still trimmed on their own surfaces. OCCT must account for
the remaining faces and remove the wall. If the attempt fails or makes an
invalid shape, the original extension is tried with the same checks.

The torus-only test's reference comes from the cross section of the ring
before and after the move. For each height, use the smaller of the radial
extent of the swept band and the torus. The torus radius is 20.01 mm plus
the horizontal coordinate of its section circle, with minor radius 12.99
mm before and 10.99 mm after. Above the moved torus the tangent step has
constant radius 20.01 mm. Integrate half of pi times the difference of the
squared radial extents over height to obtain the added volume of
2630.491674 mm3. The swept band's conical fit is within 3.06 micrometres.
The existing volume comparison tolerance is retained.

## Reports and tests

- The port test geometry.port.2457 (mitcad#3044: the enlargement of
  spindle torus faces, and offsets that keep no shell, on synthetic shapes,
  each failing without the patch at the port's tip, where patch 2631 closes
  the reported body without it), the cli test on the reported design and
  the lab cases: [section 2457](opencascade-patch-tests.md#2457) and
  [section 2459](opencascade-patch-tests.md#2459).
- Report for OCCT: the enlargement past the apex reproduces on a spindle
  torus face alone (BRepOffset_Tool::EnLargeFace, the DRAW command
  OCC30391), and the success with a null shape on OCCT's own case
  offset/shape_type_i/B8 or a plate whose top is moved past its bottom; a
  synthetic body whose whole offset fails through the enlargement alone is
  still to be found.
