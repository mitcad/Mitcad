# 8548

[8548-chfi3d-end-along-an-arc-only-where-it-runs-along-the-face-at-the-end.patch](../../opencascade/8548-chfi3d-end-along-an-arc-only-where-it-runs-along-the-face-at-the-end.patch)

W-548, the single edge of mitcad#8064's report from 1.3 to 0.01 (ChFi3d_EndAlongTangentArc in
ChFi3d_Builder_C1.cxx), after 3375: the construction for an end whose walls are tangent is taken only where they
are. Before, a contact a little past the corner of two walls that meet at an angle was ended that way, and the
result crossed itself.

Test: geometry/tests/port/p8548-rounding-just-past-the-nose-of-its-end-walls.cpp (geometry.port.8548), OCCT
alone: a bar whose front is two walls of 1.15 that meet in a nose, its upper edge rounded from r at the nose to
0.3 at the far end. test_contact_just_past_the_nose has the reported nose with radii on both sides of the
wall's height, test_other_noses walls that turn by 0.2 to 107 degrees and a larger bar.
The before/after proof (`tools/occt-port-proof.py 8548-chfi3d-end-along-an-arc-only-where-it-runs-along-the-face-at-the-end`) is still to run.

## Measured

With the kernel of kernel-check (K55), without the patch, walls of 1.11 that lean back by 0.31:

| r | Edge to the nose within 0.005 | Result |
|---|---|---|
| 1.0 | the contact is on the first wall | valid |
| 1.12 to 1.22 | yes, 0.0001 to 0.0045 | not valid, tolerances up to 0.047 |
| 1.24 to 1.5 | no, 0.006 and more | valid, tolerance 0.0001 |

At r 1.2 so were walls that lean back by 0.002 to 0.6. Where the construction was not taken every nose was
valid, down to a turn of 0.0036 rad. In the body of 3375's own test the edge comes to the cylinder at less than
0.00001 rad.
