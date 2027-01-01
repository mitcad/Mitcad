// SPDX-License-Identifier: MIT
#include "blend_surfaces.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <functional>
#include <limits>
#include <new>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <Adaptor3d_CurveOnSurface.hxx>
#include <Adaptor3d_TopolTool.hxx>
#include <Approx_CurveOnSurface.hxx>
#include <BRepBlend_AppFunc.hxx>
#include <Approx_SweepFunction.hxx>
#include <BRepBlend_AppFuncRst.hxx>
#include <BRepBlend_AppSurface.hxx>
#include <BRepBlend_ConstRadInv.hxx>
#include <BRepBlend_Line.hxx>
#include <BRepBlend_SurfCurvConstRadInv.hxx>
#include <BRepBlend_SurfPointConstRadInv.hxx>
#include <BRepBlend_SurfRstConstRad.hxx>
#include <BRepBlend_SurfRstLineBuilder.hxx>
#include <BRepBlend_Walking.hxx>
#include <BSplCLib.hxx>
#include <BlendFunc_ConstRad.hxx>
#include <BlendFunc_ConstRadInv.hxx>
#include <Blend_Point.hxx>
#include <ChFiDS_ElSpine.hxx>
#include <GeomAPI.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom2dAPI_ProjectPointOnCurve.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Conic.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <ElSLib.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Standard_Failure.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <math_Vector.hxx>

