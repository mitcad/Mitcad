<!-- SPDX-License-Identifier: MIT -->
# The draft of an extruded free-form side, and Defeaturing that grows it (2971)

mitcad#2971. Back to the [port's README](../README.md).

## Overview

- **2971** lets `BRepOffsetAPI_DraftAngle` draft a face on a surface of
  linear extrusion along the pull direction (the side of an extruded
  spline), which it refused ("Impossible face recomputation": only planes,
  cylinders and cones were drafted), and lets `BRepAlgoAPI_Defeaturing`
  grow such a face to close the gap of a rounding removed beside it (it
  left the rounding: `BRepLib::ExtendFace` returned such a face as it was).

## 2971-draft-free-form-extruded-faces

The drafted surface (`DraftedExtrusion`, Draft_Modification_1.cxx) is made
as `NewCurve` turns a straight edge of a drafted face: each ruling of the
side turns about its point on the neutral plane, in the plane of the pull
direction D and the face's outer normal N there, until it makes the draft
angle a with D. The new surface is ruled, through the side's section by the
neutral plane (the basis curve's poles projected along D: exact) along
cos(a) D - sin(a) N. It is a B-spline surface, linear across, between two
rails beyond the face's extent along D (that extent once more on each
side): each rail is the section's offset in its plane (`Geom_OffsetCurve`),
moved along D, approximated within `Precision::Confusion()`
(`GeomConvert_ApproxCurve`, C2, degree 9 at most), the two made alike in
degree and knots. Its u is the basis curve's (a periodic basis taken as
not periodic: the surface is closed), its v the distance along the rulings
from the neutral plane, the way the extrusion runs, so the face keeps its
orientation. The extrusion must run along D and the neutral plane must be
square to D; otherwise the face is refused as before.

`NewCurve` gives a ruling of such a face (its seam, or an edge to a face
tangent to it) the face's normal from the old surface's derivatives (it
was left as the default direction for any surface but a cylinder or a
cone). `NewCurve2d` puts the seam's two curves on the new surface at its
first and last u, each on the side it lay on on the old surface, v the
distance along the line (`SeamOnDraftedExtrusion`, Draft_Modification.cxx):
a projection could put both on one side of the closed surface.

`BRepLib::ExtendFace` treats a surface of linear extrusion as the analytic
surfaces: the face's parameter bounds are enlarged within the surface's
own (the basis curve's range across, without end along the direction,
closed where the face goes all round). The general case, which extends
only bounded surfaces, returned it as it was, so Defeaturing could not
close the gap of a rounding along an extruded spline's top edge.

## The case

The bracelet of the CAD acid tests (acid-2): a closed C2 cubic spline
through (60, 0), (42, 30), (0, 40), (-42, 30), (-60, 0), (-42, -28),
(0, -35), (42, -28), by chord length, extruded 25 up. Its side drafted 3
degrees about the bottom plane: outward 189 499 mm3, inward 179 149 mm3,
each level the outline offset by z tan 3 (a convex outline: area
A + or - L d + pi d^2), valid. With its top edge rounded with 3 and four
pins joined on the top, the rounding removed with Defeaturing, the side
drafted and the top edge rounded again with 3: each step valid (MitCad's
draft makes this, `geometry/src/draft_rounds.cpp`).

The drafted side's edges come from the kernel's intersection of the ruled
B-spline surface with the neighbouring planes; their tolerance grows to a
few 1e-5 mm (the bottom and top of the plain side) and about 2e-3 mm (the
top edge beside the removed rounding), from the curves on the surfaces
projected there.

## Tests

`geometry.port.2971` (OCCT alone: the plain side drafted both ways, valid,
of the volume above), `geometry.draft_free_form` (MitCad's draft of the
bracelet with its rounding and pins, and of a cone's side into holes).
