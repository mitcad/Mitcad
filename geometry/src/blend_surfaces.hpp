// SPDX-License-Identifier: MIT
// Blend surfaces of imported bodies stored without their approximation
// (mitcad#621), made with OCCT's own blend machinery.
#pragma once

#include <functional>
#include <vector>

#include <Geom2d_Curve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>

namespace mitcad::brep {

// What a rolling ball touches on one side: a surface, or a curve (an edge).
// Exactly one of the two is set.
struct BlendSupport {
  Handle(Geom_Surface) surface;
  Handle(Geom_Curve) curve;
};

// The surface a ball of `radius` sweeps while its centre runs along `spine`
// from parameter v0 to v1 touching both supports, at least over [n0, n1]
// (where the ball may leave a support in the rest). OCCT walks the ball along
// the spine (BRepBlend_Walking with BlendFunc_ConstRad between two surfaces,
// BRepBlend_SurfRstLineBuilder with the rolling ball of
// BRepBlend_SurfRstConstRad between a surface and a curve) and approximates
// the sections to a B-spline (BRepBlend_AppSurface). The sections are the
// minor arcs between the contacts; u runs across them in [0, 1] from the
// first support's contact to the second's, v is the spine's parameter. Over
// one whole period of a closed spine the surface is closed, periodic in v
// (mitcad#622). Throws std::runtime_error saying why it cannot.
Handle(Geom_Surface) rolling_ball_surface(const BlendSupport& first, const BlendSupport& second,
                                          const Handle(Geom_Curve)& spine, double radius, double v0, double v1,
                                          double n0, double n1);

// A surface of rolling_ball_surface continued past its contacts along the
// ball (u below 0 and past 1, the same circle arcs; v as it was): a blend's
// surface as the support of another blend, whose ball may touch it a hair
// beyond the face's contact with its own support, where the two surfaces
// meet tangentially (mitcad#2929). The surface over [0, 1] is unchanged.
// Other surfaces are returned as they are.
Handle(Geom_Surface) continued_past_contacts(const Handle(Geom_Surface)& surface);

// How far (mm) a surface approximating sections lies from them: the largest
// distance between section(v) and the surface's iso line at v, compared at
// the same parameter u, over the surface's v spans within [first, last]
// (each at its knots and a few points between them, so a span's middle is
// not missed). `section(v)` gives the section at v, null where there is
// none; infinite then. OCCT's own figure for a rational sweep
// (Approx_SweepApproximation::MaxErrorOnSurf) is only a bound, from the
// errors of the weighted poles and the weights over the smallest weight,
// which may be far above what the surface does (mitcad#2929: 0.012 mm for
// a blend whose surface lies within 1e-7 mm of its sections).
double distance_from_sections(const std::function<Handle(Geom_Curve)(double)>& section,
                              const Handle(Geom_BSplineSurface)& surface, double first, double last);

// B-spline surfaces joined end to end along v (each one's last row of
// poles the next one's first, each one's v range starting where the one
// before ends), C0 at the joints, their v degrees raised to the highest;
// their u structure must be the same (approximations of the sections of
// one blend). Throws std::runtime_error where it is not (mitcad#2929).
Handle(Geom_BSplineSurface) joined_along_v(const std::vector<Handle(Geom_BSplineSurface)>& parts);

// The surface along a curve in its parameter space, at the curve's
// parameter: the surface's iso curve where the parameter curve is one along
// the other parameter, else its approximation. Throws std::runtime_error.
Handle(Geom_Curve) curve_on_surface(const Handle(Geom_Surface)& surface, const Handle(Geom2d_Curve)& pcurve);

} // namespace mitcad::brep
