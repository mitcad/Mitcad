// SPDX-License-Identifier: MIT
#pragma once

// Asymmetric and curvature continuous (G2) fillets (P6): a chamfer whose
// bevels are replaced by blend surfaces. OCCT's fillets have circular
// cross-sections only; its chamfers give the contact lines on the faces,
// the ends and the topology, so only the bevels' surfaces change.
// Internal to the geometry library.

#include <map>
#include <string>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// What a bevel's cross-sections become: a conic tangent to the faces (the
// affine image of the circular arc inscribed in their angle; with a
// `weight` other than 1 its middle weight times the weight, mitcad#4862,
// fuller towards the corner above 1), or with `curvature` a quintic that
// also continues the faces' curvature, its shape set by the tangency
// weight (0.1 to 2). With `two_span` (G2 only, mitcad#3878) the curve is
// instead two quartic spans, the shape of the curvature continuous
// roundings stored in `.f3d` designs.
struct BlendSection {
  bool curvature = false;
  double weight = 1.0;
  bool two_span = false;
};

// The bevel faces of `chamfered` (a chamfer of `body` whose bevels are
// named <feature>:fillet(<edge>), edges of `body`) replaced by surfaces
// through cross-sections of the kind `sections` gives for each bevelled
// edge, in planes across the edge, between the chamfer's contact lines.
// Where a chain of bevels ends, the face it ends on must be planar: the
// cross-section there lies in it, and that face takes the curve instead of
// the bevel's straight end. Bevels around a closed chain of edges join
// each other; a bevel around one closed edge closes on itself. Along a
// circle between faces of revolution about its axis (ends in planes
// through it), the surface is the cross-section turned about the axis;
// elsewhere a Gordon surface through cross-sections along the edge.
ShapePtr blend_bevels(const std::string& feature, const Shape& body, const Shape& chamfered,
                      const std::map<std::string, BlendSection>& sections);

// Weighted tangent roundings that meet one another (mitcad#4894): the
// rolling ball blends of `rolled` (a fillet of `body` whose blend faces are
// named <feature>:fillet(<edge>), edges of `body`) given the conic
// cross-sections of `sections` (tangent, `curvature` false), whose contact
// lines are the rolling ball's. Each blend's surface is the Gordon surface
// through conics across the rolling ball's walk (its contact lines the
// walk's, an end from one contact line to the other in the plane of the
// planar face it ends on); where blends meet one another or a face across
// their walk, those edges are the surfaces' intersections and the points
// off the contact lines where three faces meet are those of their
// surfaces: the rolling ball result re-cut. For blends that meet one another past
// what a chamfer's bevels can take (three roundings meeting past a consumed
// tip, port patch 4821). A blend's contact line may lie on a face other
// than its edge's own two (the ball rolled off a narrow face beside the
// edge onto a face further on, rolled_past.hpp), and a blend around a
// closed edge closes on its seam (mitcad#5074); the ball must touch both
// faces tangentially (not rest on an edge). `others`, where given, is the
// cross-section of the blends of edges `sections` does not name (edges a
// tangent chain brought in).
// With `over_walk` a blend whose both ends are conics takes its surface over
// the walk's own degree and knots, degree 2 across, where that comes within
// a tenth of the fit of the conics (mitcad#6082: the valleys of tubes, whose
// Gordon surfaces of 7 x 699 poles made every boolean on them slow); else
// the Gordon surface, as without it.
ShapePtr reweight_blends(const std::string& feature, const Shape& body, const Shape& rolled,
                         const std::map<std::string, BlendSection>& sections, const BlendSection* others = nullptr,
                         bool over_walk = false);

} // namespace mitcad::geometry::detail
