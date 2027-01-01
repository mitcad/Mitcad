# 8520

[8520-chfi3d-foot-s-roundings-end-at-a-ridge-of-less-than-the-angular-tolerance.patch](../../opencascade/8520-chfi3d-foot-s-roundings-end-at-a-ridge-of-less-than-the-angular-tolerance.patch)

W-520, roundings (ChFi3d_Builder::ComputeData; ChFi3d_TurnsAtEndCrease, new), after 0750, 8255 and 8369: the
two roundings of a post's foot across a ridge of less than 0.573 degrees end at the ridge, as those of a hole's
mouth do in a valley. Before, they ran on over it under a tolerance of up to 0.0116, or the body was not built
or not valid.

Test: geometry/tests/port/p8255-rounding-across-a-slight-crease.cpp (geometry.port.8255), OCCT alone, every
edge given first in turn, one valid solid, the volume within a hundredth of the calculated one, no tolerance of
0.001 or more. test_foot_across_a_slight_ridge has the reported feet.
test_ridge_on_either_side_of_the_limits has ridges of 0.06, 0.57 and 0.58 degrees, and as a second geometry the
bottom edge of a blind hole over a ridge, by 2.5 to 5.6, and by 5.8, just past the patch's limit, where
all is as before. The before/after proof (`tools/occt-port-proof.py 8520`) is still to run.

## Measured

**The patch itself has not run in the kernel yet.** A trial (31.12.2026) on kernel-check's kernel, K55:
ComputeData was led to a copy with the patch, its rule switched off and on, and PerformTwoCornerbyInter and
ChFi3d_ComputeCurves to copies of the current ones, because K55 has no 8369. The largest tolerance; off, it gave
the ticket's figures:

| Foot's slopes, axis beside the ridge, radius | Without | With |
|---|---|---|
| 0 and -0.4, 0.5, 1 | 0.0033 | 0.0003 |
| 0 and -0.4, 4, 1 | 0.0036 | 0.0001 |
| 0 and -0.4, 2, 2 | 0.0060 | 0.0001 |
| 0 and -0.4, 0.5, 5 | 0.0113 | 0.0001 |
| 0 and -0.2, 1, 2 | 0.0030 | 0.0005 |
| 0 and -0.2, 1, 6 | 0.0063 | 0.0001 |
| 0 and -0.1, 1, 5 | 0.0028 | 0.0005 |
| -0.2 and -0.3, 0, 0.5, 2 and 6 | not built | 0.0001 |
| -0.2 and -0.3, 1, 0.5 | not valid | 0.0004 |
| -0.3 and 0, 1, 0.5 | not valid | 0.0002 |

Without 8369 some of these keep up to 0.2: the patch needs it. In the same trial the test's two new functions
fail 45 and 18 checks without the rule and none with it.

Sweeps, the first edge given first; "right" is valid with a tolerance below 0.001:

| Bodies, from 0.06 degrees on | Number | Right without | Right with | Lost |
|---|---|---|---|---|
| posts' feet by 0.5 to 6 | 84 | 28 | 84 | 0 |
| feet of a conical post by 0.5 to 6 | 44 | 19 | 44 | 0 |
| blind holes by 0.5 to 5.2 | 36 | 13 | 36 | 0 |
| blind holes by 5.4 to 7, with a limit of 0.5 | 36 | 19 | 19 | 0 |
| bars at 30 to 90 degrees across the ridge by 0.5 to 5, where the rule does not act | 48 | 44 | 44 | 0 |

The last limit is 0.4. By 5.5 and 5.8 with no limit, 42 holes with the axis 0 to 1.2 beside ridges of 0.06,
0.15 and 0.3 degrees were all right. By 6 to 7, 27 that were right came out not valid without a limit.

152 tests of the port tests of 42 other patches ran in the trial. The rule acts in two of them only: in 6953's
feet across ridges of 0.05 to 0.2 degrees, 0.0017 to 0.0067 before and up to 0.0001 now but for one that keeps
0.0023, and in 8255's foot across 0.06 degrees, 0.0005 before and 0.0003 now. OCCT's blend group and the shared DRAW cases have not been run with it.

## What stays

- Across less than some 0.057 degrees both edges of the foot are one contour, which does not end at the ridge:
  0.0012 by 1, 0.0029 by 3 and 0.0045 by 6 at 0.05 degrees; across -0.02 and -0.03 with the axis over the ridge
  it is not built by 3 and 6. All the same without the patch.
- Blind holes past the limit, with and without the patch, below and above 0.573 degrees.
- Two of those bars, at 30 degrees by 5, are not built, and two more, across -0.5 and 0 and across -0.2 and -0.3,
  end the program in the kernel (signal 11), with and without the patch.
- A wall with a round end, across a ridge at its tip: not valid or not built by which edge is given first, at
  0.4 and at 0.7 degrees.

## Tried and not kept

- The ball's turn in the middle of a contour, 8255's in StartSol, for ridges too. One contour round the whole foot,
  without StopChainsAtTurns, is then built across 0.7 to 4 degrees, where it is not now. But blind holes across 0.03
  and 0.05 degrees that were valid came out not valid, and the feet in one contour there kept their tolerance.
- To cut the walk past the end back where it stops short of the singular section
  (ChFi3d_CutSingularExtension): narrow holes were not valid with it either.
