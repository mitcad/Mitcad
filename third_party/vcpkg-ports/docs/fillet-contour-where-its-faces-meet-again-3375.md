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

## 3375: the end cut by the face at the end and run along the arc

### 3375-chfi3d-blend-end-cut-by-the-face-beyond-its-contact-edge

At radius 2 the second rounding's end at each tip is a vertex of three
faces: the fin's side and the end face (which the rounding rolls on) and
the nut's cylinder (the face at the end). The contact on the side ends on
the side's edge with the cylinder through that vertex. The contact on the
end face ends on the end face's edge with the concave rounding (the arc
below), which runs to the vertex of four faces (the end face, the
cylinder, the concave rounding, the rim's torus). The end face meets the
cylinder along an edge from the end vertex to that vertex, tangentially.
`PerformOneCorner` handed the end to `PerformIntersectionAtEnd`, which went
on to `PerformMoreThreeCorner` because that edge is tangent. Its filled
plate gave an open, unorientable shell.

Measured in the OCCT lab on the test body: near the vertex of four faces
the end face, the concave rounding and the cylinder are tangent to each
other. The arc lies within 2.3 µm of the blend's surface, prolonged, from
the second contact (0.179 mm from the vertex) to the point P where the
blend's cut by the cylinder reaches it (0.095 mm from the vertex). From P
to the vertex it lies within 2.3 µm of the cylinder. The file's end has
that corner point 0.104 mm from the vertex, its edge from there to the
vertex between the concave rounding and the cylinder.

`ChFi3d_EndAlongTangentArc` (`ChFi3d_Builder_C1.cxx`), tried in
`PerformOneCorner` after `ChFi3d_EndOnFacesBeyond` (2713) and before
`PerformIntersectionAtEnd`:

- **The configuration.** A rounding (a chamfer's end is left as it
  was: OCCT's chamfer sequence cases broke where it was taken). Three
  faces at the end vertex Vtx: Fa and Fb,
  which the rounding rolls on, and Fv. The contact on Fa ends on the arc Aa
  between Fa and Fv through Vtx. The contact on Fb ends on an arc Ab
  between Fb and a face W that is not at Vtx. Ab runs to a vertex U of Fv,
  and an edge Et of Fb and Fv joins Vtx and U.
- **P.** Along Ab from the contact to U, the point where its distances to
  the blend's surface and to Fv's are alike, each at most 0.005 (the
  sampling refined three times). From the contact to P, Ab lies within that
  of the blend; from P to U within that of Fv. Else the end is not of this
  kind.
- **The blend's surface** is a copy grown on every side
  (`GeomLib::ExtendSurfByLength`, which keeps the parameters of the part it
  grows from): the cut runs past the end section, and Ab past the side of
  the contact on it. The grown copy replaces the blend's surface.
- **The cut** by Fv's surface runs from the contact on Aa to P
  (`ChFi3d_ComputeCurves`). The blend's end from P to the contact on Ab,
  and Fv's new edge with W from P to U, are pieces of Ab's curve with Ab's
  2d curve on W. Their 2d curves on the grown blend and on Fv are their
  points projected and interpolated at the curve's own parameters
  (`GeomProjLib` gave none for a curve a few micrometres off the surface).
- **Orientations** (faces taken FORWARD): in Fv's wire the cut goes on
  from Aa at the contact, the way Aa ran towards Vtx, and the new edge to
  U follows it. In W's wire the pieces run the way Ab does. On the blend
  each piece is the other way round from its face's, as in 2713.
- **What goes.** Et, cut at its vertices; Ab from U (its pieces above
  replace it there). Fv grows up to the cut and to Ab from P to U, over a
  strip of Fa and of Fb a few micrometres thick.
- **The contacts' tolerances.** The walk left the contact on Aa with a
  tolerance of 0.947 although its point lies on its arc, its face and the
  blend within 1e-7. `ChFiDS_CommonPoint::SetTolerance` only raises a
  tolerance, so the point is made again with what it needs: twice its
  largest distance, at least the 3d tolerance.

With `MITCAD_TRACE_FILLET_WALK` set it prints P, the arc's distances, the
orientations and the contacts. Where the corner is not of this kind, or a
point or the cut is not found, the data structure is left as it was and
`PerformIntersectionAtEnd` runs as before.

On the test body the fin's side is now rounded with 2 as one contour of
five edges, valid: 12 faces, 0.11556 mm³ taken away, tolerances at most
0.0076 (P at the second tip). The tip pieces have 0.356 and 0.358 mm² (the
file's 0.359), and the end faces' rests 0.046 and 0.047 mm² (the file's
0.045). On the replay's state before the copies' rounding, the same two
steps (the concave edge first, then the edge it leaves along the side)
build valid at each copy where the nut's cylinder rises above the fin's
top. There the top adds 0.609 mm³, where the outer top edge rounded alone
(the replay's rounding today) takes 0.782 mm³ away. The difference, 1.391
mm³ a copy, is the file's gap of 1.40 mm³ a copy (mitcad#5412, the import's
notes).

### The guide eased where the contacts' curves loop

The port test builds the body from cylinders placed where they belong; the
lab case moves them there (`ttranslate`, `trotate`). On the test's body the
same ends were built, but the end face's wire at the second tip crossed
itself: the contact's curve on the end face, from the walk's piece before
the end, looped over itself 4 µm across near the spine's vertex where the
edges turn (0.01 rad, mirrored near the other tip). The walk's own contacts
run on there; the approximation's sections between them run back and on
again.

The cause is the guide. The walk takes the ball whose contacts' mid-point M
lies in the guide's normal plane. Where the guide bends towards M faster
than 1 / |M − G| (G its point), k (M − G)·n > 1, the normal planes turn
faster than the ball moves and the sections run back as the guide's
parameter grows (as in `ChFi3d_UnfoldGuide`). Beyond the vertex the edge
bends up with a curvature of 14 (54 where the guide's knot at the vertex
was taken out), and M lies 0.097 from it: k (M − G)·n reached 2.8 and 4.0.
The walk stepped over those 0.03 mm; the approximated surface folds there.

- `ChFi3d_NoteGuideFolds` (`ChFi3d_Builder_2.cxx`), after a constant
  rounding's stripe along an open spine is built
  (`ChFi3d_Builder::Compute`): where the contacts' curves on the faces of a
  walked piece cross themselves, it notes the stretch and the contacts'
  mid-points about it (ten times its width and a tenth of the radius on
  each side, within the piece).
- The stripe is then computed again. `ChFi3d_EaseGuideAtFolds`, after the
  guide is built (`PerformSetOfKPart`), replaces the stretch where
  k (M − G)·n exceeds 0.5, with as little around it as needed, by the
  quintic matching the guide's point and first two derivatives at both
  ends, its parameters kept. It is taken only where its own k (M − G)·n
  stays below 0.5 and it stays within a twentieth of M's distance from the
  guide (a thousandth at least). The blend is the same rolling ball: the
  guide only says which ball each section is.
- The second computation is kept only where it builds and no curve loops;
  otherwise the stripe is computed as before.

On the test's body the guide is eased from w 0.711 to 0.867 and from 5.426
to 5.573, 3.4 and 3.1 µm off its course, k (M − G)·n then at most 0.48 and
0.49. Radius 2 is valid: 12 faces, 0.11556 mm³ taken away, tolerances at
most 0.0082. The lab case, the replay's copies and radii 1.25 and 1.5 are
as they were.

## Reports and tests

- Port test
  `geometry/tests/port/p3375-fin-side-rounded-tip-to-tip-after-concave-top.cpp`
  (ctest `geometry.port.3375`), OCCT alone: the body above built from
  primitives, the concave rounding with 2, then the side's edge with 1.25
  and 1.5 as MitCad rounds (`StopChainsAtTurns`): a contour of 5 edges,
  valid, 0.05344 and 0.07224 mm³ taken away. Without the patch the contour
  holds 3 edges and the corner fails. With 2 (the second patch, its guide
  eased): valid, 12 faces, 0.11556 mm³ taken away, tolerances below 0.01;
  without the easing the end face's wire crossed itself on this body (the
  bundle check of mitcad#3375's first round of that patch). (Not 1: on this
  body its end's corner on the nut's cylinder leaves that face's wire
  crossing itself, valid on the lab case's body; the usual corner of one
  face at the end, not changed by the patches.)
- OCCT lab case `3375-fin-convex-after-concave`: the same body; before
  the patch radius 1, 1.25, 1.5 and 2 give no result, with it 1, 1.25 and
  1.5 are valid (0.03673, 0.05344 and 0.07224 mm³ taken away) and 2 is
  built but not valid; with the second patch too, 2 is valid (0.11556 mm³
  taken away, 12 faces).
