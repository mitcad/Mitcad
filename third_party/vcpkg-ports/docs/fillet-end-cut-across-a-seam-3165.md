<!-- SPDX-License-Identifier: MIT -->
# A rounding's end cut across a seam that runs a period up (3165)

mitcad#3165, the stress corpus' "fillet wider than the face" group (follow-up
of mitcad#3140). Back to the [port's README](../README.md).

## Overview

- **3165** takes the point where a rounding's end cut crosses the seam of
  the face at the end in the seam edge's own parameter range before it
  decides which part of the seam the rounding takes away. A seam whose edge
  runs a period up in its parameters (a sphere cut flat by a boolean) kept
  the wrong part, more than a period long: an invalid solid.

## The case

The stress corpus' twelve sphere items of the group: a sphere cut flat
(25 at z = 15, 2 at z = 1.2, 1200 at z = 720), a notch (a cylinder) centred
on the flat face's rim with its near side 1e-5 from the sphere's seam, and
the flat face's outer loop (the rim and the notch's edge on the flat face)
rounded, the radius smaller or larger than the notch's. Each came out as
an invalid shape ("the fillet would leave the body open" or "the geometry
kernel's result is not a closed solid").

Traced in the OCCT lab on the same bodies built in DRAW, the notch's edge,
the rim and both rounded apart (sphere of 25, notch of 2.4, rounded 2):

| notch from the seam | rim alone | notch's edge alone | both |
|---|---|---|---|
| 1e-5 (the corpus) | invalid | invalid | invalid |
| 1 | valid | invalid | invalid |
| 3, 6, 12, 40 | valid | valid | valid |

Away from the seam every rounding builds, so the corner itself is not at
fault; three faults near the seam, each hiding the next.

## 3165: the end cut's point on the seam

### 3165-chfi3d-end-cut-across-a-seam-running-a-period-up

The notch's edge rounded alone: the rounding's end at the notch's vertex is
cut by the sphere (the face at the end), and the cut runs from the wall's
contact across the sphere's seam to the flat face's contact 1 mm past it.
`ChFi3d_Builder::PerformOneCorner` splits the cut at the seam and limits
the seam's edge there, keeping the part away from the nearer of the seam's
two ends. After the flat cut the seam's edge runs on its circle from
-pi/2 + 2 pi (the pole) to 0.6435 + 2 pi (the rim); the cut's point on it
was found on the basis circle at 0.6307, a period below that range. The
nearer end was taken to be the pole, and the seam came out from 0.6307 to
6.9267 (from the cut over the top of the sphere round to the rim, more
than a period: `BRepCheck_InvalidRange`), the sphere's face unorientable,
the solid's volume 59669 instead of 58287. `ChFi3d_InSeamRange` now takes
the point in the seam edge's own range (the value a whole number of
periods away nearest the middle of that range) at the three places that
limit the seam this way (`PerformOneCorner` twice, `IntersectMoreCorner`);
a seam whose curve is not periodic (a cylinder's or a cone's line) is
untouched.

Result: the notch's edge rounded alone beside the seam is one valid solid
taking 7.88693 (sphere of 25, rounded 2) and 0.0081689 (sphere of 2,
rounded 0.22, wider than the notch), against 7.88672 and 0.0081686 with
the notch turned 0.3 rad away from the seam (the sphere is the same all
round; the approximated roundings differ by 1.4e-4 at most).

## Not solved: the rim's stripe split at the seam at its end

(Solved by patch 3304, [fillet-rim-beside-a-seam-3304.md](fillet-rim-beside-a-seam-3304.md):
the end piece and the one before it walked again as one face across the
seam, its contact split at the seam in the data structure.)

The rim's rounding (alone, and with the notch's edge) is still invalid
beside the seam. Traced (sphere of 25, notch 1e-5 from the seam): the notch
takes the seam's top away, so the rim is one edge from one notch vertex
round to the other, and its end at the near vertex lies 0.0014 mm past
the seam's line. The walk along the rim stops where its contact on the
sphere crosses the seam (BRepBlend_Walking's arcs include the seam) and
goes on with a second piece (`SurfData`) from there to the end: the stripe
is split at a section 0.0014 mm past the spine's end. The end is cut by the
notch's wall, and the cut on the rounding dips 0.0057 mm back before that
section (the notch's circle comes nearest to the seam's line between the
rounding's two contacts), into the first piece: the end's face gets a
self-intersecting wire. With the notch 1 mm from the seam the rim alone
builds, but the corner of the rim's and the notch's roundings reaches 2 mm
back along the rim, again across the split 1 mm before the vertex, and the
corner's filling gives a face 100 mm across. Only beyond 3 mm does the
split lie outside every end construction.

What it would need: an end cut (and a corner) of a stripe across the
section where it is split at a seam of a face it rolls on, the cut split at
that section with a piece on each of the two blends (the end piece then
splitting into two faces where the cut dips past it), or a walk of the end
piece without the split whose contact on the sphere is split at the seam
when it goes into the data structure (as the end cut is on the face at the
end). `RolledEndToEndAcrossSeam` (patch 0341) walks a stripe again with the
face's seam moved half a period, but only where the part across the seam
is cut away at the ends; here the contact crosses the seam inside the kept
rounding, so the face would get a contact edge across its seam.

## Reports and tests

- `geometry.port.3165`
  (`geometry/tests/port/p3165-sphere-cap-notch-rounding-beside-the-seam.cpp`):
  both spheres, the notch's edge rounded beside the seam and with the notch
  turned 0.3 rad away, one valid solid each, the volumes within 5e-4 of
  each other.
- `cli.fillet_notch_beside_sphere_seam`: the same with MitCad's commands
  (sphere, box cut, cylinder cut, Fillet of the notch's edge), ok, with the
  volumes.
- OCCT lab case `3165-sphere-cap-notch-rounding-beside-the-seam`; the
  before/after proof is in
  [opencascade-patch-tests.md](opencascade-patch-tests.md#3165).
