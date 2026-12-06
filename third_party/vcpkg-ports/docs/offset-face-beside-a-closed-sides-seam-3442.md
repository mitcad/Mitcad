<!-- SPDX-License-Identifier: MIT -->
# Offset of a face beside the seam of a closed side (3442)

mitcad#3442 (follow-up of mitcad#3171). Back to the [port's README](../README.md).

## Overview

- **3442** lets the offset of a plate's top build where a hole in the top
  opens the plate's side a micrometre or less beside the side's seam, the
  side one face of a closed spline extrusion: three faults of
  `BRepOffset_MakeOffset` each lost the hole's crossing next to the seam,
  and the offset gave no body or a wrong one. This patch fixes two of them;
  port patch 3443 the third.

## 3442-brepoffset-offset-face-beside-a-closed-sides-seam

### The case

A plate 1 mm thick of a closed spline outline about 2100 mm long through
(500, 0), (379, 75.7), (0, 90), (-379, 75.7), (-500, 0), (-329, -65.7),
(0, -110), (329, -65.7) (the clamped cubic B-spline MitCad's sketch solver
makes of a closed fitted spline, port patch 2979's plate), so its side is
one face with a seam at (500, 0). A hole 0.48 across and 0.5 deep from the
top centred at (499.75999, 0) crosses the outline 0.0001 mm beside the seam
(and 0.048 mm on), so the top keeps an edge 0.0001 mm long from the seam's
vertex to the hole; centred at (499.7599, 0), 0.001 mm. The top is then
offset 0.4 as MitCad's Offset Face does (`BRepOffset_MakeOffset`, Skin,
sharp joins, tolerance 1e-6, the other faces kept on their surfaces).
Without the patch the hole 0.0001 mm beside the seam gave a "valid" solid
of two faces (60570 mm³ for 225789), 0.001 mm no shape (MitCad: "the
body rebuilt around them does not close up"); since port patch 3443 came
in before it in the chain, 0.001 mm builds without this patch too, and
0.0001 mm still needs it.

The side's enlarged face meets the moved top, the hole's floor and wall in
closed sections (B-splines closing at the seam, not periodic). Three things
lost the crossing beside the seam:

1. **`BRepOffset_Inter2d`'s `EdgeInter`** crossed two edges in a face's
   parameters with a fixed tolerance of 1e-7. Along the side's outline the
   parameter runs about 2100 mm per unit, so 1e-7 was 0.0002 mm: the
   hole's wall line at u = 5e-8 (0.0001 mm from the seam) was taken to
   cross the floor's new section at the section's end (u = 0) as well as
   where it does. That second vertex (at the seam, its tolerance the 1e-4
   between them) was stored on the wall line next to the true crossing and
   fused with it, so the section's piece from the seam to the hole had no
   length. Now the tolerance is the face's parametric resolution of 1e-7
   in space, where that is finer (1e-12 at the least): on the side
   2.4e-11, on a cylinder of radius R over 1 mm 1e-7 / R in its angle; on
   planes unchanged.
2. **`BRepOffset_Tool::Inter3D`** built the 3D curves of the enlarged
   faces' edges with `BRepLib::BuildCurves3d`, which gives every edge it
   builds a curve for a tolerance of 1e-5. With it the floor's crossing
   beside the seam got no vertex on the floor's new section (the section
   was trimmed between the far crossing and itself). Now
   `BuildCurves3dAtDeviation` builds the same curves and sets each such
   edge's tolerance to the measured deviation between its 3D curve and its
   p-curves (`BRepLib_ValidateEdge`, at least its own tolerance before and
   `Precision::Confusion()`), never higher than `BuildCurves3d`'s.
3. **`TrimEdge`** (`BRepOffset_MakeOffset.cxx`) trims a new edge that runs
   all round a periodic curve over the arcs of the edges it is the image
   of, which may cross the curve's origin (port patch 2050). The side's
   sections are closed but not periodic, so the image of the top's short
   edge (from the hole's crossing across the section's origin to the seam)
   was trimmed between its smallest and largest vertex parameter: the rest
   of the outline. Port patch 3443 (mitcad#3443, before this one in the
   chain) trims an edge closed in one vertex all along such a curve the
   same way; this patch first did that itself and leaves it to 3443 now
   (with 3443 and without its own trim, both holes offset as above in the
   OCCT lab).

With the patch both offsets are one valid solid of five faces, the hole
kept, the volume the cut plate's and the top's area times 0.4.

The hole 0.00001 mm beside the seam (centre (499.759999, 0)) still gives
no shape (MitCad refuses it in words). There the cut itself already merges
the top's seam vertex with the hole's crossing 0.00001 mm away into one
vertex (tolerance 9.4e-6) and gives the floor's crossings a tolerance of
4.8e-4, larger than the gap: the hole's crossing and the seam are one
point of the cut body at the top and within the floor crossing's own
tolerance of the seam lower down, so the offset has no separate crossing
to keep. A hole straddling the seam (centre (499.76, -0.03)) offset
before and does after.

### What changes elsewhere

In the OCCT lab's shared set two other cases change:

- 2418-pipe-shell: the pipe without its rounding made a thick solid 2 mm
  inward, Sharp, measures 1018495.543 mm³ for 1018496.259 with DRAW's
  default integration (valid both ways; 2512228.460 to .461 for the
  rounded pipe 5 mm inward); the edges the offset builds 3D curves for keep
  their measured deviation as tolerance instead of 1e-5. Integrated
  adaptively (relative 1e-9, case 3442-pipe-shell-crotch-sharp-volume)
  that solid measures 1019549.133 mm³ on both chains: the default
  integration's noise, not a change of the solid.
- 3384-neck-thinner-than-twice-the-wall (a lab case of mitcad#3384): the
  plate with a lofted neck offset 0.2 inside, Sharp, was done and invalid
  before and is not done now. MitCad refuses both (an invalid result fails
  its validity check). (While this patch did its own trim of closed
  curves, before 3443, 2457-spindle-torus-quarter changed as well; it does
  not now.)

Tests: [opencascade-patch-tests.md, 3442](opencascade-patch-tests.md#3442).
