# 8770

[8770-bopalgo-touch-hands-an-edge-over-only-between-two-sections.patch](../../opencascade/8770-bopalgo-touch-hands-an-edge-over-only-between-two-sections.patch)

W-770, booleans (ProcessExistingPaveBlocks and IsMetBySection in BOPAlgo_PaveFiller_6.cxx, UniteMeetings in
BOPAlgo_PaveFiller_3.cxx, myTouches new), after 8636 and 8638: an edge that a section only touches is handed over to
the treatment of the sections only where sections of one face with two other faces touch it.

Test: geometry/tests/port/p7733-section-branches-a-hair-apart-at-a-seam.cpp (geometry.port.7733), OCCT alone. Its rows
"B-spline and torus" and "torus and B-spline" at 0 degrees, 3.1e-7 mm apart, tolerance 0, failed from K95 on, the
first snapshot with 8636 and 8638. The other side of the limit is geometry.port.8636: its arcs that both sections only
touch still need their one vertex (test_an_arc_only_touched).

## What failed

| Row, 3.1e-7 mm, exact tolerances | Common | Fuse | Cut |
|---|---|---|---|
| B-spline and torus | 5.3332, right | 31.5073 for 51.3535 | 0 for 19.8462 |
| torus and B-spline, reversed | 5.3332, right | 25.1794 for 51.3535 | 0 for 26.1741 |

The part of the B-spline's tube outside the other one is missing. Both tubes as tori or both as B-splines are right,
and so are all rows with 4e-6 mm and at the other gaps.

## The cause, read from the code

**Read, not traced.** The result bears it out: geometry.port.7733 failed in K95, K96 and K98 without this patch and
passes in K99.4 with it, all rows, and geometry.port.8636 and 8638 pass there too.

- 8638 has no part in it: it asks for sections of two pairs of faces, and the tubes have one pair that meets.
- 8636 changed two things for such a section: one touch within the section's tolerance hands an edge over, and
  meetings of one place are united. With this patch both ask for sections of two pairs, so the tubes' sections are
  treated as before 8636.
- Which edge was handed over is not known. A tube's seam next to the place where the tubes almost touch is likely:
  it is 3.1e-7 mm off the other tube, and IsBesideBranches (7448) says what follows when such a piece is put into it.

If geometry.port.7733 still fails, it prints the edges, the sections and the blocks of the two faces for the row.
