# 9113

[9113-chfi3d-foot-of-a-boss-cut-by-sections-wherever-its-seam-lies.patch](../../opencascade/9113-chfi3d-foot-of-a-boss-cut-by-sections-wherever-its-seam-lies.patch)

W-1113, fillets (ChFi3d_KPartCutToEnd, ChFi3d_RollsToEndCut), after 8286 and 8317: the foot of a boss up to
0.00001 mm less deep than the ball reaches, rounded up to an arm's walls, is built whatever the last digits are.
Before, the wall's cut was taken from an intersection of two surfaces that all but touch where no seam lay under
it, and some bodies were not built, on each platform others.

Test: geometry/tests/port/p9113-foot-of-a-boss-whatever-the-last-digits.cpp (geometry.port.9113), OCCT alone:
three bodies with seams at chance angles that were not built on Linux; forty more with both seams at chance angles
from a fixed seed, 0.000001 to 0.000006 mm less deep; the three that a build for Windows did not make, with the
processor set to round upwards and downwards; the boss's seam 0.0087 and 0.0122 mm inside the foot's end; and walls
that cross the boss at an angle.

The bodies with the processor's rounding changed are left out, each rounding for itself, where sin and cos are then
off by more than four times 2.2e-16: the test measures that first and prints the number. The forty bodies with normal
rounding take their place there, as each angle turns the last digits by itself.

The before/after proof (`tools/occt-port-proof.py 9113`) is still to run.

## Measured before

The body of geometry.port.8317 (tangent walls, a cone below the boss), both seams at chance angles, 40 pairs at each
depth, on Linux with the kernel of K102:

| Less deep by (mm) | 0 | 0.000001 | 0.000003 | 0.000005 | 0.000006 | 0.000008, 0.0000099, 0.000012, 0.0001, 0.5 |
|---|---|---|---|---|---|---|
| Not built, of 40 | 1 | 7 | 2 | 0 | 1 | 0 |

With the processor set to round upwards, geometry.port.8286 and 8317 fail there at the lines at which the build for
Windows does: 0.000005 mm less deep, the boss's seam at 90 degrees, no cone or its seam at 0 or 270. In all of these
but the one at depth 0 the end of the foot at 176.18 degrees has no seam under the wall's cut; the ends that have one
were cut section by section already.

## Measured with the patch

On Linux: geometry.port.8286 and 8317 pass with the processor rounding to nearest, upwards and to zero (upwards and
to zero they failed before), and so do this patch's bodies with seams at chance angles and with the processor's
rounding changed. Of 400 bodies with seams at chance angles 1 is wrong, before 11: the one at depth 0, seams at
176.19223055056497 and 343.43690844388885.

On Windows, K127's kernel with 9113 and 9115: of 600 bodies with seams at chance angles at ten depths, with normal
rounding, 0 are wrong, and 0 on Linux. Rounded upwards the nine bodies of the test were not valid. The cause is not the
patch: with the rounding changed, sin and cos of the maths library are off by up to 2.86e-10 there, a million times
the last digit, and exact on Linux. With sin and cos made off as much on Linux while the rounding is changed, the same
nine bodies fail at the same face with the same status.

## Not repaired: a seam just before the end of the foot

In that body the boss's seam lies 0.0026 mm before the end of the foot. With the seam 0 to 0.0026 mm before it the
result is not valid at any depth, with the patch or without. That is an older fault, W-1152. To cut both pieces that
meet at such a seam section by section was tried here and changed nothing.