namespace mitcad::brep {
namespace {

// Accuracy of the walked sections' contacts (mm).
constexpr double kWalkTolerance = 1e-6;
// The approximation's tolerances: 3D (mm), parameter space, angular.
constexpr double kApproxTolerance = 1e-5;
constexpr double kTolerance2d = 1e-7;
constexpr double kAngularTolerance = 1e-2;
// Largest error of the approximation the import accepts (mm, its geometric
// tolerance).
constexpr double kMaxApproxError = 0.01;
// How far (mm) the spine's start may be from the ball's centre there (its
// distance from a support from the radius). The files store the spine, the
// path of the centre, as an approximation (an offset intersection curve's
// B-spline), some starting a few micrometres off (mitcad#639: up to 0.008
// mm); the walk solves the true ball in each plane normal to the spine all
// the same, so only the surface's parametrization follows the spine. Like
// a stored approximation of the surface, it is taken within the import's
// tolerance, or a hundredth of the radius where that is more (a 10 mm
// ball's spine started 0.012 mm off in a part, mitcad#2929: the check tells
// whether the spine is this blend's, the walk then solves the true ball);
// farther off, the spine is not this blend's.
double spine_off_bound(double radius) { return std::max(kMaxApproxError, 0.01 * radius); }

std::string text(double v) {
  char buf[64];
  std::snprintf(buf, sizeof buf, "%.6g", v);
  return buf;
}

// Where a ball of the radius centred at c touches the surface: of the
// surface's points square to c (the feet of its perpendiculars), the one
// whose distance is nearest the radius, and the surface's parameters there.
// That is the nearest point but where another part of the surface passes
// nearer, which then is not this ball's support (a self-intersecting torus,
// read as its meridian circle spun: the ball rolls on the lemon, its other
// sheet passes 2.3 mm from the centre of a ball of 9.5 mm, mitcad#2929).
bool touching_on_surface(const Handle(Geom_Surface)& surface, const gp_Pnt& c, double radius, double& u, double& v,
                         gp_Pnt& at) {
  GeomAPI_ProjectPointOnSurf projection(c, surface);
  if (!projection.IsDone() || projection.NbPoints() == 0) {
    return false;
  }
  int best = 1;
  for (int i = 2; i <= projection.NbPoints(); ++i) {
    if (std::abs(projection.Distance(i) - radius) < std::abs(projection.Distance(best) - radius)) {
      best = i;
    }
  }
  projection.Parameters(best, u, v);
  at = surface->Value(u, v);
  return true;
}

// Whether p lies on the side of the surface's natural normal (du x dv) at
// (u, v).
bool on_normal_side(const Handle(Geom_Surface)& surface, double u, double v, const gp_Pnt& p) {
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  surface->D1(u, v, at, du, dv);
  return du.Crossed(dv).Dot(gp_Vec(at, p)) > 0.0;
}

// The surface for the walk, its parameters about (u, v): a periodic
// direction more than a period either side, so that the contact crossing
// the seam is not taken for leaving the surface's domain, nor the contact
// of a ball rolled once round (whose parameter there runs a period, give or
// take the rounding of a spine that is an approximation, mitcad#639).
Handle(GeomAdaptor_Surface) around(const Handle(Geom_Surface)& surface, double u, double v) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  surface->Bounds(u0, u1, v0, v1);
  if (surface->IsUPeriodic()) {
    u0 = u - 1.25 * surface->UPeriod();
    u1 = u + 1.25 * surface->UPeriod();
  }
  if (surface->IsVPeriodic()) {
    v0 = v - 1.25 * surface->VPeriod();
    v1 = v + 1.25 * surface->VPeriod();
  }
  return new GeomAdaptor_Surface(surface, u0, u1, v0, v1);
}

// The spine's guide: the ball's centre runs along it, the mid-point of its
// contacts in the plane normal to it.
Handle(ChFiDS_ElSpine) guide_of(const Handle(Geom_Curve)& spine, double v0, double v1) {
  Handle(ChFiDS_ElSpine) guide = new ChFiDS_ElSpine();
  guide->SetCurve(spine);
  guide->FirstParameter(v0);
  guide->LastParameter(v1);
  return guide;
}

// The parity of OCCT's choice that makes the sections the minor arcs from
// the contact a to the contact b about the centre c of the ball at the
// spine's parameter t: odd turns the section plane's normal (the spine's
// tangent) round, so the arc runs from a to b positively about it (OCCT
// takes the angle in ]-pi/2, 3pi/2] about the plane's normal; a negative
// one past a quarter turn becomes the major arc).
int parity(const Handle(Geom_Curve)& spine, double t, const gp_Pnt& c, const gp_Pnt& a, const gp_Pnt& b) {
  gp_Pnt at;
  gp_Vec tangent;
  spine->D1(t, at, tangent);
  return tangent.Dot(gp_Vec(c, a).Crossed(gp_Vec(c, b))) > 0.0 ? 1 : 0;
}

// Whether the section of a walked point is the minor arc between the
// contacts a and b: its middle lies within the radius of their chord's
// middle (every point of a minor arc does; a major arc's middle lies the
// radius and more beyond it, a half circle's at the radius: either). Judged
// by the section alone: measured about the spine's point, which the file
// keeps a few micrometres off the ball's centre, a ball of 0.01 mm whose
// spine lay 0.0067 mm off its radius from one contact had its quarter-circle
// sections taken for the major arcs (mitcad#2929).
template <class Func>
bool minor_arc(Func& func, const Blend_Point& point, const gp_Pnt& a, const gp_Pnt& b, double radius) {
  int nb_poles = 0;
  int nb_knots = 0;
  int degree = 0;
  int nb_poles_2d = 0;
  func.GetShape(nb_poles, nb_knots, degree, nb_poles_2d);
  NCollection_Array1<gp_Pnt> poles(1, nb_poles);
  NCollection_Array1<gp_Pnt2d> poles_2d(1, std::max(nb_poles_2d, 2));
  NCollection_Array1<double> weights(1, nb_poles);
  NCollection_Array1<double> knots(1, nb_knots);
  NCollection_Array1<int> mults(1, nb_knots);
  func.Knots(knots);
  func.Mults(mults);
  func.Section(point, poles, poles_2d, weights);
  const Handle(Geom_BSplineCurve) section = new Geom_BSplineCurve(poles, weights, knots, mults, degree);
  const gp_Pnt middle = section->Value(0.5 * (section->FirstParameter() + section->LastParameter()));
  const gp_Pnt chord_middle(0.5 * (a.XYZ() + b.XYZ()));
  return middle.Distance(chord_middle) <= radius * (1.0 + 1e-6);
}

// The approximation's surface, u reparametrized to [0, 1].
Handle(Geom_BSplineSurface) approximated(const Handle(Approx_SweepFunction)& function, double first, double last) {
  BRepBlend_AppSurface approx(function, first, last, kApproxTolerance, kTolerance2d, kAngularTolerance, GeomAbs_C1,
                              11, 1000);
  if (!approx.IsDone()) {
    throw std::runtime_error("rolling-ball blend: the approximation of its sections failed");
  }
  if (approx.MaxErrorOnSurf() > kMaxApproxError) {
    // OCCT's figure is a bound (for rational sections, which the ball's arcs
    // are, from the weighted poles' and the weights' errors); the surface is
    // measured against its sections instead (mitcad#2929).
    const Handle(Geom_BSplineSurface) measured =
        new Geom_BSplineSurface(approx.SurfPoles(), approx.SurfWeights(), approx.SurfUKnots(), approx.SurfVKnots(),
                                approx.SurfUMults(), approx.SurfVMults(), approx.UDegree(), approx.VDegree());
    int nb_poles = 0;
    int nb_knots = 0;
    int degree = 0;
    function->SectionShape(nb_poles, nb_knots, degree);
    NCollection_Array1<double> knots(1, nb_knots);
    NCollection_Array1<int> mults(1, nb_knots);
    function->Knots(knots);
    function->Mults(mults);
    NCollection_Array1<gp_Pnt> poles(1, nb_poles);
    NCollection_Array1<gp_Pnt2d> poles_2d(1, std::max(function->Nb2dCurves(), 1));
    NCollection_Array1<double> weights(1, nb_poles);
    const auto section = [&](double v) -> Handle(Geom_Curve) {
      if (!function->D0(v, first, last, poles, poles_2d, weights)) {
        return Handle(Geom_Curve)();
      }
      return Handle(Geom_Curve)(new Geom_BSplineCurve(poles, weights, knots, mults, degree));
    };
    const double off = distance_from_sections(section, measured, first, last);
    if (off > kMaxApproxError) {
      throw std::runtime_error("rolling-ball blend: the approximation is " +
                               text(std::isinf(off) ? approx.MaxErrorOnSurf() : off) + " mm off its sections");
    }
  }
  NCollection_Array1<double> uknots = approx.SurfUKnots();
  BSplCLib::Reparametrize(0.0, 1.0, uknots);
  return new Geom_BSplineSurface(approx.SurfPoles(), approx.SurfWeights(), uknots, approx.SurfVKnots(),
                                 approx.SurfUMults(), approx.SurfVMults(), approx.UDegree(), approx.VDegree());
}

// The parameters of a support at which its curvature may jump, u's then
// v's: a B-spline surface's knots of continuity below C2, an extrusion's
// of its B-spline curve's (along its u), each within its first period on
// a periodic direction; `period` each direction's period (0 when none).
std::array<std::vector<double>, 2> curvature_knots(const Handle(Geom_Surface)& surface,
                                                   std::array<double, 2>& period) {
  std::array<std::vector<double>, 2> out;
  period = {0.0, 0.0};
  const auto from = [](const NCollection_Array1<double>& knots, const NCollection_Array1<int>& mults, int degree,
                       std::vector<double>& into) {
    for (int i = knots.Lower() + 1; i < knots.Upper(); ++i) {
      if (degree - mults(i) < 2) {
        into.push_back(knots(i));
      }
    }
  };
  if (const auto b = Handle(Geom_BSplineSurface)::DownCast(surface)) {
    from(b->UKnots(), b->UMultiplicities(), b->UDegree(), out[0]);
    from(b->VKnots(), b->VMultiplicities(), b->VDegree(), out[1]);
    period[0] = b->IsUPeriodic() ? b->UPeriod() : 0.0;
    period[1] = b->IsVPeriodic() ? b->VPeriod() : 0.0;
  } else if (const auto e = Handle(Geom_SurfaceOfLinearExtrusion)::DownCast(surface)) {
    if (const auto c = Handle(Geom_BSplineCurve)::DownCast(e->BasisCurve())) {
      from(c->Knots(), c->Multiplicities(), c->Degree(), out[0]);
      period[0] = c->IsPeriodic() ? c->Period() : 0.0;
    }
  }
  return out;
}

// The spine's parameters along a walked line where a contact crosses a
// knot at which its support's curvature may jump (`knots`, `period`: of
// the first support for `second` false, else of the second): between two
// of the line's points, by linear interpolation.
void contact_knot_crossings(const Handle(BRepBlend_Line)& line, bool second,
                            const std::array<std::vector<double>, 2>& knots, const std::array<double, 2>& period,
                            std::vector<double>& out) {
  for (int i = 1; i < line->NbPoints(); ++i) {
    const Blend_Point& a = line->Point(i);
    const Blend_Point& b = line->Point(i + 1);
    double pa[2];
    double pb[2];
    if (second) {
      a.ParametersOnS2(pa[0], pa[1]);
      b.ParametersOnS2(pb[0], pb[1]);
    } else {
      a.ParametersOnS1(pa[0], pa[1]);
      b.ParametersOnS1(pb[0], pb[1]);
    }
    for (int d = 0; d < 2; ++d) {
      const double lo = std::min(pa[d], pb[d]);
      const double hi = std::max(pa[d], pb[d]);
      if (!(hi > lo)) {
        continue;
      }
      for (const double k : knots[static_cast<std::size_t>(d)]) {
        // The knot's copies a period on either way that lie between them.
        const double p = period[static_cast<std::size_t>(d)];
        const double start = p > 0.0 ? k + p * std::floor((lo - k) / p) : k;
        for (double x = start; x <= hi; x += (p > 0.0 ? p : hi - start + 1.0)) {
          if (x > lo && x < hi) {
            const double f = (x - pa[d]) / (pb[d] - pa[d]);
            out.push_back(a.Parameter() + f * (b.Parameter() - a.Parameter()));
          }
          if (!(p > 0.0)) {
            break;
          }
        }
      }
    }
  }
}

// The approximation of the sections over [first, last]; where it is off
// and the sections' derivative along the spine jumps inside it (`breaks`:
// where the walk went on, or a contact crosses a knot where its support's
// curvature jumps; no approximation smooth across such a place follows it:
// a 2 mm ball on a 30 mm blend that is itself a C1 approximation of a
// thousand spans stayed 0.019 mm off with a thousand spans and with four
// thousand, mitcad#2929), it is split at the one of them nearest its
// middle, each side approximated so in turn, and the two joined there.
Handle(Geom_BSplineSurface) approximated_in_pieces(const Handle(Approx_SweepFunction)& function, double first,
                                                   double last, std::vector<double> breaks) {
  std::sort(breaks.begin(), breaks.end());
  const double slack = 1e-6 * std::max(1.0, last - first);
  std::vector<Handle(Geom_BSplineSurface)> parts;
  // Depth first, left to right: the pieces come out in order.
  const std::function<void(double, double, int)> piece = [&](double a, double b, int depth) {
    try {
      parts.push_back(approximated(function, a, b));
      return;
    } catch (const std::bad_alloc&) {
      throw;
    } catch (const std::exception&) {
      const double middle = 0.5 * (a + b);
      double best = std::numeric_limits<double>::quiet_NaN();
      for (const double x : breaks) {
        if (x > a + slack && x < b - slack && (std::isnan(best) || std::abs(x - middle) < std::abs(best - middle))) {
          best = x;
        }
      }
      if (std::isnan(best) || depth >= 24) {
        throw;
      }
      piece(a, best, depth + 1);
      piece(best, b, depth + 1);
    }
  };
  piece(first, last, 0);
  return parts.size() == 1 ? parts.front() : joined_along_v(parts);
}

// Every walked section must be the minor arc between its contacts.
template <class Func, class Contacts>
void check_sections(Func& func, const Handle(BRepBlend_Line)& line, double radius,
                    Contacts contacts) {
  for (int i = 1; i <= line->NbPoints(); ++i) {
    const Blend_Point& q = line->Point(i);
    gp_Pnt a;
    gp_Pnt b;
    contacts(q, a, b);
    if (!minor_arc(func, q, a, b, radius)) {
      throw std::runtime_error("rolling-ball blend: its section at " + text(q.Parameter()) +
                               " is the major arc");
    }
  }
}

// The walk must cover the spine's extent [v0, v1] the face needs. A walk
// stopping short of it within the import's tolerance (along the spine, in
// mm) covers it: a support whose surface ends where the face does (its
// stored extent) stops the walk at that end, a few micrometres off by the
// rounding of the stored values (mitcad#2929).
void check_walk(const Handle(BRepBlend_Line)& line, const Handle(Geom_Curve)& spine, double v0, double v1) {
  if (line.IsNull() || line->NbPoints() < 2) {
    throw std::runtime_error("rolling-ball blend: OCCT's walking found no sections");
  }
  const double first = line->Point(1).Parameter();
  const double last = line->Point(line->NbPoints()).Parameter();
  const double slack = 1e-6 * std::max(1.0, v1 - v0);
  const bool short_first = first > v0 + slack && spine->Value(first).Distance(spine->Value(v0)) > kMaxApproxError;
  const bool short_last = last < v1 - slack && spine->Value(last).Distance(spine->Value(v1)) > kMaxApproxError;
  if (short_first || short_last) {
    throw std::runtime_error("rolling-ball blend: the walk covers [" + text(first) + ", " + text(last) +
                             "] of the needed [" + text(v0) + ", " + text(v1) + "]");
  }
}

// The walk's start: the spine's start v0, a margin before the extent the
// face needs (from n0), when the ball centred there touches its supports
// (off_at(v): how far the centre at v is from them, less the radius, the
// larger; it leaves the contacts there to the caller), else the middle of
// the face's extent [n0, n1]: a support's surface may end where the face
// does (its stored extent), the ball before it then off the support
// (mitcad#2929). The walk goes from there to the end and is completed back
// to v0, each way stopping where a support ends (OCCT's walk does not start
// on a support's boundary, so not at n0). Off in the middle too, the spine
// is not this blend's. Infinite where a support has no point nearest the
// centre.
template <class OffAt>
double walk_start(const OffAt& off_at, double v0, double n0, double n1, double radius) {
  const double at_start = off_at(v0);
  if (at_start <= spine_off_bound(radius)) {
    return v0;
  }
  const double middle = 0.5 * (n0 + n1);
  const double at_face = off_at(middle);
  if (at_face <= spine_off_bound(radius)) {
    return middle;
  }
  if (std::isinf(at_face)) {
    throw std::runtime_error("rolling-ball blend: no contact of the ball at the spine's start");
  }
  throw std::runtime_error("rolling-ball blend: the spine's start is " + text(at_face) + " mm off the radius " +
                           text(radius) + " from a support");
}

constexpr double kNoContact = std::numeric_limits<double>::infinity();

// Between two surfaces: BlendFunc_ConstRad walked by BRepBlend_Walking.
Handle(Geom_Surface) between_surfaces(const Handle(Geom_Surface)& s1, const Handle(Geom_Surface)& s2,
                                      const Handle(Geom_Curve)& spine, double radius, double v0, double v1, double n0,
                                      double n1) {
  // The start: the contacts of the ball centred on the spine's start.
  math_Vector start(1, 4);
  gp_Pnt p1;
  gp_Pnt p2;
  gp_Pnt centre;
  const auto off_at = [&](double v) {
    centre = spine->Value(v);
    if (!touching_on_surface(s1, centre, radius, start(1), start(2), p1) ||
        !touching_on_surface(s2, centre, radius, start(3), start(4), p2)) {
      return kNoContact;
    }
    return std::max(std::abs(p1.Distance(centre) - radius), std::abs(p2.Distance(centre) - radius));
  };
  const double from = walk_start(off_at, v0, n0, n1, radius);
  const Handle(GeomAdaptor_Surface) a1 = around(s1, start(1), start(2));
  const Handle(GeomAdaptor_Surface) a2 = around(s2, start(3), start(4));
  const Handle(Adaptor3d_TopolTool) d1 = new Adaptor3d_TopolTool(a1);
  const Handle(Adaptor3d_TopolTool) d2 = new Adaptor3d_TopolTool(a2);
  const Handle(ChFiDS_ElSpine) guide = guide_of(spine, v0, v1);

  // OCCT's choice of the sides the centre lies on: 1 on the normal's side
  // of both (its radii negative), 3 the second's only, 5 neither, 7 the
  // first's only; one more for the minor arcs about the spine's tangent.
  const bool front1 = on_normal_side(s1, start(1), start(2), centre);
  const bool front2 = on_normal_side(s2, start(3), start(4), centre);
  // Where the contacts at the start meet (a face pinching to a point there:
  // the two supports touch, mitcad#2929, a blend between crossing cylinders
  // from where they touch), the turn from one contact to the other is not
  // told by them: it is taken where the contacts lie apart, the first of
  // the face's middle, its quarters and its eighths where they do (the turn
  // keeps its sense along the walk while the arc stays between nought and a
  // half circle). Taken from the start, by the rounding, the arcs turned
  // the negative way, which OCCT makes the major arcs past a quarter turn.
  int side = parity(spine, from, centre, p1, p2);
  if (gp_Vec(centre, p1).Crossed(gp_Vec(centre, p2)).Magnitude() <= 1e-3 * radius * radius) {
    const math_Vector at_start = start;
    const gp_Pnt start_centre = centre;
    const gp_Pnt start_p1 = p1;
    const gp_Pnt start_p2 = p2;
    for (const double f : {0.5, 0.25, 0.75, 0.125, 0.375, 0.625, 0.875}) {
      const double t = n0 + f * (n1 - n0);
      if (off_at(t) <= spine_off_bound(radius) &&
          gp_Vec(centre, p1).Crossed(gp_Vec(centre, p2)).Magnitude() > 1e-3 * radius * radius) {
        side = parity(spine, t, centre, p1, p2);
        break;
      }
    }
    start = at_start;
    centre = start_centre;
    p1 = start_p1;
    p2 = start_p2;
  }
  const int choice = (front1 ? (front2 ? 1 : 7) : (front2 ? 3 : 5)) + side;
  BlendFunc_ConstRad func(a1, a2, guide);
  func.Set(BlendFunc_Rational);
  func.Set(radius, choice);
  BlendFunc_ConstRadInv inverse(a1, a2, guide);
  inverse.Set(radius, choice);

  BRepBlend_Walking walk(a1, a2, d1, d2, guide);
  walk.Check2d(false);
  const double span = v1 - v0;
  walk.Perform(func, inverse, from, v1, 0.05 * span, kWalkTolerance, 1e-7 * span, start, 1e-4 * std::max(1.0, radius),
               true);
  // OCCT's walk does not start on a support's boundary: a support that is
  // another blend may end where this one starts (its contact there on that
  // blend's last section, mitcad#2929). Where the walk from the spine's start
  // fails, it starts in the middle of the face's extent instead and is
  // completed back to the spine's start, as where the ball is off a support
  // at the spine's start (walk_start).
  BRepBlend_Walking from_middle(a1, a2, d1, d2, guide);
  BRepBlend_Walking* walked = &walk;
  double walked_from = from;
  if (!walk.IsDone() && from <= v0) {
    const double middle = 0.5 * (n0 + n1);
    if (off_at(middle) <= spine_off_bound(radius)) {
      from_middle.Check2d(false);
      from_middle.Perform(func, inverse, middle, v1, 0.05 * span, kWalkTolerance, 1e-7 * span, start,
                          1e-4 * std::max(1.0, radius), true);
      if (from_middle.IsDone()) {
        walked = &from_middle;
        walked_from = middle;
      }
    }
  }
  if (!walked->IsDone()) {
    throw std::runtime_error("rolling-ball blend: OCCT's walking along the spine failed");
  }
  // Started inside the face's extent: back to the spine's start too.
  if (walked_from > v0 && !walked->Complete(func, inverse, v0)) {
    throw std::runtime_error("rolling-ball blend: OCCT's walking back along the spine failed");
  }
  Handle(BRepBlend_Line) line = walked->Line();
  // OCCT's walk stops where a support's curvature jumps (the file continues
  // a B-surface past its domain linearly, its tangent kept: at the domain's
  // edge the walk stopped with the ball touching both supports a step on,
  // mitcad#2929, rows of a part's torus and B-surface blends). Where the ball
  // a small step further along the spine touches both supports, OCCT walks
  // on from there and its sections join the line, each way as long as the
  // face needs more.
  // Where it went on: the sections' derivative along the spine jumps there.
  std::vector<double> went_on_at;
  if (!line.IsNull() && line->NbPoints() >= 2) {
    const double slack = 1e-6 * std::max(1.0, span);
    for (const bool forward : {true, false}) {
      for (int round = 0; round < 20; ++round) {
        const double reached = forward ? line->Point(line->NbPoints()).Parameter() : line->Point(1).Parameter();
        if (forward ? reached >= n1 - slack : reached <= n0 + slack) {
          break;
        }
        bool went_on = false;
        for (const double step : {1e-6, 1e-5, 1e-4, 1e-3}) {
          const double t = forward ? reached + step * span : reached - step * span;
          if (forward ? t >= v1 : t <= v0) {
            break;
          }
          if (off_at(t) > spine_off_bound(radius)) {
            continue;
          }
          // The contacts' periodic parameters the period nearest the point
          // walked on from: the approximation interpolates its starts
          // between the line's points, and a torus contact a turn away made
          // it diverge (weights down to -128, mitcad#2929).
          {
            const Blend_Point& from_point = forward ? line->Point(line->NbPoints()) : line->Point(1);
            double near[4];
            from_point.ParametersOnS1(near[0], near[1]);
            from_point.ParametersOnS2(near[2], near[3]);
            const bool periodic[4] = {s1->IsUPeriodic(), s1->IsVPeriodic(), s2->IsUPeriodic(), s2->IsVPeriodic()};
            const double period[4] = {periodic[0] ? s1->UPeriod() : 0.0, periodic[1] ? s1->VPeriod() : 0.0,
                                      periodic[2] ? s2->UPeriod() : 0.0, periodic[3] ? s2->VPeriod() : 0.0};
            for (int k = 0; k < 4; ++k) {
              if (periodic[k]) {
                start(k + 1) += period[k] * std::round((near[k] - start(k + 1)) / period[k]);
              }
            }
          }
          BRepBlend_Walking more(a1, a2, d1, d2, guide);
          more.Check2d(false);
          more.Perform(func, inverse, t, forward ? v1 : v0, 0.05 * span, kWalkTolerance, 1e-7 * span, start,
                       1e-4 * std::max(1.0, radius), true);
          if (!more.IsDone() || more.Line().IsNull() || more.Line()->NbPoints() < 2) {
            continue;
          }
          const Handle(BRepBlend_Line) next = more.Line();
          const double got = forward ? next->Point(next->NbPoints()).Parameter() : next->Point(1).Parameter();
          if (forward ? got <= t + slack : got >= t - slack) {
            continue;
          }
          if (forward) {
            for (int i = 1; i <= next->NbPoints(); ++i) {
              if (next->Point(i).Parameter() > reached + slack) {
                line->Append(next->Point(i));
              }
            }
          } else {
            for (int i = next->NbPoints(); i >= 1; --i) {
              if (next->Point(i).Parameter() < reached - slack) {
                line->Prepend(next->Point(i));
              }
            }
          }
          went_on = true;
          went_on_at.push_back(reached);
          break;
        }
        if (!went_on) {
          break;
        }
      }
    }
  }
  check_walk(line, spine, n0, n1);
  check_sections(func, line, radius, [](const Blend_Point& q, gp_Pnt& a, gp_Pnt& b) {
    a = q.PointOnS1();
    b = q.PointOnS2();
  });
  const Handle(BRepBlend_AppFunc) sections = new BRepBlend_AppFunc(line, func, kApproxTolerance, kTolerance2d);
  // Where the sections' derivative along the spine jumps: where the walk
  // went on, and where a contact crosses a knot at which its support's
  // curvature jumps (a support blend's approximation is C1).
  std::vector<double> breaks = went_on_at;
  for (const bool second : {false, true}) {
    std::array<double, 2> period{};
    const std::array<std::vector<double>, 2> knots = curvature_knots(second ? s2 : s1, period);
    contact_knot_crossings(line, second, knots, period, breaks);
  }
  return approximated_in_pieces(sections, line->Point(1).Parameter(), line->Point(line->NbPoints()).Parameter(),
                                breaks);
}

// A curve support as the walk takes it: a restriction (a curve in the
// parameters of a surface carrying it).
struct Carrier {
  Handle(Geom_Surface) surface;
  Handle(Geom2d_Curve) restriction;
  // The 3D curve whose parameter the restriction's is (the contact's
  // parameter is found on it); null where it is found in a plane's
  // parameters.
  Handle(Geom_Curve) along;
  // The restriction's period, 0 without one.
  double period = 0.0;
};

// The direction from the curve's point at t towards the spine square to the
// curve (towards the ball's centre where the ball touches the curve at t),
// from the spine's point between v0 and v1 nearest it; false where the spine
// has no such point (the curve's point beyond the spine's ends) or the
// direction runs along the curve.
bool towards_spine(const Handle(Geom_Curve)& curve, double t, const Handle(Geom_Curve)& spine, double v0, double v1,
                   gp_Dir& out) {
  gp_Pnt at;
  gp_Vec tangent;
  curve->D1(t, at, tangent);
  GeomAPI_ProjectPointOnCurve on_spine(at, spine, v0, v1);
  if (on_spine.NbPoints() == 0 || tangent.Magnitude() <= gp::Resolution()) {
    return false;
  }
  gp_Vec across(at, on_spine.NearestPoint());
  const double length = across.Magnitude();
  tangent.Normalize();
  across -= tangent * across.Dot(tangent);
  if (across.Magnitude() <= 1e-6 * std::max(1.0, length)) {
    return false;
  }
  out = gp_Dir(across);
  return true;
}

// Any curve other than a line or a conic (an edge's B-spline, a blend
// rolling along a body's edge, mitcad#2929) as the iso-line v = 0 of a
// ruled surface that follows it: at each of its points the ruling runs
// square to the curve towards the spine, the ball's centre, so that the
// carrier stays square to the ball's contact all the way round a closed
// curve. (An extrusion along one direction, the contact-to-centre direction
// at the walk's start, turned along the curve where the curve does and the
// walk stopped there, a quarter of the way round a closed edge, where the
// ball seemed to reach into the carrier.) The rulings are given at the
// curve's poles (their Greville abscissae) and blended by its basis
// functions, the poles of the ruled surface's two rows the curve's moved by
// the radius either way; v = 0 is the curve exactly, with its parameter.
bool following_edge(const Handle(Geom_Curve)& curve, const Handle(Geom_Curve)& spine, double v0, double v1,
                    double radius, Carrier& out) {
  const Handle(Geom_BSplineCurve) converted = GeomConvert::CurveToBSplineCurve(curve);
  if (converted.IsNull()) {
    return false;
  }
  const Handle(Geom_BSplineCurve) b = Handle(Geom_BSplineCurve)::DownCast(converted->Copy());
  const bool periodic = b->IsPeriodic();
  const double first = b->FirstParameter();
  const double last = b->LastParameter();
  if (periodic) {
    b->SetNotPeriodic(); // the same curve, its poles those of [first, last]
  }
  const int n = b->NbPoles();
  const int degree = b->Degree();
  const NCollection_Array1<double>& flat = b->KnotSequence();
  const int k0 = flat.Lower() - 1;
  std::vector<gp_Dir> rulings(static_cast<std::size_t>(n));
  std::vector<bool> found(static_cast<std::size_t>(n), false);
  bool any = false;
  for (int i = 1; i <= n; ++i) {
    double greville = 0.0;
    for (int k = i + 1; k <= i + degree; ++k) {
      greville += flat(k0 + k);
    }
    greville /= std::max(1, degree);
    const std::size_t at = static_cast<std::size_t>(i - 1);
    gp_Dir d;
    if (towards_spine(b, std::clamp(greville, first, last), spine, v0, v1, d)) {
      rulings[at] = d;
      found[at] = true;
      any = true;
    }
  }
  if (!any) {
    return false;
  }
  // Poles whose point has no spine beside it take their neighbour's ruling.
  for (std::size_t i = 1; i < rulings.size(); ++i) {
    if (!found[i] && found[i - 1]) {
      rulings[i] = rulings[i - 1];
      found[i] = true;
    }
  }
  for (std::size_t i = rulings.size() - 1; i > 0; --i) {
    if (!found[i - 1] && found[i]) {
      rulings[i - 1] = rulings[i];
      found[i - 1] = true;
    }
  }
  if (periodic) {
    rulings.back() = rulings.front(); // the same point, the curve closed
  }
  NCollection_Array2<gp_Pnt> poles(1, n, 1, 2);
  NCollection_Array2<double> weights(1, n, 1, 2);
  const NCollection_Array1<double>* curve_weights = b->Weights();
  for (int i = 1; i <= n; ++i) {
    const gp_Vec ruling = gp_Vec(rulings[static_cast<std::size_t>(i - 1)]) * radius;
    poles(i, 1) = b->Pole(i).Translated(-ruling);
    poles(i, 2) = b->Pole(i).Translated(ruling);
    const double w = curve_weights == nullptr ? 1.0 : (*curve_weights)(curve_weights->Lower() + i - 1);
    weights(i, 1) = w;
    weights(i, 2) = w;
  }
  NCollection_Array1<double> vknots(1, 2);
  vknots(1) = -1.0;
  vknots(2) = 1.0;
  NCollection_Array1<int> vmults(1, 2);
  vmults(1) = 2;
  vmults(2) = 2;
  const Handle(Geom_BSplineSurface) ruled =
      new Geom_BSplineSurface(poles, weights, b->Knots(), vknots, b->Multiplicities(), vmults, degree, 1);
  if (periodic) {
    ruled->SetUPeriodic();
    out.period = last - first;
  }
  out.surface = ruled;
  const Handle(Geom2d_Line) iso = new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(1.0, 0.0));
  out.restriction = periodic ? Handle(Geom2d_Curve)(iso) : Handle(Geom2d_Curve)(new Geom2d_TrimmedCurve(iso, first, last));
  out.along = b;
  return true;
}

