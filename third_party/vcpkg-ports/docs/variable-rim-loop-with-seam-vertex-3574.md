<!-- SPDX-License-Identifier: MIT -->
# A variable rounding of a rim of two edges that meet at a cylinder's seam vertex (3574)

mitcad#3574, the case left open by
[3383](variable-rim-over-shallow-notch-3383.md) ("Not solved": the notch
turned 0.3 rad from the seam, the rim two edges). Back to the
[port's README](../README.md).

## Overview

- **3574** gives a variable radius given at points spaced very unevenly
  along a spine a law that does not swing past the radii given (it fell
  to no radius and below along a rim's long edge), and cuts the walk on
  past a spine's end at its first faster but still regular section where
  the point before it lies too close to the end.

## The case

3383's body (a cylinder 1200 across and 2400 tall, a notch, a cylinder of
70 from z = 1800 up through the top, on the top's rim) with the notch
turned 0.3 rad round the axis from where its corner meets the side's seam
line, on either side of it. The cylinder's seam vertex then lies on the
rim, and the rim is two edges, 3450 and 180 long, meeting tangentially at
it. The top's loop (the rim and the notch's edge) is rounded with each
edge's law, 84 at its ends and 168 at its middle (DRAW's updatevol,
BRepFilletAPI_MakeFillet::Add with the law's points).

| body (DRAW: mkevol, updatevol, buildevol) | before | with the patch |
|---|---|---|
| the loop, 84 to 168, the notch after the seam | fails | one valid solid, 8 faces, tolerances within 1e-4, 13313753.9 taken |
| the loop, 84 to 168, the notch before the seam | invalid (an inside-out body, -4031898 left of 2709832284), 6 faces, edge tolerances up to 1000 | the same as after the seam |
| the rim alone, 84 to 168, either side | fails | one valid solid, 9 faces, 12377378.3 taken (edge tolerances 1.05, as the constant rim's 1.03) |
| the loop, a constant 84 | valid, 5618685.8 taken | the same |

## 3574-chfi3d-variable-radius-law-without-swings-and-run-on-cut-at-a-regular-section

Traced in the OCCT lab with the walk's trace (MITCAD_TRACE_FILLET_WALK,
2141) and prints of the radius law.

**The law.** ChFiDS_FilSpine::ComputeLaw interpolates the radii given on
the spine's edges as one cubic law, level at its ends (mklaw, Law_Interpol
through every point given). Along the rim the points are 84, 168, 84 at 0,
1725 and 3450 (the long edge) and 168, 84 at 3540 and 3630 (the short
one). Spaced that unevenly, the interpolation swings from 84 up to 247 at
1270 and down to -328 at 2900 along the long edge. The rim's walk stopped
at 2056, where the radius ran out (both contacts on the spine itself), and
the rounding failed; with the notch on the seam's other side it built an
invalid solid with edge tolerances of 1000.

Where the law falls below half the smallest radius given within the spine
(towards no radius at all: the threshold port patch
[3425](square-notch-variable-radius-3425.md) uses past the spine's ends),
the radii are now interpolated so that each span runs monotonically from
one radius given to the next: a cubic per span, the slope zero at a point
between a rise and a fall and at the ends (as OCCT's law is level at its
ends), elsewhere the weighted harmonic mean of its spans' slopes (Fritsch
and Butland), C1. Along the rim that is 84 to 168 and back on each edge.
Not for a law the user gives down to no radius or to a hundredth of its
largest radius, nor over a closed spine; every law that stays above half
its smallest radius is OCCT's as before.

**The cut past the start.** With the law sound, the loops build. The rim
alone with the notch after the seam still failed: its walk past the
spine's start (along the guide's straight extension) ran on to -450, where
the top's contact reached the rim on the far side of the body (3383's
situation), and ChFi3d_CutSingularExtension kept all of it. Its contacts
run twice as fast as at the end from -332 on (2.19 against 0.99); the cut
keeps the point before that one, -241.5, only when it lies more than twice
the section's width (119) past the end on both contacts
(ChFi3d_KeepsWellPastEnd), and it lay just short of that. In 3383's case
the samples fell at -322 and -280, and the line was cut. Now, where the
point before is too close, the line is cut at the first faster point
itself when it still runs less than four times as fast as at the end (a
regular section, the bound ChFi3d_RegularUpToArc uses) and lies well past
the end; 3383's reset then takes the blend's point off the far rim. With
the notch before the seam the rim alone needed the law only.

Of the lab's shared set (139 cases, on dev's chain with 3383) only the
case of this ticket differs. OCCT's blend and chamfer groups: no difference
(754 cases: 670 the same, 37 failing in both, 47 skipped).

## Not solved

- The rim alone keeps edges of a tolerance of 1.05 where the notch's wall
  cuts the rounding, as a constant radius does (1.03), and as 3383's rim
  alone (1.05); the loops with the notch's edge have none.

## Reports and tests

- `geometry.port.3574`
  (`geometry/tests/port/p3574-variable-rim-loop-with-seam-vertex.cpp`):
  the loop with the notch on either side of the seam, one valid solid
  within 0.01 each, taking the lab's volume within 1e-3; the rim alone
  both ways; the constant loop.
- OCCT lab case `3574-variable-rim-loop-with-seam-vertex`.
- [opencascade-patch-tests.md](opencascade-patch-tests.md#3574).
