# 8631

[8631-intpatch-crossing-on-a-border-that-is-no-seam.patch](../../opencascade/8631-intpatch-crossing-on-a-border-that-is-no-seam.patch)

W-631, sections of two parametric surfaces (EndLinesAtCrossings in IntPatch_Intersection.cxx), after 8116 and 8316: a
crossing on a border between two faces is looked at as one on a seam is, and a line that leaves along another ray, one
without a vertex on a border close by and a walk that stops where it starts are not taken for the line of a ray.
Before, a piece of the section from the touching place to a seam close beside it was missing, and Common of two bent
tubes, the side of one in two faces, was empty and valid.

Test: geometry/tests/port/p8631-crossing-on-a-border-between-two-faces.cpp (geometry.port.8631), OCCT alone: Common,
Fuse and Cut in both orders of two bent tubes 0 to 1.9e-7 mm apart. test_border_through_the_place: the side of one in two
faces, the reported pair first. test_border_beside_the_place: both in two faces, and a border that a line crosses without a
vertex. test_closed_tubes: a walk that stops where it starts, and a line whose last step passes the crossing.
test_border_and_a_spline: another geometry. test_section_has_the_short_piece: another caller, IntTools_FaceFace alone.
The before/after proof (`tools/occt-port-proof.py 8631`) is still to run.

## Measured

A trial (31.12.2026) on the kernel of kernel-check, K55: ParamParamPerfom and what it calls were led to a copy of the
patched source. **The patch itself has not run in the kernel yet**; it applies last and compiles. The test above fails in
every function without the copy and passes with it.

Common of two tori, wrong rows of 36: the seam or border 0.001, -0.001 and 0.01 mm beside the place, that of the other tube
through its own place, gaps of 0, 1e-9, 5e-9, 2e-8, 1e-7 and 1.9e-7 mm, both orders.

| In halves | Beside the place | Angle | Without | With |
|---|---|---|---|---|
| none | the first tube's seam | 0, 45 | 0, 2 | 0, 0 |
| none | the second's | 0, 45 | 0, 2 | 0, 0 |
| the first | its border | 0, 45 | 1, 0 | 0, 0 |
| the first | the second's seam | 0, 45 | 6, 23 | 0, 0 |
| the second | the first's seam | 0, 45 | 3, 26 | 0, 0 |
| the second | its border | 0, 45 | 0, 0 | 0, 0 |
| both | the first's border | 0, 45 | 4, 7 | 0, 0 |
| both | the second's | 0, 45 | 8, 10 | 0, 0 |
| none, the second rolled 0.5 mm | the first's seam | 0, 45 | 3, 7 | 1, 0 |

No row that was right is wrong with it. (Section 8116's table is from another trial, with other copies; some of its counts
differ by a few rows.)

The second tube as a B-spline, exact tolerances, 0.001 and 0.01 mm beside the place, gaps of 1e-9, 5e-9 and 1e-7 mm, both
orders, wrong rows of 12:

| In halves | Beside the place | Angle | Without | With |
|---|---|---|---|---|
| the first | its border | 0, 45 | 2, 2 | 2, 2 |
| the first | the second's seam | 0, 45 | 0, 8 | 0, 0 |
| both | the first's border | 0, 45 | 6, 4 | 2, 6 |
| both | the second's | 0, 45 | 0, 3 | 0, 0 |

Two of these rows are right without the patch and wrong with it: both in halves, 45 degrees, the first's border 0.001 mm
beside, 1e-9 mm apart, both orders. Traced: without it a piece of the section is missing, and a vertex 0.0011 mm wide joins
what is left. With it all eight pieces are there, each at its place, and a later step loses the Common.

These older port tests passed with the trial: 7031, 7122 (7 files), 7212 (5), 7213 (the line's ends), 7344, 7350, 7448, 7527,
7632, 7654, 7656, 7711, 7733 (2), 7843, 8088, 8116, 8285 and 8316. Those that take longer than kernel-check's 40 s ran one
function at a time. test_pipes_a_little_aside_are_cut_where_they_cross (7213) had no end within that time, without the
trial either, so it is not known. 7344 takes as long as before. OCCT's own groups and the shared cases have not been run.

## What stays

- Closed tubes at a right angle, the first's seam 0.01 mm beside the place on top, the second rolled 0.5 mm away, 5e-9 mm
  apart, the second one first: Common is empty and valid. The walk from the mesh (IntPatch_PrmPrmIntersection) stops inside
  both faces at (0.112, -0.110, 0.994). The line walked again ends on the seam at (0.0103, -0.0100, 0.99995), and nothing
  walks on beyond the seam from there, for SeamStarts knows only the lines of the first walk.
- The rows with a B-spline in the table above. Their cause is in a step after the section where it was looked at (W-315).
- A quadric and a parametric surface, surfaces that part by more than 2e-7 mm, and a border that is not a parameter line of
  its surface: a crossing on such a border is passed over as before.