// A curve as a restriction of a surface containing it: a line or a conic on
// a plane through it, any other curve on a ruled surface following it
// (following_edge).
bool as_restriction(Handle(Geom_Curve) curve, const gp_Pnt& centre, const gp_Pnt& contact,
                    const Handle(Geom_Curve)& spine, double v0, double v1, double radius, Carrier& carried) {
  if (Handle(Geom_Conic)::DownCast(curve).IsNull() && Handle(Geom_Line)::DownCast(curve).IsNull()) {
    return following_edge(curve, spine, v0, v1, radius, carried);
  }
  gp_Ax3 frame;
  if (const Handle(Geom_Circle) circle = Handle(Geom_Circle)::DownCast(curve); !circle.IsNull()) {
    // Its parameter's seam opposite the contact, so the walk does not
    // meet the restriction's end.
    const gp_Circ c = circle->Circ();
    gp_Vec out(c.Location(), contact);
    out -= gp_Vec(c.Axis().Direction()) * out.Dot(gp_Vec(c.Axis().Direction()));
    if (out.Magnitude() > gp::Resolution()) {
      curve = new Geom_Circle(gp_Ax2(c.Location(), c.Axis().Direction(), gp_Dir(out.Reversed())), c.Radius());
    }
    frame = gp_Ax3(c.Position());
  } else if (const Handle(Geom_Conic) conic = Handle(Geom_Conic)::DownCast(curve); !conic.IsNull()) {
    frame = gp_Ax3(conic->Position());
  } else if (const Handle(Geom_Line) line = Handle(Geom_Line)::DownCast(curve); !line.IsNull()) {
    // The plane through the line and the ball's centre.
    const gp_Lin l = line->Lin();
    gp_Vec across(l.Location(), centre);
    across -= gp_Vec(l.Direction()) * across.Dot(gp_Vec(l.Direction()));
    if (across.Magnitude() <= gp::Resolution()) {
      return false;
    }
    frame = gp_Ax3(l.Location(), gp_Dir(gp_Vec(l.Direction()).Crossed(across)), l.Direction());
  } else {
    return false;
  }
  const Handle(Geom_Plane) plane = new Geom_Plane(frame);
  carried.surface = plane;
  carried.restriction = GeomAPI::To2d(curve, plane->Pln());
  if (carried.restriction.IsNull()) {
    return false;
  }
  carried.period = carried.restriction->IsPeriodic() ? carried.restriction->Period() : 0.0;
  return true;
}

