<!-- SPDX-License-Identifier: MIT -->
# The draft's vertex placement on parallel and closed curves (3080)

mitcad#3080. Back to the [port's README](../README.md).

## Overview

- **3080** keeps `BRepOffsetAPI_DraftAngle` from crashing where a vertex's
  new place lies on a curve that keeps one distance to the face it must
  meet (the draft is then not done, as where the two do not intersect),
  and places a vertex at the closing point of a closed, not periodic new
  curve (the section of a free-form side drafted with patch 2971 by a
  plane) at that point, where it left the edge from there off its curve.
- **3843** (mitcad#3843) places a vertex at the end of an edge between two
  tangent faces where that edge meets the third face also on a body whose
  regularities nobody encoded (the faces' continuity read from the faces
  where the edge codes none), where it cut the drafted face's new curve
  with one of the tangent faces, which that curve only grazes.

## 3080-draft-vertex-placement-on-parallel-and-closed-curves

`Draft_Modification::Perform` gives each vertex of the drafted faces its new
place where an edge's new curve meets a face's new surface (`Choose` picks
the pair). Where they do not intersect it took the nearest points of the
two from `Extrema_ExtCS`. A curve that keeps one distance to the surface (a
circle about the axis of a cylinder or a cone, a line along a plane) has no
nearest points: `Extrema_ExtCS::IsParallel()` holds, `NbExt()` is 1 (the
distance) and `Points(1)` read an empty sequence, a SIGSEGV at address 0x10.
That case, and any where no extremum is nearer than `RealLast()`, now sets
`Draft_VertexRecomputation` on the vertex.

The new curve of an edge between a drafted free-form side and a plane is
their intersection (`GeomInt_IntSS`): a closed B-spline that is not
periodic, starting at the side's seam. `Draft_Modification::NewParameter`
(and the check at the end of `Perform`) took the first vertex of an edge
for the closing point only where its parameter lay within
`Precision::PConfusion()` (1e-9) of the curve's last one, and otherwise put
the other vertex at the last parameter, or added a whole turn past it. The
seam vertex's parameter, projected onto the curve, came out 7e-8 short
(8e-7 mm in space, within its tolerance of 5e-5): the edge from the seam to
the next vertex on the top edge was given the range from there to the
curve's end, the edge left its curve (`BRepCheck_InvalidPointOnCurve`) and
the side's wire did not close. Now a vertex whose point lies within its
tolerance of the closing point is the closing point (the curve's start),
and a whole turn is added only on a periodic curve; on any other curve the
edge is reported as not recomputed instead of leaving its curve.

The cases (the stress corpus's draft items, mitcad#3080):

- a cone frustum (radius 25 at z = 0, 10 at z = 50) with a boss of radius
  1.2, 2.4 high, on its top, its side 1e-5 past the top rim, the cone's
  side drafted 3 degrees about z = 0: crashed; now not done ("Impossible
  vertex recomputation"). MitCad then takes the boss away, drafts the cone
  and joins the boss again (`geometry/src/draft_cutouts.cpp`,
  `draft_past_features`). Sixteen stress items crashed so.
- a closed spline through eight points extruded 2 up, with a blind hole of
  radius 0.145, 1 deep, cutting its side beside the spline's closing
  point; the hole taken away with `BRepAlgoAPI_Defeaturing` (which leaves
  a vertex on the top edge where the hole met it, 0.04 from the seam) and
  the side drafted 3 degrees inward: invalid before, now valid, 17.7315
  mm3 (the extrusion made without the hole drafts to 17.7323).

## 3843-draft-vertex-at-a-tangent-edge-not-encoded

`Choose` (in `Draft_Modification_1.cxx`) picks, for each vertex of the
drafted faces, the edge whose new curve is cut with a face's new surface.
It takes first an edge whose two faces meet smoothly (G1 or better): that
edge's curve crosses the third face's surface squarely. It read the faces'
continuity only from the edge's coded regularity (`BRep_Tool::Continuity`),
which is C0 where nobody coded it: an extrusion codes the edges it sweeps
from a profile's tangent vertices, but an edge a boolean makes between
tangent faces carries none, and MitCad's booleans and draft do not run
`BRepLib::EncodeRegularity` (only lofts and drawings do). Then it took the first edge at the vertex,
always one of the drafted face's own (they are collected first), and cut
that edge's new curve with the other tangent face, which the curve only
grazes; the vertex came out off its edges.

Now `Choose` takes the continuity of two faces along an edge, where the
edge codes none above C0, from the faces themselves
(`BRepLib::ContinuityOfFaces`, with the angular tolerance 1e-10 that
`EncodeRegularity` codes it with), in both its loops (the first edge
between tangent faces, and the edge across them). A seam keeps its coded
regularity. On an encoded body nothing changes.

The case (mitcad#3843, a reported knob's tooth): a tooth on a plate with a
flat bottom, two sides at 30 degrees and a top arc of radius 1 tangent to
both, its end face drafted 45 degrees about the plate's top, pulled up. The
drafted plane's ellipse on the arc's cylinder was cut with a side's plane,
tangent to that cylinder; they do not intersect, and the nearest points
(`Extrema_ExtCS`) put the corner vertex 6.5e-6 (in the knob) to 1.1e-5 (in
the test's tooth) off the straight edge between the arc and the side
(`BRepCheck_InvalidPointOnCurve`); the end face's wire crossed itself
(`BRepCheck_SelfIntersectingWire`). How far off, and so whether the draft
was valid, depended on the tooth's place (the knob's tooth at its own size
drafted valid on Linux); with the regularities encoded first it always
drafted valid. The knob's `shaft_diameter` raised to 6.5 or 7.08 mm moved
the tooth, and its end face's draft (Draft1) failed. The test's tooth is
made as MitCad makes such a body, with booleans (a trapezoid's extrusion
fused with the plate and the arc's cylinder): the whole profile extruded
in one would code the edges itself and not show it. On Windows Draft2 failed
with the file's own sizes with the same words (an invalid shape, a vertex
off its edge), probably the same placement; not checked there.
