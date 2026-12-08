<!-- SPDX-License-Identifier: MIT -->
# A variable rounding of a rim over a notch shallower than the ball (3383)

mitcad#3383, the stress corpus' two items of "a variable fillet before a
cut" (follow-up of mitcad#3157, whose words for the later cut's refusal
named the edge this rounding left far off its faces). Follows
[2970](fillet-rounding-over-a-notch-2970.md) (a rounding of a loop that a
narrow notch breaks). Back to the [port's README](../README.md).

## Overview

- **3383** keeps a variable rounding's end off an edge its contact
  reached only on the part of the walk past the spine's end that is then
  cut away: the blend's point there is reset with the line's extremity, so
  that the contact's curve on the face starts at the line's end, not at an
  edge on the far side of the body.

## The case

A cylinder 1200 across and 2400 tall, a notch (a cylinder of 70 from
z = 1800 up through the top) centred on the top's rim, and the top's loop
rounded with a variable radius, 84 at each edge's ends and 168 at its
middle (MitCad gives a set's law to each contour of a chain that turns:
the rim, one edge from one of the notch's vertices round to the other, and
the notch's edge on the top are two contours). In the stress items the
notch's corner lies 0.04 before the side's seam line; the seam plays no
part (the notch turned 0.6, 6 or 30 mm away from it failed the same way).

At 84 the ball touches the top 516 from the axis, and the notch reaches in
to 530 only: the rim's contact on the top passes under the notch, only its
contact on the side meets the notch's wall (as on 2970's ring).

| body (DRAW: mkevol, updatevol, buildevol) | before | with the patch |
|---|---|---|
| the loop, 84 to 168 (both items, the notch away from the seam) | invalid (a wire crossing itself, the shell unorientable), 6 faces, edge tolerances 1744, 1.72e8 taken | one valid solid, 7 faces, tolerances within 8e-4, 14010370.8 taken |
| the rim alone, 84 to 168 | fails | one valid solid, 13284541.8 taken (edge tolerances 1.05, as the constant rim's 1.03) |
| the loop, a constant 84 | valid, 5618685.8 taken | the same |
| the notch's edge alone, 84 to 168 | valid | the same |

MitCad built the loop's rounding with edges of a tolerance of 1203 and
refused the hole cut after it ("a step before this one left an edge of the
body far off its faces", mitcad#3157's words).

## 3383-chfi3d-contact-on-an-edge-past-a-cut-away-extension-no-longer-on-it

Traced with the walk's trace (MITCAD_TRACE_FILLET_WALK, 2141) and prints
in the lab: the rim's walk itself is sound, 35 points from 0 to 3629.8
along the spine, both ends with the side's contact on the notch's wall
(the vertical edge) and the top's contact inside the top.

ComputeData then walks the blend on past each end, the side's contact
unclassified, until the top's contact reaches an edge of its face too. With
a variable radius that walk follows the guide's straight extension
(ChFi3d_PerformElSpine), and the ball in the guide's normal plane swings
round the cylinder: the top's contact reached the rim only on the far side
of the body, at w = -448.5 (the point (-2.7, -600, 2400), about 270 degrees
round the axis), and ChFi3d_FilCommonPoint put the blend's point on the top
on the rim there. ChFi3d_CutSingularExtension then cut the line back to
w = -279.7, where its contacts start to run twice as fast along the guide
as at the end, and UpdateLine put the line's extremity back at its new end
(2970); the blend's point stayed on the far rim, flagged as on an arc, and
so did its side's flags (on an arc, a face at the end). StoreData took the
contact's end from it (CompParam): the curve on the top ran from the far
rim, 1.7 m off the blend's surface, and the corners at the notch built on
it.

After the cuts, a blend's point on an arc whose parameter on the guide
lies past the line's new end (by more than the guide's tolerance) is now
reset, and its side is no longer taken as ending on an arc, at a face at
the end or at an obstacle. The end is then the incomplete prolongation it
is (one contact on an arc), cut back to that arc as OCCT does, and the
notch's wall cuts the blend at its corner. A point on an arc within the
line is left as it is, and so is every end the cuts do not touch.

Of the lab's shared set (136 cases) four others change: the square notch's
chamfers on MitCad's outline (cases 3428-square-notch-chamfer-on-mitcad-outline
and 3482-square-notch-chamfer-volumes-on-mitcad-outline) across 100, 110 and
128 failed and are one valid solid each; the cylinders whose rim is rounded
with a variable radius beside the seam (case
3484-variable-rim-beside-cylinder-seam, the notch 1e-5 over or clear of the
seam) were inside-out solids and are valid, taking 2.37 times what the
constant radius takes, as the law r to 2r does; and two volumes change by
5e-5 or less (the 3484 rims with the notch away, the spline outline of
3425's case), valid both ways. OCCT's blend and chamfer groups: no
difference (754 cases).

## Not solved

- With the cylinder's seam vertex on the rim (the notch turned 0.3 rad
  away, the rim two edges), the variable loop still failed (it failed
  before too): solved by
  [3574](variable-rim-loop-with-seam-vertex-3574.md) (the radius law
  interpolated through each edge's radii swung down to no radius).
- The rim alone keeps edges of a tolerance of 1.05 where the notch's wall
  cuts the rounding, as a constant radius does (1.03, before the patch
  too); the loop with the notch's edge has none.

## Reports and tests

- `geometry.port.3383`
  (`geometry/tests/port/p3383-variable-rim-rounding-past-a-shallow-notch.cpp`):
  the loop for both items and the notch 30 mm from the seam, one valid
  solid within 0.01 each, taking the lab's volume within 1e-3; the rim
  alone; the constant loop.
- `cli.fillet_variable_rim_over_shallow_notch` and
  `cli.fillet_variable_rim_over_shallow_notch_turned`
  (`tools/cli/ctests/fillet-variable-rim-over-shallow-notch.cmake`): the two
  items with MitCad's commands, the rounding ok with the volume and a valid
  body, the holes after it ok, the turned body's volume kept.
- [opencascade-patch-tests.md](opencascade-patch-tests.md#3383).