// The side (OCCT's SetRefSide: 1 the left of the restriction's direction in
// the plane's parameters, -1 the right) of the restriction at its parameter
// w away from the point c's foot in the plane.
int away_from_centre(const Handle(Geom2dAdaptor_Curve)& rst, const Handle(GeomAdaptor_Surface)& plane, double w,
                     const gp_Pnt& c) {
  gp_Pnt2d p;
  gp_Vec2d t;
  rst->D1(w, p, t);
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  plane->D1(p.X(), p.Y(), at, du, dv);
  const gp_Vec left = du * -t.Y() + dv * t.X();
  return left.Dot(gp_Vec(at, c)) > 0.0 ? -1 : 1;
}

// Between a surface and a curve: the rolling ball of
// BRepBlend_SurfRstConstRad walked by BRepBlend_SurfRstLineBuilder, the
// curve a restriction of a surface carrying it (as_restriction). u runs from the surface's
// contact to the curve's.
// The sections of a ball between a surface and a curve centred on the spine
// itself: at each spine parameter the ball's contacts solved directly (`solve`:
// the parameter on the surface and on the curve's restriction), the section
// then made by OCCT's own function from them. For where OCCT's walk cannot go
// (its equations lose rank where the two contacts merge, a cliff edge running
// into the surface tangentially, mitcad#2929) and its approximation's own
// search of the sections (Newton from the walked line) fails likewise. No
// derivatives: approximated C0. Its shape and tolerances are the walked
// sections' (`shape`).
class SpineSections : public Approx_SweepFunction {
public:
  using Solve = std::function<bool(double, double&, double&, double&)>;

