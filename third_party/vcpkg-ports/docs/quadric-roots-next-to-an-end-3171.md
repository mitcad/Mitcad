<!-- SPDX-License-Identifier: MIT -->
# A curve's crossings with a quadric next to the end of its range (3171)

mitcad#3171. Back to the [port's README](../README.md).

## Overview

- **3171** finds the two crossings of a curve with a plane, cylinder, cone
  or sphere that lie between an end of the curve's range and its next
  root-search sample. The draft of a spline side then places a notch's
  vertices beside the side's seam: it put them next to the seam instead,
  and the body was invalid.

## 3171-intcurvesurface-quadric-roots-next-to-an-end

`IntCurveSurface_QuadricCurveExactInterUtils::PerformIntersection` (the
exact intersection `IntCurveSurface_HInter` uses for a curve and a quadric)
samples the curve's distance to the quadric over each of the curve's C1
intervals (at least its degree for each knot span, port patch 0512) and
finds the roots with `math_FunctionAllRoots`. That looks between samples
for two roots hidden by an extremum (a minimum with f > 0, a maximum with
f < 0) only around an inner sample, never at the interval's first or last
one. Where both roots lie between an end and the next sample, neither was
found.

The new `EndPairRoots`, the same as port patch 2979's for
`IntStart_SearchOnBoundaries`' arcs, looks at each end of each interval
too: where the function goes towards zero from the end and away from it at
the next sample, the extremum between them is the root of the derivative
(`math_BracketedRoot` on it), and where the function changes sign there,
the root on each side of it is added, unless a root lies within
`Precision::PConfusion()` of it already. It runs only where
`math_FunctionAllRoots` found no null interval. (The same search inside
`math_FunctionRoots`, for every caller, broke ten of OCCT's 2D wire
offsets with extra vertices, patch 2979's notes; it stays with the
callers that need it.)

### The case

A plate 1 mm thick of a closed spline outline about 2100 mm long through
(500, 0), (379, 75.7), (0, 90), (-379, 75.7), (-500, 0), (-329, -65.7),
(0, -110), (329, -65.7) (the clamped cubic B-spline MitCad's sketch solver
makes of a closed fitted spline, port patch 2979's plate), so its side is
one face with a seam at (500, 0). A notch 0.48 across and 0.5 deep is
centred on the outline with its side 0.00001 to 0.36 mm clear of the
closing point, and the side is drafted 3 degrees about the bottom
(`BRepOffsetAPI_DraftAngle`).

`Draft_Modification::Perform` places the notch's far vertices (at the top
and at the notch's floor) where the side's new section (a closed B-spline
from the seam, port patch 2971's drafted surface cut by the plane) crosses
the notch's cylinder: `Choose` takes the section and the cylinder, and
`IntCurveSurface_HInter` gave no point. Both crossings lay before the
section's second sample (traced with the notch's side 0.0001 mm from the
seam and the side drafted outward: the crossings 0.006 and 0.47 mm along
the section from the seam). `Extrema_ExtCS` then put the vertex
at the section's nearest point to the cylinder, 0.0006 mm from the seam and
0.0056 mm off the cylinder; the notch's arc on the top shrank to 0.001 mm,
the top's outline edge started at the seam's end, and the side's wire
crossed itself (`BRepCheck_SelfIntersectingWire`, MitCad's "the draft
produced an invalid shape"). With a notch about 1 mm from the seam the
smallest sample lay inside the run and the inner-sample search found the
pair; that draft was valid before.

With the patch the drafts are valid, inward and outward, with the notch
0.00001, 0.0001, 0.36 and 1 mm clear of the seam, and on the plate
hollowed (walls 0.24); the notch's wall vertices lie on its cylinder.

The notch on the other side of the closing point (centre (499.97, -0.24))
with the side drafted inward stays refused ("Impossible edge
recomputation", MitCad's "the neighbouring faces cannot follow the drafted
faces"): the side's seam, tilted by the draft (0.0052 mm across per mm up,
as the outline's tangent there leans), runs 0.2374 mm from the notch's
axis at the notch's floor, inside its radius 0.24, so the seam would have
to end on the notch's floor. A draft that keeps the body's topology has no
answer there.

Tests: [opencascade-patch-tests.md, 3171](opencascade-patch-tests.md#3171).
