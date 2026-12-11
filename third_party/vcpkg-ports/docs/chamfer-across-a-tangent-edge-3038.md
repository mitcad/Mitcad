<!-- SPDX-License-Identifier: MIT -->
# Chamfers across a tangent edge, and a chamfer's sections on a wide rim (3038)

mitcad#3038, follow-up of mitcad#2970. Back to the
[port's README](../README.md).

## Overview

- **3038** (1) lets a chamfer bevel an edge whose two faces meet
  tangentially (the edge between a rounding and the face it runs into),
  opt-in through `BRepFilletAPI_MakeChamfer::SetTangentEdges`; and (2)
  solves a chamfer's sections in the approximation from the contacts the
  walked tangents give, where the straight line between two points of the
  walk lies nearer the distance equation's second solution than the
  chamfer's own contact.
- **3038b** puts the first section's guess of such a chamfer on each face:
  across a tangent edge the sign that oriented it was rounding noise, and a
  sphere cap's rim rounded with the exact torus (since 4174) was guessed
  outward on the flat and not chamfered (0.87.0's Windows release gate).

## 3038-chfi3d-rounds-and-chamfers-left-by-2970

### A chamfer across a tangent edge

The case: a cylinder of 1.5 by 4 with its top rim rounded 0.15, the edge
between the top and the rounding chamfered 0.3 across the top and 0.15
down the rounding; the same on a cone frustum, and on a sphere of 1200
cut at z = 720 and rounded 96, chamfered 192 across the flat and 60 down
the rounding, or 96 down, which reaches past the rounding (89.5 of chord)
onto the sphere. A bevel exists in each: it joins the point on either face
at its distance from the edge. OCCT took no such edge: `PerformElement`
leaves out an edge whose faces are tangent, and with no contour the build
throws "There are no suitable edges for chamfer or fillet".

With `SetTangentEdges(true)` (`ChFi3d_Builder`, through the chamfer API;
off by default, so OCCT's chamfers and fillets are as before):

1. `PerformElement` takes the edge.
2. `FaceTangency` lets a contour of such edges go on into the next such
   edge as into a sharp one; a single closed edge (the rim's circle) is
   then a closed contour, not one whose two ends meet at its vertex in a
   corner (which failed).
3. `ChFi3d::ConcaveSide`, given `theAcrossTangency` (the builder passes
   its option at its five calls), judges the side the material lies on
   by how the faces bend away from their common tangent plane: points
   inside each face a little way from the edge, the way doubled from
   1e-4 until their normals part by a thousandth of a radian, are taken
   as where a face turns back below (the chord between them against
   each normal). The old way there, the derivatives plus the second
   derivatives, depends on the surfaces' parameters: on the sphere's
   rounding (a B-spline in millimetres) it turned the chamfer to the
   wrong side, and the result kept the top and the rounding whole, an
   invalid shell.

The walk itself needed nothing: the chamfer's distance equations
(BlendFunc_Corde, a circle about the guide's point in its normal plane
against each face's section) hold across a tangent edge as across a
sharp one, and past a rounding narrower than the distance the walk ends
on the face beyond.

### A chamfer's sections on a wide rim

The case: the upper half of a torus of 500 by 0.5 about z, its flat face's
inner rim (radius 499.5) chamfered 0.1 across the face and 0.05 down the
tube: "PerformSurf : Fail of approximation!" (the outer rim built). The
walk took steps of about 22 (only the face's boundary, port patch 2970's
step test, held them back; the deflection allowed far more). The
approximation's section search (`BRepBlend_AppFuncRoot::SearchPoint`)
starts each section on the straight line between the walk's two points
about it, 0.12 inside the arc there; on the flat face the chamfer's
contact at 0.1 from the guide and the second solution at -0.1 (in the
hole) lie 0.2 apart, so the start lay nearer the second one and the
solver took it. The approximation through those sections reached 0.15,
and the surface's orientation test (its normals against that tolerance)
found none. Port patch 1870 (since mitcad#2161) solved such a section again from the cubic
Hermite contact for a surface/restriction blend only; it now does so for
a chamfer between two surfaces too, contact by contact (both solved again
from their Hermite contacts wherever the solution lies off them by more
than ten times the solver's tolerance; the new one kept where no contact
lies farther from its Hermite contact and one lies nearer). Roundings are
searched as before (the lab's shared set changed in a few roundings'
volumes by up to 1e-5 when they were included).

### Results

In the OCCT lab (case 3038-torus-rim-and-tangent-edge-chamfers): every
chamfer is one valid solid taking away the exact section's volume swept
round z: torus inner rim 7.902219 (exact 7.902284), outer 7.917094
(7.917031), both 15.819; cylinder 0.109590 (0.1095902), 0.1 equal
0.019171 (0.0191713); cone 0.033508 (0.0335074); sphere on the rounding
10932706 (10932693), past it 30113464 (30113447). `chamf` (without the
option) still takes no tangent edge. Before, the inner rim and every
tangent edge failed.

## 3038b-chfi3d-tangent-edge-chamfer-start-into-each-face

ChFi3d_ChBuilder::PerformFirstSection guesses the first section a
distance along TgF on the first face and along TgL on the second, oriented
by the sign of (TgF ^ guide) . TgL. Across a tangent edge TgF and TgL are
parallel and the sign is noise (1e-14 either way). With port patch 4174
the sphere cap's rounded rim of geometry.port.3038 is the exact torus; in
the Windows build of 0.87.0-rc1 the sign came out +3.5e-14 for it (the
cylinder's and the cone's rims -6e-17), the guess on the flat went 192
outward past the face, every start failed and both sphere chamfers were
not done. Now, for a builder taking tangent edges with the two directions
parallel within 1e-9, each is turned so that a step of a hundredth of its
distance from the guide's point projects inside its own face, for the
three kinds of chamfer (the distance and angle one with its second leg the
first's). In the Windows VM the two sphere chamfers then take 10932693.02
(exact 10932692.97) and 30113447.24 (30113447.03); the other cases are
unchanged.