  SpineSections(const Handle(BRepBlend_AppFuncRst)& shape, BRepBlend_SurfRstConstRad& func, Solve solve)
      : shape_(shape), func_(func), solve_(std::move(solve)) {}

  bool D0(const double param, const double, const double, NCollection_Array1<gp_Pnt>& poles,
          NCollection_Array1<gp_Pnt2d>& poles_2d, NCollection_Array1<double>& weights) override {
    double u = 0.0;
    double v = 0.0;
    double w = 0.0;
    if (!solve_(param, u, v, w)) {
      return false;
    }
    const Blend_Point point(gp_Pnt(), gp_Pnt(), param, u, v, w);
    func_.Section(point, poles, poles_2d, weights);
    return true;
  }
  bool D1(const double, const double, const double, NCollection_Array1<gp_Pnt>&, NCollection_Array1<gp_Vec>&,
          NCollection_Array1<gp_Pnt2d>&, NCollection_Array1<gp_Vec2d>&, NCollection_Array1<double>&,
          NCollection_Array1<double>&) override {
    return false;
  }
  bool D2(const double, const double, const double, NCollection_Array1<gp_Pnt>&, NCollection_Array1<gp_Vec>&,
          NCollection_Array1<gp_Vec>&, NCollection_Array1<gp_Pnt2d>&, NCollection_Array1<gp_Vec2d>&,
          NCollection_Array1<gp_Vec2d>&, NCollection_Array1<double>&, NCollection_Array1<double>&,
          NCollection_Array1<double>&) override {
    return false;
  }
  int Nb2dCurves() const override { return shape_->Nb2dCurves(); }
  void SectionShape(int& nb_poles, int& nb_knots, int& degree) const override {
    shape_->SectionShape(nb_poles, nb_knots, degree);
  }
  void Knots(NCollection_Array1<double>& knots) const override { shape_->Knots(knots); }
  void Mults(NCollection_Array1<int>& mults) const override { shape_->Mults(mults); }
  bool IsRational() const override { return shape_->IsRational(); }
  int NbIntervals(const GeomAbs_Shape) const override { return 1; }
  void Intervals(NCollection_Array1<double>& t, const GeomAbs_Shape) const override {
    t(t.Lower()) = first_;
    t(t.Upper()) = last_;
  }
  void SetInterval(const double first, const double last) override {
    first_ = first;
    last_ = last;
  }
  void Resolution(const int index, const double tolerance, double& tol_u, double& tol_v) const override {
    shape_->Resolution(index, tolerance, tol_u, tol_v);
  }
  void GetTolerance(const double bound, const double surface, const double angle,
                    NCollection_Array1<double>& tolerances) const override {
    shape_->GetTolerance(bound, surface, angle, tolerances);
  }
  void SetTolerance(const double tol_3d, const double tol_2d) override { shape_->SetTolerance(tol_3d, tol_2d); }
  gp_Pnt BarycentreOfSurf() const override { return shape_->BarycentreOfSurf(); }
  double MaximalSection() const override { return shape_->MaximalSection(); }
  void GetMinimalWeight(NCollection_Array1<double>& weights) const override { shape_->GetMinimalWeight(weights); }

private:
  Handle(BRepBlend_AppFuncRst) shape_;
  BRepBlend_SurfRstConstRad& func_;
  Solve solve_;
  double first_ = 0.0;
  double last_ = 0.0;
};

