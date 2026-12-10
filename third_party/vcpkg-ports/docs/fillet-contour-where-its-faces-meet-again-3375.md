<!-- SPDX-License-Identifier: MIT -->
# A contour through a vertex where its two faces meet again (3375)

mitcad#3375, the `.f3d` import's circular pattern of a rounded fin on a
nut. Back to the [port's README](../README.md).

## Overview

A fin 0.54 mm wide on a nut's cylinder of radius 25, the cylinder's top
edge rounded with 5 above it. The file rounds the fin top's inner
(concave) edge with 2 first: the ball, wider than the top, rolls on the
top's far edge and leaves an end face at each tip of the fin. Then it
rounds the convex edge that rounding leaves along the fin's side, from tip
to tip (the import's measurements:
[f3d-rounds-4.md](../../../core/import/docs/f3d-rounds-4.md), "The circular
pattern of the fin on the replay's body" and its later rounds).

The end face meets the fin's side along two edges, one along the top's old
edge and one rising to the tip. At the vertex between them only these two
edges meet, and the two faces come tangent there. The second rounding's
contour stopped at that vertex, where a stripe has no third face to end on:
the corner failed ("Failed to find edge").

## 3375: the contour runs on through such a vertex

### 3375-chfi3d-stripe-ending-where-its-two-faces-meet-again

- `ChFi3d_Builder::PerformElement` (`ChFi3d_Builder_1.cxx`) goes on at a
  vertex where the faces come tangent only when the edges continue each
  other within the angular tolerance (else the walk is to end in a point
  at the vertex), and with `StopChainsAtTurns` a turn of the tolerance
  stops the contour too. Here the edges turn by 0.01002 rad, the tolerance
  0.01 (at the mirrored vertex near the other tip by 0.00917, and the
  contour went on). Now, in both directions of the progression, where the
  edge and the next one are the only edges at their vertex and lie
  between the same two faces, both convex or both concave
  (`FacesMeetAgain`), the contour runs on into the next edge past both
  stops. The turn-back test still applies, and where the convexity changes
  at the vertex the contour stops as before: a loft's rim split where its
  faces come tangent, each piece's rounding vanishing in a point there (lab
  cases 2300-loft-rim and 2390-loft-rim-keep-deflections lost results
  without that condition).

With the patch the fin's side is rounded with 1 to 1.5 as one contour of
five edges from tip to tip, valid. On the file's own body its faces at
radius 2 are the file's (the convex rounding face within 0.05 µm of the
file's rounded copy), but the ends at the tips are not valid yet: the last
section's two contacts lie on edges of no common face, away from the
contour's end vertex (one on the side's edge with the nut's cylinder, one
on the end face's edge with the concave rounding, 0.178 mm from the
cylinder's face), and `PerformIntersectionAtEnd` cuts the blend with the
end face it touches. The end needs the blend prolonged and cut by the
nut's cylinder and by the concave rounding, which meet only at a vertex
of four faces (with the rim's rounding and the end face): a corner the
fillet code does not have (mitcad#3375). Measured against the file's end
(the import's notes, "Eighth round"), the cut by the concave rounding lies
inside that face, but the cut by the cylinder lies on its surface up to
0.19 mm outside its face, under a strip of the fin's side and the end face
at most 26 µm thick: the end takes that strip away and the cylinder's face
grows over it, a face extension none of the fillet's ends makes.

## Reports and tests

- Port test
  `geometry/tests/port/p3375-fin-side-rounded-tip-to-tip-after-concave-top.cpp`
  (ctest `geometry.port.3375`), OCCT alone: the body above built from
  primitives, the concave rounding with 2, then the side's edge with 1.25
  and 1.5 as MitCad rounds (`StopChainsAtTurns`): a contour of 5 edges,
  valid, 0.05344 and 0.07224 mm³ taken away. Without the patch the contour
  holds 3 edges and the corner fails. (Not 1: in the release build its
  end's corner on the nut's cylinder leaves that face's wire crossing
  itself, valid in the OCCT lab's build; the usual corner of one face at
  the end, not changed by the patch.)
- OCCT lab case `3375-fin-convex-after-concave`: the same body; before
  the patch radius 1, 1.25, 1.5 and 2 give no result, with it 1, 1.25 and
  1.5 are valid (0.03673, 0.05344 and 0.07224 mm³ taken away) and 2 is
  built but not valid.