Handle(Geom_Surface) surface_and_curve(const Handle(Geom_Surface)& s, const Handle(Geom_Curve)& c,
                                       const Handle(Geom_Curve)& spine, double radius, double v0, double v1,
                                       double n0, double n1) {
  math_Vector start(1, 3);
  gp_Pnt on_surface;
  gp_Pnt contact;
  gp_Pnt centre;
  const auto off_at = [&](double v) {
    centre = spine->Value(v);
    if (!touching_on_surface(s, centre, radius, start(1), start(2), on_surface)) {
      return kNoContact;
    }
    GeomAPI_ProjectPointOnCurve on_curve(centre, c);
    if (on_curve.NbPoints() == 0) {
      return kNoContact;
    }
    contact = on_curve.NearestPoint();
    return std::max(std::abs(on_surface.Distance(centre) - radius), std::abs(contact.Distance(centre) - radius));
  };
  const double from = walk_start(off_at, v0, n0, n1, radius);
  Carrier carrier;
  if (!as_restriction(c, centre, contact, spine, v0, v1, radius, carrier)) {
    throw std::runtime_error("rolling-ball blend: no surface carries its curve beside the spine");
  }
  const Handle(Geom2d_Curve)& c2d = carrier.restriction;
  const Handle(GeomAdaptor_Surface) as = around(s, start(1), start(2));
  const Handle(GeomAdaptor_Surface) ap = new GeomAdaptor_Surface(carrier.surface);
  if (carrier.along.IsNull()) {
    const Handle(Geom_Plane) plane = Handle(Geom_Plane)::DownCast(carrier.surface);
    double pu = 0.0;
    double pv = 0.0;
    ElSLib::Parameters(plane->Pln(), contact, pu, pv);
    Geom2dAPI_ProjectPointOnCurve on_restriction(gp_Pnt2d(pu, pv), c2d);
    if (on_restriction.NbPoints() == 0) {
      throw std::runtime_error("rolling-ball blend: the contact is not on its curve");
    }
    start(3) = on_restriction.LowerDistanceParameter();
  } else {
    // The restriction runs with the curve's parameter.
    GeomAPI_ProjectPointOnCurve on_curve(contact, carrier.along);
    if (on_curve.NbPoints() == 0) {
      throw std::runtime_error("rolling-ball blend: the contact is not on its curve");
    }
    start(3) = on_curve.LowerDistanceParameter();
  }
  // On a closed curve (a circle, a periodic B-spline) the contact may go
  // once round it, either way (a ball rolling round the whole circle,
  // mitcad#622): its parameter then runs a period either side of the start,
  // not to the curve's ends (where OCCT's walk would look for a vertex of
  // the restriction).
  const double period = carrier.period;
  const Handle(Geom2dAdaptor_Curve) rst = period > 0.0
                                              ? new Geom2dAdaptor_Curve(c2d, start(3) - 1.25 * period,
                                                                        start(3) + 1.25 * period)
                                              : new Geom2dAdaptor_Curve(c2d);
  const Handle(Adaptor3d_TopolTool) ds = new Adaptor3d_TopolTool(as);
  const Handle(Adaptor3d_TopolTool) dp = new Adaptor3d_TopolTool(ap);
  const Handle(ChFiDS_ElSpine) guide = guide_of(spine, v0, v1);

  BRepBlend_SurfRstConstRad func(as, ap, rst, guide);
  func.Set(ap, rst);
  // The plane is only the curve's carrier, no face of the body: the ball
  // must not be taken for leaving the curve onto it. Without a side OCCT
  // decides that from the plane's normal against the section's tangent at
  // the curve, which is a matter of rounding where the ball's centre lies in
  // the plane (a ball on a rim level with its centre, mitcad#639; the plane
  // through a line and the centre): the walk then stopped, at its start or on
  // the way. The plane's face is said to lie on the curve's side away from
  // the centre, so the ball never reaches into it (the ruled surface
  // following another curve, its v < 0 half, likewise).
  func.SetRefSide(away_from_centre(rst, ap, start(3), centre));
  func.Set(BlendFunc_Rational);
  // OCCT's choice: 1 with the centre on the surface's normal side, 3
  // without; one more for the minor arcs about the spine's tangent.
  const int choice =
      (on_normal_side(s, start(1), start(2), centre) ? 1 : 3) + parity(spine, from, centre, on_surface, contact);
  func.Set(radius, choice);
  const Handle(Adaptor3d_CurveOnSurface) curve_on_plane = new Adaptor3d_CurveOnSurface(rst, ap);
  BRepBlend_SurfCurvConstRadInv inverse_on_curve(as, curve_on_plane, guide);
  inverse_on_curve.SetRollingBall(true);
  inverse_on_curve.Set(radius, choice);
  BRepBlend_SurfPointConstRadInv inverse_at_point(as, guide);
  inverse_at_point.Set(radius, choice);
  BRepBlend_ConstRadInv inverse(as, ap, guide);
  inverse.Set(false, rst);
  inverse.Set(radius, choice);

  BRepBlend_SurfRstLineBuilder walk(as, ds, ap, rst, dp);
  const double span = v1 - v0;
  walk.Perform(func, inverse, inverse_at_point, inverse_on_curve, from, v1, 0.05 * span, kWalkTolerance,
               kTolerance2d, 1e-7 * span, start, 1e-4 * std::max(1.0, radius), true);
  if (!walk.IsDone()) {
    throw std::runtime_error("rolling-ball blend: OCCT's walking along the spine failed");
  }
  // Started inside the face's extent: back to the spine's start too.
  if (from > v0 && !walk.Complete(func, inverse, inverse_at_point, inverse_on_curve, v0)) {
    throw std::runtime_error("rolling-ball blend: OCCT's walking back along the spine failed");
  }
  Handle(BRepBlend_Line) line = walk.Line();
  if (line.IsNull() || line->NbPoints() < 2) {
    check_walk(line, spine, n0, n1);
  }
  // Where the walk stops short of the face's end and the ball centred on
  // the spine from there on still touches both supports (the spine is its
  // centre's path), its sections there are solved directly from the spine
  // (SpineSections): at the walk's end they must be the walk's own.
  const double first = line->Point(1).Parameter();
  const double last = line->Point(line->NbPoints()).Parameter();
  const double slack = 1e-6 * std::max(1.0, span);
  const auto solve_near = [&](double t, double near_w, double& u, double& v, double& w, gp_Pnt& on_s,
                              gp_Pnt& on_c) {
    const gp_Pnt at = spine->Value(t);
    if (!touching_on_surface(s, at, radius, u, v, on_s)) {
      return false;
    }
    GeomAPI_ProjectPointOnCurve foot(at, c);
    if (foot.NbPoints() == 0) {
      return false;
    }
    on_c = foot.NearestPoint();
    if (std::max(std::abs(on_s.Distance(at) - radius), std::abs(on_c.Distance(at) - radius)) >
        spine_off_bound(radius)) {
      return false;
    }
    if (carrier.along.IsNull()) {
      const Handle(Geom_Plane) plane = Handle(Geom_Plane)::DownCast(carrier.surface);
      double pu = 0.0;
      double pv = 0.0;
      ElSLib::Parameters(plane->Pln(), on_c, pu, pv);
      Geom2dAPI_ProjectPointOnCurve on_restriction(gp_Pnt2d(pu, pv), c2d);
      if (on_restriction.NbPoints() == 0) {
        return false;
      }
      w = on_restriction.LowerDistanceParameter();
    } else {
      GeomAPI_ProjectPointOnCurve on_along(on_c, carrier.along);
      if (on_along.NbPoints() == 0) {
        return false;
      }
      w = on_along.LowerDistanceParameter();
    }
    if (period > 0.0) {
      w += period * std::round((near_w - w) / period);
    }
    return true;
  };
  // Whether the sections over [a, b] can be solved so.
  const auto spine_sections_hold = [&](double a, double b, const Blend_Point& near) {
    for (int i = 0; i <= 32; ++i) {
      const double t = a + (b - a) * i / 32.0;
      double u = 0.0;
      double v = 0.0;
      double w = 0.0;
      gp_Pnt on_s;
      gp_Pnt on_c;
      if (!solve_near(t, near.ParameterOnC(), u, v, w, on_s, on_c)) {
        return false;
      }
    }
    return true;
  };
  // Where the walk hands over to them: of its points nearest the end it
  // stops short of, the last whose contacts are the spine's within the
  // import's tolerance (as the contacts merge, the ball's place along the
  // plane of its contacts is ill-conditioned: OCCT's walk ended 0.017 to
  // 0.025 mm along the floor from the ball centred on the spine, both
  // touching both supports within a micrometre, mitcad#2929).
  const auto hand_over = [&](bool at_end, int& index) {
    const int n = line->NbPoints();
    for (int k = 0; k < n; ++k) {
      const int i = at_end ? n - k : 1 + k;
      const Blend_Point& q = line->Point(i);
      double u = 0.0;
      double v = 0.0;
      double w = 0.0;
      gp_Pnt on_s;
      gp_Pnt on_c;
      if (solve_near(q.Parameter(), q.ParameterOnC(), u, v, w, on_s, on_c) &&
          on_s.Distance(q.PointOnS()) <= kMaxApproxError && on_c.Distance(q.PointOnC()) <= kMaxApproxError) {
        index = i;
        return true;
      }
    }
    return false;
  };
  int head_index = 1;
  int tail_index = line->NbPoints();
  const bool before = first > n0 + slack && hand_over(false, head_index) && head_index < line->NbPoints() &&
                      spine_sections_hold(n0, line->Point(head_index).Parameter(), line->Point(head_index));
  const bool after = last < n1 - slack && hand_over(true, tail_index) && tail_index > head_index &&
                     spine_sections_hold(line->Point(tail_index).Parameter(), n1, line->Point(tail_index));
  if (!before) {
    head_index = 1;
  }
  if (!after) {
    tail_index = line->NbPoints();
  }
  const Blend_Point& head = line->Point(head_index);
  const Blend_Point& tail = line->Point(tail_index);
  check_walk(line, spine, before ? first : n0, after ? last : n1);
  check_sections(func, line, radius, [](const Blend_Point& q, gp_Pnt& a, gp_Pnt& b) {
    a = q.PointOnS();
    b = q.PointOnC();
  });
  const Handle(BRepBlend_AppFuncRst) sections =
      new BRepBlend_AppFuncRst(line, func, kApproxTolerance, kTolerance2d);
  const Handle(Geom_BSplineSurface) walked = approximated(sections, head.Parameter(), tail.Parameter());
  if (!before && !after) {
    return Handle(Geom_Surface)(walked);
  }
  const auto spine_sections = [&](const Blend_Point& from_point) {
    const double near_w = from_point.ParameterOnC();
    return Handle(Approx_SweepFunction)(new SpineSections(sections, func, [&, near_w](double t, double& u,
                                                                                       double& v, double& w) {
      gp_Pnt on_s;
      gp_Pnt on_c;
      return solve_near(t, near_w, u, v, w, on_s, on_c);
    }));
  };
  std::vector<Handle(Geom_BSplineSurface)> parts;
  if (before) {
    parts.push_back(approximated(spine_sections(head), n0, head.Parameter()));
  }
  parts.push_back(walked);
  if (after) {
    parts.push_back(approximated(spine_sections(tail), tail.Parameter(), n1));
  }
  return Handle(Geom_Surface)(joined_along_v(parts));
}

// Whether [v0, v1] is one whole period of a closed spine.
bool round_whole_spine(const Handle(Geom_Curve)& spine, double v0, double v1) {
  if (!spine->IsPeriodic()) {
    return false;
  }
  const double period = spine->Period();
  return std::abs((v1 - v0) - period) <= 1e-9 * period;
}

// A blend walked round a whole closed spine, closed: its two end sections
// are one (the walk's ends, within its tolerance), made the same and the
// surface periodic in v, so that a face across its seam has its seam edge
// on both ends (mitcad#622).
Handle(Geom_Surface) closed_round(const Handle(Geom_Surface)& surface) {
  const Handle(Geom_BSplineSurface) b = Handle(Geom_BSplineSurface)::DownCast(surface);
  if (b.IsNull()) {
    throw std::runtime_error("rolling-ball blend round a closed spine: not a B-spline");
  }
  const int nv = b->NbVPoles();
  double gap = 0.0;
  for (int i = 1; i <= b->NbUPoles(); ++i) {
    const gp_Pnt first = b->Pole(i, 1);
    const gp_Pnt last = b->Pole(i, nv);
    gap = std::max(gap, first.Distance(last));
    const gp_Pnt middle(0.5 * (first.XYZ() + last.XYZ()));
    const double weight = 0.5 * (b->Weight(i, 1) + b->Weight(i, nv));
    b->SetPole(i, 1, middle, weight);
    b->SetPole(i, nv, middle, weight);
  }
  if (gap > kMaxApproxError) {
    throw std::runtime_error("rolling-ball blend round a closed spine: its end sections are " + text(gap) +
                             " mm apart");
  }
  b->SetVPeriodic();
  // (An explicit upcast: GCC 13 does not convert the handle on return.)
  return Handle(Geom_Surface)(b);
}

} // namespace

Handle(Geom_Surface) rolling_ball_surface(const BlendSupport& first, const BlendSupport& second,
                                          const Handle(Geom_Curve)& spine, double radius, double v0, double v1,
                                          double n0, double n1) {
  if (spine.IsNull() || !(radius > 0.0) || !(v1 > v0) || !(n0 >= v0) || !(n1 <= v1) || !(n1 > n0)) {
    throw std::runtime_error("rolling-ball blend: no spine, radius or range");
  }
  // What failed is said with what was blended.
  auto kind = [](const BlendSupport& s) {
    return std::string(s.surface.IsNull() ? s.curve->DynamicType()->Name() : s.surface->DynamicType()->Name());
  };
  const std::string context = " (radius " + text(radius) + " between a " + kind(first) + " and a " +
                              kind(second) + ", spine a " + spine->DynamicType()->Name() + " over [" +
                              text(v0) + ", " + text(v1) + "])";
  try {
    Handle(Geom_Surface) out;
    if (!first.surface.IsNull() && !second.surface.IsNull()) {
      out = between_surfaces(first.surface, second.surface, spine, radius, v0, v1, n0, n1);
    } else if (!first.surface.IsNull() && !second.curve.IsNull()) {
      out = surface_and_curve(first.surface, second.curve, spine, radius, v0, v1, n0, n1);
    } else if (!first.curve.IsNull() && !second.surface.IsNull()) {
      // Walked from the surface: u then runs from the second support.
      const Handle(Geom_Surface) s = surface_and_curve(second.surface, first.curve, spine, radius, v0, v1, n0, n1);
      const Handle(Geom_BSplineSurface) b = Handle(Geom_BSplineSurface)::DownCast(s);
      b->UReverse();
      out = b;
    }
    if (!out.IsNull()) {
      return round_whole_spine(spine, v0, v1) ? closed_round(out) : out;
    }
  } catch (const Standard_Failure& e) {
    throw std::runtime_error(std::string("rolling-ball blend: OCCT: ") + e.what() + context);
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const std::exception& e) {
    throw std::runtime_error(e.what() + context);
  }
  throw std::runtime_error("rolling-ball blend between two curves");
}

namespace {

// A point in homogeneous coordinates (the weighted point and its weight).
struct Weighted {
  gp_XYZ wp;
  double w = 1.0;
};

// The poles of a rational Bezier piece (in homogeneous coordinates, its
// parameter t in [0, 1]) over [t, 1] (keep_end) or [0, t] (!keep_end), t
// outside [0, 1] continuing it: de Casteljau's subdivision at t, exact.
std::vector<Weighted> subdivided(std::vector<Weighted> q, double t, bool keep_end) {
  const std::size_t n = q.size();
  std::vector<Weighted> out(n);
  if (keep_end) {
    out[n - 1] = q[n - 1];
  } else {
    out[0] = q[0];
  }
  for (std::size_t r = 1; r < n; ++r) {
    for (std::size_t i = 0; i + r < n; ++i) {
      q[i].wp = q[i].wp * (1.0 - t) + q[i + 1].wp * t;
      q[i].w = q[i].w * (1.0 - t) + q[i + 1].w * t;
    }
    if (keep_end) {
      out[n - 1 - r] = q[n - 1 - r]; // P_{n-1-r}^{(r)}
    } else {
      out[r] = q[0]; // P_0^{(r)}
    }
  }
  return out;
}

} // namespace

Handle(Geom_Surface) continued_past_contacts(const Handle(Geom_Surface)& surface) {
  const Handle(Geom_BSplineSurface) b = Handle(Geom_BSplineSurface)::DownCast(surface);
  if (b.IsNull() || b->IsUPeriodic()) {
    return surface;
  }
  const int p = b->UDegree();
  const int nu = b->NbUPoles();
  const int nv = b->NbVPoles();
  NCollection_Array1<double> uknots(1, b->NbUKnots());
  NCollection_Array1<int> umults(1, b->NbUKnots());
  for (int k = 1; k <= b->NbUKnots(); ++k) {
    uknots(k) = b->UKnots()(b->UKnots().Lower() + k - 1);
    umults(k) = b->UMultiplicities()(b->UMultiplicities().Lower() + k - 1);
  }
  const int nk = uknots.Upper();
  if (p < 1 || nk < 2 || umults(1) != p + 1 || umults(nk) != p + 1) {
    return surface;
  }
  // The ball's arcs a quarter of the section further either way, less where
  // a continued weight would not stay positive (an arc near a half turn).
  const NCollection_Array2<double>* weights = b->Weights();
  for (double margin = 0.25 * (uknots(nk) - uknots(1)); margin > 1e-3 * (uknots(nk) - uknots(1)); margin *= 0.5) {
    NCollection_Array2<gp_Pnt> poles(1, nu, 1, nv);
    NCollection_Array2<double> ws(1, nu, 1, nv);
    NCollection_Array1<double> knots = uknots;
    bool positive = true;
    std::vector<std::vector<Weighted>> rows(static_cast<std::size_t>(nv));
    for (int j = 1; j <= nv; ++j) {
      std::vector<Weighted>& row = rows[static_cast<std::size_t>(j - 1)];
      row.resize(static_cast<std::size_t>(nu));
      for (int i = 1; i <= nu; ++i) {
        const double w = weights == nullptr ? 1.0 : (*weights)(weights->LowerRow() + i - 1, weights->LowerCol() + j - 1);
        const gp_Pnt& at = b->Poles()(b->Poles().LowerRow() + i - 1, b->Poles().LowerCol() + j - 1);
        row[static_cast<std::size_t>(i - 1)] = Weighted{at.XYZ() * w, w};
      }
    }
    const std::size_t piece = static_cast<std::size_t>(p) + 1;
    // The first piece back to u = first - margin, then the last one on to
    // last + margin (one piece: the same, continued twice).
    const double first_span = knots(2) - knots(1);
    knots(1) -= margin;
    for (std::vector<Weighted>& row : rows) {
      std::vector<Weighted> head(row.begin(), row.begin() + static_cast<std::ptrdiff_t>(piece));
      head = subdivided(head, -margin / first_span, true);
      std::copy(head.begin(), head.end(), row.begin());
    }
    const double last_span = knots(nk) - knots(nk - 1);
    knots(nk) += margin;
    for (std::vector<Weighted>& row : rows) {
      std::vector<Weighted> tail(row.end() - static_cast<std::ptrdiff_t>(piece), row.end());
      tail = subdivided(tail, 1.0 + margin / last_span, false);
      std::copy(tail.begin(), tail.end(), row.end() - static_cast<std::ptrdiff_t>(piece));
    }
    for (int j = 1; j <= nv && positive; ++j) {
      for (int i = 1; i <= nu; ++i) {
        const Weighted& q = rows[static_cast<std::size_t>(j - 1)][static_cast<std::size_t>(i - 1)];
        if (!(q.w > 1e-9)) {
          positive = false;
          break;
        }
        poles(i, j) = gp_Pnt(q.wp / q.w);
        ws(i, j) = q.w;
      }
    }
    if (!positive) {
      continue;
    }
    return Handle(Geom_Surface)(new Geom_BSplineSurface(poles, ws, knots, b->VKnots(), umults, b->VMultiplicities(),
                                                        p, b->VDegree(), false, b->IsVPeriodic()));
  }
  return surface;
}

Handle(Geom_BSplineSurface) joined_along_v(const std::vector<Handle(Geom_BSplineSurface)>& parts) {
  int degree = 0;
  for (const Handle(Geom_BSplineSurface)& p : parts) {
    degree = std::max(degree, p->VDegree());
  }
  std::vector<Handle(Geom_BSplineSurface)> raised;
  for (const Handle(Geom_BSplineSurface)& p : parts) {
    Handle(Geom_BSplineSurface) copy = Handle(Geom_BSplineSurface)::DownCast(p->Copy());
    if (copy->VDegree() < degree) {
      copy->IncreaseDegree(copy->UDegree(), degree);
    }
    raised.push_back(copy);
  }
  const Handle(Geom_BSplineSurface)& head = raised.front();
  const int nu = head->NbUPoles();
  std::vector<double> vknots;
  std::vector<int> vmults;
  int nv = 0;
  for (std::size_t k = 0; k < raised.size(); ++k) {
    const Handle(Geom_BSplineSurface)& p = raised[k];
    if (p->NbUPoles() != nu || p->UDegree() != head->UDegree() || p->NbUKnots() != head->NbUKnots()) {
      throw std::runtime_error("rolling-ball blend: its pieces' sections differ");
    }
    for (int i = 1; i <= p->NbVKnots(); ++i) {
      if (k > 0 && i == 1) {
        vmults.back() = degree;
        continue;
      }
      vknots.push_back(p->VKnot(i));
      vmults.push_back(p->VMultiplicity(i));
    }
    nv += p->NbVPoles() - (k > 0 ? 1 : 0);
  }
  NCollection_Array2<gp_Pnt> poles(1, nu, 1, nv);
  NCollection_Array2<double> weights(1, nu, 1, nv);
  int column = 0;
  for (std::size_t k = 0; k < raised.size(); ++k) {
    const Handle(Geom_BSplineSurface)& p = raised[k];
    for (int j = (k > 0 ? 2 : 1); j <= p->NbVPoles(); ++j) {
      ++column;
      for (int i = 1; i <= nu; ++i) {
        poles(i, column) = p->Pole(i, j);
        weights(i, column) = p->Weight(i, j);
      }
    }
  }
  NCollection_Array1<double> vk(1, static_cast<int>(vknots.size()));
  NCollection_Array1<int> vm(1, static_cast<int>(vmults.size()));
  for (std::size_t i = 0; i < vknots.size(); ++i) {
    vk(static_cast<int>(i) + 1) = vknots[i];
    vm(static_cast<int>(i) + 1) = vmults[i];
  }
  return new Geom_BSplineSurface(poles, weights, head->UKnots(), vk, head->UMultiplicities(), vm, head->UDegree(),
                                 degree);
}

double distance_from_sections(const std::function<Handle(Geom_Curve)(double)>& section,
                              const Handle(Geom_BSplineSurface)& surface, double first, double last) {
  // The v parameters to compare at: each span's knots and three points
  // between them, within [first, last].
  std::vector<double> at;
  const NCollection_Array1<double>& vknots = surface->VKnots();
  for (int k = vknots.Lower(); k < vknots.Upper(); ++k) {
    const double a = std::max(vknots(k), first);
    const double b = std::min(vknots(k + 1), last);
    if (!(b > a)) {
      continue;
    }
    for (int i = 0; i < 4; ++i) {
      at.push_back(a + (b - a) * i / 4.0);
    }
  }
  at.push_back(last);
  double worst = 0.0;
  for (const double v : at) {
    const Handle(Geom_Curve) s = section(v);
    if (s.IsNull()) {
      return std::numeric_limits<double>::infinity();
    }
    const double w0 = s->FirstParameter();
    const double w1 = s->LastParameter();
    for (int i = 0; i <= 8; ++i) {
      const double w = w0 + (w1 - w0) * i / 8.0;
      worst = std::max(worst, s->Value(w).Distance(surface->Value(w, v)));
    }
  }
  return worst;
}

Handle(Geom_Curve) curve_on_surface(const Handle(Geom_Surface)& surface, const Handle(Geom2d_Curve)& pcurve) {
  const Handle(Geom2dAdaptor_Curve) c = new Geom2dAdaptor_Curve(pcurve);
  const Handle(GeomAdaptor_Surface) s = new GeomAdaptor_Surface(surface);
  Approx_CurveOnSurface approx(c, s, pcurve->FirstParameter(), pcurve->LastParameter(), 1e-6);
  approx.Perform(1000, 14, GeomAbs_C2, true, false);
  if (!approx.IsDone() || !approx.HasResult() || !(approx.MaxError3d() <= kMaxApproxError)) {
    throw std::runtime_error("curve on a surface: its approximation failed");
  }
  return approx.Curve3d();
}

} // namespace mitcad::brep
