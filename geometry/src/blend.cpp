// SPDX-License-Identifier: MIT
#include "blend.hpp"

#include <algorithm>
#include <array>
#include <cctype>
#include <cmath>
#include <cstdio>
#include <functional>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepCheck.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepCheck_Wire.hxx>
#include <BRepLib.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BSplCLib.hxx>
#include <GeomAPI_IntCS.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomConvert.hxx>
#include <GeomConvert_ApproxCurve.hxx>
#include <GeomConvert_CompCurveToBSplineCurve.hxx>
#include <GeomLProp_SLProps.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Plane.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
#include <Precision.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <ShapeFix_Edge.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "skin.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {

// (dressup.cpp: whether the dressups' trace lines are wanted, and one such
// line, mitcad#5148.)
bool chamfer_trace_on();
void trace_line(const std::string& line);

namespace {

// Cross-sections inside each bevel besides its ends: at least this many,
// and one per this much of the bevelled edge's turning (radians).
constexpr int kInnerSections = 8;
constexpr int kMostSections = 48;
constexpr double kTurnPerSection = 0.17453292519943295; // 10 degrees
// How closely the blend surfaces keep to their cross-sections and contact
// lines (mm).
constexpr double kFit = 1.0e-6;
// G2 at tangency weight 1: where the quintic's inner poles sit along each
// face's tangent, as fractions of the way from the contact point to the
// corner the tangents meet in. The weight scales them; the outer pole stays
// short of the corner.
constexpr double kNear = 0.35;
constexpr double kFar = 0.7;
constexpr double kFarthest = 0.95;
// The two-span G2 cross-section (mitcad#3878): the first inner pole's share
// of the way to the corner is weight * turn / 8 (turn the angle the tangent
// turns through, a quarter turn at a right angle edge), the second one's a
// quarter more than 5/3 of the first's.
constexpr double kPi = 3.14159265358979323846;
constexpr double kTwoSpanFirst = 1.0 / 8.0;
constexpr double kTwoSpanBase = 0.25;
constexpr double kTwoSpanSecond = 5.0 / 3.0;

// A face's normal out of the material at the point nearest to `point`, and
// the curvature of its normal section along `direction` (positive where the
// face curves towards the normal).
struct Contact {
  gp_Dir normal;
  double curvature = 0.0;
};

Contact contact_on(const TopoDS_Face& face, const gp_Pnt& point, const gp_Dir& direction) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  GeomAPI_ProjectPointOnSurf projection(point, surface);
  if (projection.NbPoints() == 0) {
    throw std::runtime_error("a fillet's contact point is not on its face");
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  GeomLProp_SLProps props(surface, u, v, 2, Precision::Confusion());
  if (!props.IsNormalDefined()) {
    throw std::runtime_error("a face has no normal at a fillet's contact point");
  }
  const bool reversed = face.Orientation() == TopAbs_REVERSED;
  Contact contact;
  contact.normal = reversed ? props.Normal().Reversed() : props.Normal();
  // The normal curvature II(t, t) / I(t, t), t = a Su + b Sv the direction.
  const gp_Vec su = props.D1U();
  const gp_Vec sv = props.D1V();
  const double e = su.Dot(su);
  const double f = su.Dot(sv);
  const double g = sv.Dot(sv);
  const gp_Vec t(direction);
  const double tu = t.Dot(su);
  const double tv = t.Dot(sv);
  const double det = e * g - f * f;
  if (std::abs(det) < 1.0e-18) {
    return contact; // a degenerate point: no curvature term
  }
  const double a = (g * tu - f * tv) / det;
  const double b = (e * tv - f * tu) / det;
  const gp_Vec n(props.Normal());
  const double l = props.D2U().Dot(n);
  const double m = props.DUV().Dot(n);
  const double nn = props.D2V().Dot(n);
  const double first = e * a * a + 2 * f * a * b + g * b * b;
  if (first > 0.0) {
    const double k = (l * a * a + 2 * m * a * b + nn * b * b) / first;
    contact.curvature = reversed ? -k : k;
  }
  return contact;
}

gp_Pnt mid(const gp_Pnt& a, const gp_Pnt& b) { return gp_Pnt((a.XYZ() + b.XYZ()) / 2); }

occ::handle<Geom_BSplineCurve> bezier(const std::vector<gp_Pnt>& points, const std::vector<double>& weights) {
  const int n = static_cast<int>(points.size());
  NCollection_Array1<gp_Pnt> poles(1, n);
  NCollection_Array1<double> w(1, n);
  for (int i = 0; i < n; ++i) {
    poles(i + 1) = points[static_cast<std::size_t>(i)];
    w(i + 1) = weights.empty() ? 1.0 : weights[static_cast<std::size_t>(i)];
  }
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> mults(1, 2);
  mults(1) = n;
  mults(2) = n;
  if (weights.empty()) {
    return new Geom_BSplineCurve(poles, knots, mults, n - 1);
  }
  return new Geom_BSplineCurve(poles, w, knots, mults, n - 1);
}

// The G2 cross-section of the roundings stored in `.f3d` designs
// (mitcad#3878): a B-spline of degree 4 with the knots 0, 0.5 and 1 (two
// quartic spans, C3 where they meet) from the contact point `a` to `b`. At
// each end its first two inner poles lie on the face's tangent towards the
// corner the tangents meet in (`leg_a`, `leg_b` away), at the shares
// `first` = weight * turn / 8 and 1/4 + 5/3 `first` of the way (at most
// kFarthest); the second is moved along the face's normal so that the
// curve takes on the face's curvature (its curvature at an end is 3/8 h /
// d^2, h that offset and d the first pole's distance). Measured on the
// stored roundings of a right angle edge between planes (turn a quarter
// turn) at tangency weights 1 and 2: the stored poles to 1e-15.
occ::handle<Geom_BSplineCurve> two_span_section(const gp_Pnt& a, const gp_Dir& tangent_a, const gp_Dir& normal_a,
                                                double curvature_a, double leg_a, const gp_Pnt& b,
                                                const gp_Dir& tangent_b, const gp_Dir& normal_b, double curvature_b,
                                                double leg_b, double turn, double weight) {
  const double first = weight * std::clamp(turn, 0.0, kPi) * kTwoSpanFirst;
  const double second = std::min(kTwoSpanBase + kTwoSpanSecond * first, kFarthest);
  const auto inner = [](const gp_Pnt& p, const gp_Dir& tangent, const gp_Dir& normal, double curvature, double leg,
                        double share, double bend) {
    gp_Pnt q = p.Translated(gp_Vec(tangent) * (share * leg));
    if (bend > 0.0) {
      q.Translate(gp_Vec(normal) * (8.0 / 3.0 * curvature * bend * bend));
    }
    return q;
  };
  NCollection_Array1<gp_Pnt> poles(1, 6);
  poles(1) = a;
  poles(2) = inner(a, tangent_a, normal_a, curvature_a, leg_a, first, 0.0);
  poles(3) = inner(a, tangent_a, normal_a, curvature_a, leg_a, second, first * leg_a);
  poles(4) = inner(b, tangent_b, normal_b, curvature_b, leg_b, second, first * leg_b);
  poles(5) = inner(b, tangent_b, normal_b, curvature_b, leg_b, first, 0.0);
  poles(6) = b;
  NCollection_Array1<double> knots(1, 3);
  knots(1) = 0.0;
  knots(2) = 0.5;
  knots(3) = 1.0;
  NCollection_Array1<int> mults(1, 3);
  mults(1) = 5;
  mults(2) = 1;
  mults(3) = 5;
  return new Geom_BSplineCurve(poles, knots, mults, 4);
}

// The cross-section in a plane from the contact point `a` on face A to `b`
// on face B: tangent there to the faces' traces in the plane, a conic or
// (G2) a quintic that also takes the traces' curvature (or with `two_span`
// the two quartic spans above).
occ::handle<Geom_BSplineCurve> section_curve(const gp_Dir& across, const gp_Pnt& a, const TopoDS_Face& face_a,
                                             const gp_Pnt& b, const TopoDS_Face& face_b,
                                             const BlendSection& kind) {
  struct Trace {
    gp_Dir tangent; // in the plane, towards the corner
    gp_Dir normal;  // the face's normal in the plane
    double curvature = 0.0;
  };
  const auto trace = [&](const gp_Pnt& p, const TopoDS_Face& face, const gp_Pnt& other) {
    if (p.Distance(other) < Precision::Confusion()) {
      throw std::invalid_argument("a fillet's cross-section has no width");
    }
    const Contact contact = contact_on(face, p, gp_Dir(gp_Vec(p, other)));
    gp_Vec n(contact.normal);
    n -= gp_Vec(across) * n.Dot(gp_Vec(across));
    if (n.Magnitude() < 1.0e-6) {
      throw std::invalid_argument("unsupported: a fillet across a face that lies in its cross-section");
    }
    Trace t;
    t.normal = gp_Dir(n);
    gp_Vec tangent = gp_Vec(across).Crossed(gp_Vec(t.normal));
    if (tangent.Dot(gp_Vec(p, other)) < 0.0) {
      tangent.Reverse();
    }
    t.tangent = gp_Dir(tangent);
    if (kind.curvature) {
      t.curvature = contact_on(face, p, t.tangent).curvature;
    }
    return t;
  };
  const Trace ta = trace(a, face_a, b);
  const Trace tb = trace(b, face_b, a);
  // The corner the tangents meet in: a + s ta = b + u tb (least squares).
  const gp_Vec w(a, b);
  const double tt = gp_Vec(ta.tangent).Dot(gp_Vec(tb.tangent));
  const double denom = 1.0 - tt * tt;
  if (denom < 1.0e-8) {
    throw std::invalid_argument("unsupported: a fillet where its faces meet tangentially");
  }
  const double wa = w.Dot(gp_Vec(ta.tangent));
  const double wb = w.Dot(gp_Vec(tb.tangent));
  const double s = (wa - tt * wb) / denom;
  const double u = (tt * wa - wb) / denom;
  if (!(s > 0.0 && u > 0.0)) {
    throw std::invalid_argument("unsupported: a fillet whose faces turn away from each other");
  }
  const gp_Pnt corner = mid(a.Translated(gp_Vec(ta.tangent) * s), b.Translated(gp_Vec(tb.tangent) * u));
  if (!kind.curvature) {
    // The circular arc inscribed in the angle has the middle weight
    // sin(phi / 2); stretched along the legs it is the conic. The tangency
    // weight of a tangent set scales it (mitcad#4862): the weighted
    // roundings stored in `.f3d` designs are this conic, its middle weight
    // the weight times sin(phi / 2) in each section across the edge.
    const double phi = gp_Vec(corner, a).Angle(gp_Vec(corner, b));
    return bezier({a, corner, b}, {1.0, kind.weight * std::sin(phi / 2), 1.0});
  }
  const double weight = std::clamp(kind.weight, 0.1, 2.0);
  if (kind.two_span) {
    const double phi = gp_Vec(corner, a).Angle(gp_Vec(corner, b));
    return two_span_section(a, ta.tangent, ta.normal, ta.curvature, s, b, tb.tangent, tb.normal, tb.curvature, u,
                            kPi - phi, weight);
  }
  const double first_pole = kNear * weight;
  const double second_pole = std::min(kFar * weight, kFarthest);
  // A quintic's curvature at its start is 4/5 h / d^2, h the second inner
  // pole's offset from the tangent and d the first's distance.
  const auto inner = [&](const gp_Pnt& p, const Trace& along, double leg, double fraction, bool bent) {
    gp_Pnt q = p.Translated(gp_Vec(along.tangent) * (fraction * leg));
    if (bent) {
      const double d = first_pole * leg;
      q.Translate(gp_Vec(along.normal) * (1.25 * along.curvature * d * d));
    }
    return q;
  };
  return bezier({a, inner(a, ta, s, first_pole, false), inner(a, ta, s, second_pole, true),
                 inner(b, tb, u, second_pole, true), inner(b, tb, u, first_pole, false), b},
                {});
}

// Where an edge crosses a plane strictly inside it, nearest to `close`.
std::optional<gp_Pnt> crossing(const TopoDS_Edge& edge, const gp_Pln& plane, const gp_Pnt& close) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull()) {
    return std::nullopt;
  }
  GeomAPI_IntCS intersection(new Geom_TrimmedCurve(curve, first, last), new Geom_Plane(plane));
  if (!intersection.IsDone()) {
    return std::nullopt;
  }
  const double margin = 1.0e-3 * (last - first);
  std::optional<gp_Pnt> best;
  for (int i = 1; i <= intersection.NbPoints(); ++i) {
    double u = 0.0;
    double v = 0.0;
    double t = 0.0;
    intersection.Parameters(i, u, v, t);
    if (t <= first + margin || t >= last - margin) {
      continue;
    }
    const gp_Pnt p = intersection.Point(i);
    if (!best || p.Distance(close) < best->Distance(close)) {
      best = p;
    }
  }
  return best;
}

// An edge's curve as a B-spline between its vertices, from `start` and
// (for a closed edge) running along `direction` there.
occ::handle<Geom_BSplineCurve> edge_curve(const TopoDS_Edge& edge, const gp_Pnt& start, const gp_Vec& direction) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  occ::handle<Geom_BSplineCurve> spline =
      GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(curve, first, last));
  const double to_start = spline->StartPoint().Distance(start);
  const double to_end = spline->EndPoint().Distance(start);
  if (std::abs(to_start - to_end) < Precision::Confusion()) {
    gp_Pnt p;
    gp_Vec tangent;
    spline->D1(spline->FirstParameter(), p, tangent);
    if (tangent.Dot(direction) < 0.0) {
      spline->Reverse();
    }
  } else if (to_start > to_end) {
    spline->Reverse();
  }
  return spline;
}

// The point of an edge's curve at one of its vertices.
gp_Pnt end_point(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  TopoDS_Vertex v1;
  TopoDS_Vertex v2;
  TopExp::Vertices(edge, v1, v2);
  if (v1.IsSame(vertex)) {
    return curve->Value(first);
  }
  if (v2.IsSame(vertex)) {
    return curve->Value(last);
  }
  throw std::runtime_error("a fillet's contact line does not end at its cross-section");
}

// The Gordon surface through the cross-sections and the contact lines. The
// curves go in as they are: Gordon combines rational ones (conics, arcs)
// exactly at a low degree, where their polynomial forms of high degree
// overflow its degree limit. Where it still fails, the polynomial forms of
// degree 5 are tried, also of polynomial curves of a higher degree: the
// contact lines on an earlier G2 rounding's faces come at degree 9 to 13,
// and Gordon's exact construction triples the degree of the curves it
// reparametrizes, past its limit of 25 (mitcad#1711).
// (MITCAD_DRESSUP_TRACE, mitcad#5042) A family of a blend's curve network:
// how many, their degrees, how many are rational, their most knots and
// poles, and the first curve's knots.
std::string traced_family(const std::vector<occ::handle<Geom_Curve>>& curves) {
  int low = 99;
  int high = 0;
  int rational = 0;
  int knots = 0;
  int poles = 0;
  std::string first;
  for (const occ::handle<Geom_Curve>& curve : curves) {
    const occ::handle<Geom_BSplineCurve> spline = occ::down_cast<Geom_BSplineCurve>(curve);
    if (spline.IsNull()) {
      first = first.empty() ? std::string("(not a B-spline)") : first;
      continue;
    }
    low = std::min(low, spline->Degree());
    high = std::max(high, spline->Degree());
    rational += spline->IsRational() ? 1 : 0;
    knots = std::max(knots, spline->NbKnots());
    poles = std::max(poles, spline->NbPoles());
    if (first.empty()) {
      char text[64];
      for (int k = 1; k <= spline->NbKnots(); ++k) {
        std::snprintf(text, sizeof(text), "%s%.6g^%d", k > 1 ? " " : "", spline->Knot(k), spline->Multiplicity(k));
        first += text;
      }
    }
  }
  char text[160];
  std::snprintf(text, sizeof(text), "%zu of degree %d..%d, %d rational, up to %d knots and %d poles", curves.size(),
                low, high, rational, knots, poles);
  return std::string(text) + "; the first's knots " + first;
}

// (mitcad#5042) The Gordon surface through the sections as they are and the
// rails at a lower degree. Gordon combines rational sections with rails
// in a surface of three times their degrees, within its limit of 25 only
// for rails of degree 8 or less. The kernel's walked blends come at degree
// 12 along the walk, and the polynomial forms of degree 5 of every curve
// (the next way) give a surface of degree 15 x 15 with hundreds of poles
// each way across the conics too: a frame corner's blend had 237 x 800,
// and every boolean across it afterwards took seconds. Here the conics go
// in exactly (degree 2, so 6 across) and only the rails over degree 8 are
// given as polynomial curves within a tenth of the fit (as the next way
// gives them), at the degree from 3 to 8 whose surface has the fewest
// poles along the walk: three times the degree plus one, and at each inner
// knot of the rails (both rails' knots, on the unit range Gordon takes
// them on) the lesser of three times the degree and twice it plus the
// knot's multiplicity. None where no rail is over degree 8 or none fits.
occ::handle<Geom_BSplineSurface> with_rails_lowered(const std::vector<occ::handle<Geom_Curve>>& profiles,
                                                    const std::vector<occ::handle<Geom_Curve>>& guides) {
  const int most = Geom_BSplineSurface::MaxDegree() / 3;
  bool over = false;
  for (const occ::handle<Geom_Curve>& guide : guides) {
    const occ::handle<Geom_BSplineCurve> spline = occ::down_cast<Geom_BSplineCurve>(guide);
    over = over || (!spline.IsNull() && !spline->IsPeriodic() && spline->Degree() > most);
  }
  if (!over) {
    return nullptr;
  }
  std::vector<occ::handle<Geom_Curve>> best;
  int best_degree = 0;
  long best_poles = 0;
  for (int degree = 3; degree <= most; ++degree) {
    std::vector<occ::handle<Geom_Curve>> rails;
    std::vector<std::pair<double, int>> knots; // inner knots on the unit range, the highest multiplicity
    bool fits = true;
    for (const occ::handle<Geom_Curve>& guide : guides) {
      occ::handle<Geom_BSplineCurve> rail = occ::down_cast<Geom_BSplineCurve>(guide);
      if (!rail.IsNull() && rail->Degree() > most) {
        GeomConvert_ApproxCurve approximation(rail, 0.1 * kFit, GeomAbs_C2, 200, degree);
        if (!approximation.HasResult() || approximation.MaxError() > 0.1 * kFit) {
          fits = false;
          break;
        }
        rail = approximation.Curve();
      }
      rails.push_back(rail.IsNull() ? guide : occ::handle<Geom_Curve>(rail));
      if (rail.IsNull()) {
        continue;
      }
      const double first = rail->FirstParameter();
      const double span = rail->LastParameter() - first;
      for (int k = 2; k < rail->NbKnots(); ++k) {
        const double at = (rail->Knot(k) - first) / span;
        const auto known = std::find_if(knots.begin(), knots.end(), [at](const std::pair<double, int>& knot) {
          return std::abs(knot.first - at) <= Precision::PConfusion();
        });
        if (known == knots.end()) {
          knots.emplace_back(at, rail->Multiplicity(k));
        } else {
          known->second = std::max(known->second, rail->Multiplicity(k));
        }
      }
    }
    if (!fits) {
      continue;
    }
    long poles = 3 * degree + 1;
    for (const std::pair<double, int>& knot : knots) {
      poles += std::min(3 * degree, 2 * degree + knot.second);
    }
    if (best.empty() || poles < best_poles) {
      best = rails;
      best_degree = degree;
      best_poles = poles;
    }
  }
  if (best.empty()) {
    if (chamfer_trace_on()) {
      std::fprintf(stderr, "dressup-trace: conic re-cut: a blend surface's rails fit at no degree from 3 to %d\n",
                   most);
    }
    return nullptr;
  }
  const occ::handle<Geom_BSplineSurface> surface = gordon_surface(profiles, best, kFit);
  if (chamfer_trace_on()) {
    std::fprintf(stderr,
                 "dressup-trace: conic re-cut: a blend surface through its sections as they are, its rails at "
                 "degree %d (about %ld poles along the walk): %d x %d poles of degree %d x %d\n",
                 best_degree, best_poles, surface->NbUPoles(), surface->NbVPoles(), surface->UDegree(),
                 surface->VDegree());
  }
  return surface;
}

// `lower_rails` (the weighted re-cut's blends, mitcad#5042) tries the rails
// at a lower degree before the polynomial forms; the G2 roundings keep
// their surfaces through the polynomial forms (with the conics' exact ones
// between their sections, the tangency to a neighbouring G2 rounding was
// 1.6 mrad off at its edge's middle, geometry.suite.dressup's G2 over G2).
occ::handle<Geom_BSplineSurface> blend_surface(const std::vector<occ::handle<Geom_Curve>>& profiles,
                                               const std::vector<occ::handle<Geom_Curve>>& guides, bool lower_rails) {
  if (chamfer_trace_on()) {
    std::fprintf(stderr, "dressup-trace: conic re-cut: a blend surface's sections: %s\n",
                 traced_family(profiles).c_str());
    std::fprintf(stderr, "dressup-trace: conic re-cut: a blend surface's rails: %s\n", traced_family(guides).c_str());
  }
  try {
    return gordon_surface(profiles, guides, kFit);
  } catch (const std::runtime_error& error) {
    if (chamfer_trace_on()) {
      std::fprintf(stderr, "dressup-trace: conic re-cut: a blend surface not made through its curves as they are: %s\n",
                   error.what());
    }
  }
  try {
    const occ::handle<Geom_BSplineSurface> surface =
        lower_rails ? with_rails_lowered(profiles, guides) : occ::handle<Geom_BSplineSurface>();
    if (!surface.IsNull()) {
      return surface;
    }
  } catch (const Cancelled&) {
    throw;
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const std::exception& error) { // (Standard_Failure too)
    if (chamfer_trace_on()) {
      std::fprintf(stderr,
                   "dressup-trace: conic re-cut: a blend surface not made through its sections with its rails "
                   "lowered: %s\n",
                   error.what());
    }
  }
  if (chamfer_trace_on()) {
    std::fprintf(stderr, "dressup-trace: conic re-cut: a blend surface made through its curves' polynomial forms "
                         "of degree 5\n");
  }
  constexpr int kPlainDegree = 5;
  const auto plain = [](const std::vector<occ::handle<Geom_Curve>>& curves) {
    std::vector<occ::handle<Geom_Curve>> result;
    for (const occ::handle<Geom_Curve>& curve : curves) {
      const occ::handle<Geom_BSplineCurve> spline = occ::down_cast<Geom_BSplineCurve>(curve);
      if (spline.IsNull() || (!spline->IsRational() && spline->Degree() <= kPlainDegree)) {
        result.push_back(curve);
        continue;
      }
      GeomConvert_ApproxCurve approximation(spline, 0.1 * kFit, GeomAbs_C2, 200, kPlainDegree);
      if (!approximation.HasResult() || approximation.MaxError() > 0.1 * kFit) {
        throw std::runtime_error("a fillet's cross-section could not be made polynomial");
      }
      result.push_back(approximation.Curve());
    }
    return result;
  };
  const std::vector<occ::handle<Geom_Curve>> plain_profiles = plain(profiles);
  const std::vector<occ::handle<Geom_Curve>> plain_guides = plain(guides);
  if (chamfer_trace_on()) {
    std::fprintf(stderr, "dressup-trace: conic re-cut: a blend surface's polynomial sections: %s\n",
                 traced_family(plain_profiles).c_str());
    std::fprintf(stderr, "dressup-trace: conic re-cut: a blend surface's polynomial rails: %s\n",
                 traced_family(plain_guides).c_str());
  }
  return gordon_surface(plain_profiles, plain_guides, kFit);
}

// The axis of a circle (or an arc of one); none for other curves.
std::optional<gp_Ax1> circle_axis(occ::handle<Geom_Curve> curve) {
  while (const occ::handle<Geom_TrimmedCurve> trimmed = occ::down_cast<Geom_TrimmedCurve>(curve)) {
    curve = trimmed->BasisCurve();
  }
  if (const occ::handle<Geom_Circle> circle = occ::down_cast<Geom_Circle>(curve)) {
    return circle->Axis();
  }
  return std::nullopt;
}

// The common axis of circles: the bevelled edge and its contact lines on
// faces of revolution about it. The cross-sections are then the same
// curve turned about it.
std::optional<gp_Ax1> common_axis(const std::vector<TopoDS_Edge>& edges) {
  std::optional<gp_Ax1> axis;
  for (const TopoDS_Edge& edge : edges) {
    double first = 0.0;
    double last = 0.0;
    const std::optional<gp_Ax1> own = circle_axis(BRep_Tool::Curve(edge, first, last));
    if (!own) {
      return std::nullopt;
    }
    if (!axis) {
      axis = own;
    } else if (!axis->IsParallel(*own, 1.0e-9) ||
               gp_Lin(*axis).Distance(own->Location()) > Precision::Confusion()) {
      return std::nullopt;
    }
  }
  return axis;
}

// How much a curve turns between two parameters (radians).
double turning(const occ::handle<Geom_Curve>& curve, double t0, double t1) {
  constexpr int samples = 64;
  double total = 0.0;
  gp_Vec previous;
  for (int i = 0; i <= samples; ++i) {
    gp_Pnt p;
    gp_Vec tangent;
    curve->D1(t0 + (t1 - t0) * i / samples, p, tangent);
    if (i > 0 && tangent.Magnitude() > 1.0e-12 && previous.Magnitude() > 1.0e-12) {
      total += previous.Angle(tangent);
    }
    previous = tangent;
  }
  return total;
}

// A bevel face of the chamfer to replace.
struct Bevel {
  int face = -1;    // of the chamfered body
  int edge = -1;    // the bevelled edge of the body
  BlendSection kind;
  int face_a = -1;  // the faces along the contact lines (chamfered body)
  int face_b = -1;
  int contact_a = -1; // edges of the chamfered body
  int contact_b = -1;
  std::vector<int> ends;
  int seam = -1; // around a closed edge: the bevel's seam, its only end
};

// A cross-section with where it is along the bevelled edge.
struct Placed {
  double along = 0.0;
  occ::handle<Geom_BSplineCurve> curve; // from the contact line on A to B
};

bool shares_name(const NameList& names, const NameList& wanted) {
  for (const std::string& name : wanted) {
    if (std::find(names.begin(), names.end(), name) != names.end()) {
      return true;
    }
  }
  return false;
}

// The bevelled edge's name in a bevel face's name <feature>:fillet(<edge>).
std::optional<std::string> bevelled_edge(const std::string& face, const std::string& prefix) {
  if (face.rfind(prefix, 0) != 0 || face.empty() || face.back() != ')') {
    return std::nullopt;
  }
  return face.substr(prefix.size(), face.size() - prefix.size() - 1);
}

// The edge a blend face of a rolling ball fillet rounds: its name is
// <prefix><edge>), or <prefix><edge>)#k for a piece of a blend split into
// several faces (FaceNamer::finish, mitcad#5042).
std::optional<std::string> blend_piece_edge(const std::string& face, const std::string& prefix) {
  if (std::optional<std::string> edge = bevelled_edge(face, prefix)) {
    return edge;
  }
  const std::size_t hash = face.rfind('#');
  if (hash == std::string::npos || hash + 1 == face.size()) {
    return std::nullopt;
  }
  for (std::size_t i = hash + 1; i < face.size(); ++i) {
    if (std::isdigit(static_cast<unsigned char>(face[i])) == 0) {
      return std::nullopt;
    }
  }
  return bevelled_edge(face.substr(0, hash), prefix);
}

// A face's point in the middle of its parameters and the normal of its
// surface there (the face's orientation not applied).
std::pair<gp_Pnt, gp_Dir> surface_middle(const TopoDS_Face& face) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  GeomLProp_SLProps props(BRep_Tool::Surface(face), (u0 + u1) / 2, (v0 + v1) / 2, 1, Precision::Confusion());
  return {props.Value(), props.Normal()};
}

// The blend face on `surface`: the bevel's boundary with its ends replaced,
// pcurves on the surface, and the bevel's place in the shell (the boundary
// reversed, and the face, where the surface's normal is the bevel's
// reversed).
TopoDS_Face blend_face(const occ::handle<Geom_Surface>& surface, const TopoDS_Face& bevel, const Shape& chamfered,
                       const std::map<int, TopoDS_Edge>& replacements) {
  const auto [point, bevel_normal] = surface_middle(bevel);
  GeomAPI_ProjectPointOnSurf projection(point, surface);
  if (projection.NbPoints() == 0) {
    throw std::runtime_error("a fillet's blend surface does not cover its bevel");
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  GeomLProp_SLProps props(surface, u, v, 1, Precision::Confusion());
  const bool same = props.Normal().Dot(bevel_normal) > 0.0;
  BRep_Builder builder;
  TopoDS_Face face;
  builder.MakeFace(face, surface, Precision::Confusion());
  std::map<int, int> uses;
  for (TopoDS_Iterator wires(bevel.Oriented(TopAbs_FORWARD)); wires.More(); wires.Next()) {
    const TopoDS_Wire& old = TopoDS::Wire(wires.Value());
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    for (TopoDS_Iterator edges(old); edges.More(); edges.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.Value());
      const int index = chamfered.edge_index(edge);
      ++uses[index];
      const auto found = replacements.find(index);
      builder.Add(wire, found == replacements.end() ? TopoDS_Shape(edge)
                                                    : found->second.Oriented(edge.Orientation()));
    }
    wire.Orientation(old.Orientation());
    builder.Add(face, same ? wire : TopoDS::Wire(wire.Reversed()));
  }
  ShapeFix_Edge fix;
  for (const auto& [index, count] : uses) {
    const auto found = replacements.find(index);
    const TopoDS_Edge& edge = found == replacements.end() ? chamfered.edge(index) : found->second;
    fix.FixAddPCurve(edge, face, count > 1, kFit);
  }
  for (const auto& [index, count] : uses) {
    const auto found = replacements.find(index);
    fix.FixSameParameter(found == replacements.end() ? chamfered.edge(index) : found->second, face);
  }
  // A seam's two pcurves may come the wrong way round for the boundary.
  if (!BRepCheck_Analyzer(face).IsValid()) {
    for (const auto& [index, count] : uses) {
      const auto found = replacements.find(index);
      if (count < 2) {
        continue;
      }
      const TopoDS_Edge& seam = found == replacements.end() ? chamfered.edge(index) : found->second;
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom2d_Curve> forward =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(seam.Oriented(TopAbs_FORWARD)), face, first, last);
      const occ::handle<Geom2d_Curve> reversed =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(seam.Oriented(TopAbs_REVERSED)), face, first, last);
      if (!forward.IsNull() && !reversed.IsNull()) {
        builder.UpdateEdge(seam, reversed, forward, face, BRep_Tool::Tolerance(seam));
      }
    }
  }
  return TopoDS::Face(same ? face.Oriented(bevel.Orientation()) : face.Oriented(TopAbs::Reverse(bevel.Orientation())));
}

// The refusal of an asymmetric or curvature continuous fillet of a bevel's
// edge, `why` (mitcad#1612): the edge painted, named for agents only.
std::string unsupported_fillet(const Shape& body, int edge, const std::string& why) {
  const std::string& name = body.edge_name(edge);
  return edge_error(name, "unsupported: an asymmetric or curvature continuous fillet of an edge" + why,
                    "unsupported: an asymmetric or curvature continuous fillet of " + name + why);
}

} // namespace

ShapePtr blend_bevels(const std::string& feature, const Shape& body, const Shape& chamfered,
                      const std::map<std::string, BlendSection>& sections) {
  // The bevels and what bounds them.
  const std::string prefix = feature + ":fillet(";
  std::vector<Bevel> bevels;
  std::map<int, std::size_t> bevel_of_face;
  for (int f = 0; f < chamfered.face_count(); ++f) {
    for (const std::string& name : chamfered.face_names(f)) {
      const std::optional<std::string> edge_name = bevelled_edge(name, prefix);
      const auto kind = edge_name ? sections.find(*edge_name) : sections.end();
      if (kind == sections.end()) {
        continue; // not a bevel: a face of the body, or a rolling ball fillet's
      }
      const std::vector<int> edges = body.find_edges(*edge_name);
      if (edges.size() != 1) {
        throw std::runtime_error(edge_error(*edge_name, "a fillet's bevel has no edge it rounds",
                                            "a fillet's bevel has no edge " + *edge_name));
      }
      Bevel bevel;
      bevel.face = f;
      bevel.edge = edges.front();
      bevel.kind = kind->second;
      bevel_of_face[f] = bevels.size();
      bevels.push_back(bevel);
      break;
    }
  }
  for (Bevel& bevel : bevels) {
    const std::array<int, 2> sides = body.edge_faces(bevel.edge);
    if (sides[0] < 0 || sides[1] < 0 || sides[0] == sides[1]) {
      throw std::invalid_argument(unsupported_fillet(body, bevel.edge, ", which does not lie between two faces"));
    }
    std::set<int> seen;
    for (TopExp_Explorer it(chamfered.face(bevel.face), TopAbs_EDGE); it.More(); it.Next()) {
      const int edge = chamfered.edge_index(it.Current());
      if (!seen.insert(edge).second) {
        continue; // a seam, the second time
      }
      const std::array<int, 2> faces = chamfered.edge_faces(edge);
      const int other = faces[0] == bevel.face ? faces[1] : faces[0];
      if (other < 0) {
        throw std::runtime_error("a fillet's bevel has a free edge");
      }
      if (other == bevel.face) {
        bevel.seam = edge;
        bevel.ends.push_back(edge);
        continue;
      }
      const NameList& names = chamfered.face_names(other);
      const bool on_a = shares_name(names, body.face_names(sides[0]));
      const bool on_b = shares_name(names, body.face_names(sides[1]));
      if (on_a && !on_b && bevel.contact_a < 0) {
        bevel.contact_a = edge;
        bevel.face_a = other;
      } else if (on_b && !on_a && bevel.contact_b < 0) {
        bevel.contact_b = edge;
        bevel.face_b = other;
      } else {
        bevel.ends.push_back(edge);
      }
    }
    if (bevel.contact_a < 0 || bevel.contact_b < 0) {
      throw std::invalid_argument(unsupported_fillet(body, bevel.edge, " whose bevel does not run along both faces"));
    }
    if (bevel.seam >= 0 ? bevel.ends.size() != 1 : bevel.ends.size() != 2) {
      throw std::invalid_argument(unsupported_fillet(body, bevel.edge, " whose bevel does not have two ends"));
    }
  }

  // Cross-sections at the bevels' ends, shared where two bevels of a chain
  // meet: the curve from the end edge's first vertex to its last.
  std::map<int, occ::handle<Geom_BSplineCurve>> end_curves;
  std::map<int, gp_Pln> end_planes;
  std::map<int, TopoDS_Edge> replacements;
  ShapeBuild_ReShape reshape;
  for (const Bevel& bevel : bevels) {
    throw_if_cancelled();
    const TopoDS_Edge& contact_a = chamfered.edge(bevel.contact_a);
    const TopoDS_Edge& contact_b = chamfered.edge(bevel.contact_b);
    const TopoDS_Face& face_a = chamfered.face(bevel.face_a);
    const TopoDS_Face& face_b = chamfered.face(bevel.face_b);
    double t0 = 0.0;
    double t1 = 0.0;
    const occ::handle<Geom_Curve> spine = BRep_Tool::Curve(body.edge(bevel.edge), t0, t1);
    if (spine.IsNull()) {
      throw std::invalid_argument("unsupported: a fillet of an edge without a curve");
    }
    const auto along = [&](const gp_Pnt& p) {
      GeomAPI_ProjectPointOnCurve projection(p, spine, t0, t1);
      if (projection.NbPoints() == 0) {
        throw std::runtime_error("a fillet's cross-section is not along its edge");
      }
      return projection.LowerDistanceParameter();
    };
    std::vector<Placed> placed;
    for (int end : bevel.ends) {
      const TopoDS_Edge& edge = chamfered.edge(end);
      TopoDS_Vertex v1;
      TopoDS_Vertex v2;
      TopExp::Vertices(edge, v1, v2);
      const bool first_on_a = TopExp::FirstVertex(contact_a).IsSame(v1) || TopExp::LastVertex(contact_a).IsSame(v1);
      const TopoDS_Vertex& va = first_on_a ? v1 : v2;
      const TopoDS_Vertex& vb = first_on_a ? v2 : v1;
      const gp_Pnt a = end_point(contact_a, va);
      const gp_Pnt b = end_point(contact_b, vb);
      const double at = bevel.seam >= 0 ? t0 : along(mid(a, b));
      auto known = end_curves.find(end);
      if (known == end_curves.end()) {
        const std::array<int, 2> faces = chamfered.edge_faces(end);
        const int other = faces[0] == bevel.face ? faces[1] : faces[0];
        gp_Dir across;
        if (bevel_of_face.count(other) > 0) {
          // A joint of the chain or a closed bevel's seam: the plane through
          // the end edge closest to the one across the bevelled edge there.
          gp_Pnt p;
          gp_Vec tangent;
          spine->D1(bevel.seam >= 0 ? along(mid(a, b)) : at, p, tangent);
          const gp_Vec chord(a, b);
          gp_Vec normal = tangent - chord * (tangent.Dot(chord) / chord.SquareMagnitude());
          if (normal.Magnitude() < 1.0e-9) {
            throw std::runtime_error("a fillet's bevels meet along its edge");
          }
          across = gp_Dir(normal);
        } else {
          const std::optional<gp_Pln> plane = face_plane(chamfered.face(other));
          if (!plane) {
            throw std::invalid_argument(unsupported_fillet(body, bevel.edge, " that ends on a face that is not planar"));
          }
          across = plane->Axis().Direction();
        }
        occ::handle<Geom_BSplineCurve> curve = section_curve(across, a, face_a, b, face_b, bevel.kind);
        if (!first_on_a) {
          curve->Reverse();
        }
        known = end_curves.emplace(end, curve).first;
        end_planes.emplace(end, gp_Pln(a, across));
        const TopoDS_Edge replacement = BRepBuilderAPI_MakeEdge(curve, v1, v2).Edge();
        replacements[end] = replacement;
        reshape.Replace(edge.Oriented(TopAbs_FORWARD), replacement.Oriented(TopAbs_FORWARD));
      }
      occ::handle<Geom_BSplineCurve> curve = occ::down_cast<Geom_BSplineCurve>(known->second->Copy());
      if (curve->StartPoint().Distance(a) > curve->EndPoint().Distance(a)) {
        curve->Reverse();
      }
      placed.push_back({at, curve});
      if (bevel.seam >= 0) {
        // Round the closed edge from the seam back to it.
        const occ::handle<Geom_BSplineCurve> again = occ::down_cast<Geom_BSplineCurve>(curve->Copy());
        placed.push_back({t1, again});
      }
    }
    // Faces of revolution about the edge's axis, the ends in planes through
    // it: the end cross-section turned about the axis.
    std::optional<gp_Ax1> axis = common_axis({body.edge(bevel.edge), contact_a, contact_b});
    for (int end : bevel.ends) {
      const gp_Pln& plane = end_planes.at(end);
      if (axis && (std::abs(plane.Axis().Direction().Dot(axis->Direction())) > 1.0e-9 ||
                   plane.Distance(axis->Location()) > Precision::Confusion())) {
        axis.reset();
      }
    }
    occ::handle<Geom_Surface> surface;
    if (axis) {
      std::sort(placed.begin(), placed.end(), [](const Placed& x, const Placed& y) { return x.along < y.along; });
      const occ::handle<Geom_Surface> turned = new Geom_SurfaceOfRevolution(placed.front().curve, *axis);
      if (bevel.seam >= 0) {
        surface = turned;
      } else {
        // An arc: the patch between its ends (the edge's parameter is its
        // angle about the axis), not periodic, so the pcurves do not wrap.
        const double span = placed.back().along - placed.front().along;
        if (!(span > Precision::Angular())) {
          throw std::runtime_error("a fillet's arc has no length");
        }
        surface = GeomConvert::SurfaceToBSplineSurface(new Geom_RectangularTrimmedSurface(turned, 0.0, span, true));
      }
    } else {
      if (bevel.seam >= 0) {
        const double seam_at = along(placed.front().curve->Value(0.5));
        if (std::min(std::abs(seam_at - t0), std::abs(seam_at - t1)) > 1.0e-6 * std::max(1.0, t1 - t0)) {
          throw std::invalid_argument("unsupported: an asymmetric or curvature continuous fillet around a "
                                      "closed edge whose bevel's seam is not at the edge's vertex");
        }
      }
      // Cross-sections inside, in planes across the bevelled edge.
      const double turn = turning(spine, t0, t1);
      const int count =
          std::clamp(static_cast<int>(std::ceil(turn / kTurnPerSection)), kInnerSections, kMostSections);
      for (int k = 1; k <= count; ++k) {
        const double t = t0 + (t1 - t0) * k / (count + 1);
        gp_Pnt p;
        gp_Vec tangent;
        spine->D1(t, p, tangent);
        if (tangent.Magnitude() < 1.0e-12) {
          continue;
        }
        const gp_Pln plane(p, gp_Dir(tangent));
        const std::optional<gp_Pnt> a = crossing(contact_a, plane, p);
        const std::optional<gp_Pnt> b = crossing(contact_b, plane, p);
        if (!a || !b) {
          continue; // beyond an end that is not across the edge
        }
        placed.push_back({t, section_curve(gp_Dir(tangent), *a, face_a, *b, face_b, bevel.kind)});
      }
      std::sort(placed.begin(), placed.end(), [](const Placed& x, const Placed& y) { return x.along < y.along; });
      std::vector<occ::handle<Geom_Curve>> profiles;
      double last_along = -1.0e300;
      for (const Placed& section : placed) {
        if (section.along - last_along < 1.0e-9 * std::max(1.0, std::abs(t1 - t0))) {
          continue;
        }
        profiles.push_back(section.curve);
        last_along = section.along;
      }
      if (profiles.size() < 2) {
        throw std::runtime_error("a fillet's bevel is too short for its cross-sections");
      }
      const occ::handle<Geom_BSplineCurve> front = occ::down_cast<Geom_BSplineCurve>(profiles.front());
      gp_Pnt p;
      gp_Vec forward;
      spine->D1(placed.front().along, p, forward);
      const std::vector<occ::handle<Geom_Curve>> guides{edge_curve(contact_a, front->StartPoint(), forward),
                                                        edge_curve(contact_b, front->EndPoint(), forward)};
      surface = blend_surface(profiles, guides, false);
    }
    reshape.Replace(chamfered.face(bevel.face),
                    blend_face(surface, chamfered.face(bevel.face), chamfered, replacements));
  }
  const TopoDS_Shape replaced = reshape.Apply(chamfered.occt());
  // The faces the ends lie on take the curves: their pcurves.
  ShapeFix_Edge fix;
  for (TopExp_Explorer face(replaced, TopAbs_FACE); face.More(); face.Next()) {
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      fix.FixAddPCurve(TopoDS::Edge(edge.Current()), TopoDS::Face(face.Current()), false, kFit);
    }
  }
  FaceNamer namer(replaced);
  namer.carry(*reshape.History(), chamfered);
  namer.finish();
  if (!BRepCheck_Analyzer(namer.result(), true, true).IsValid()) {
    require_valid(namer.result(), "fillet"); // throws with the problem
  }
  return namer.shape();
}

namespace {

// How far a walked blend's contact line may lie from its face (mm): the
// walk's approximation.
constexpr double kOnFace = 1.0e-3;
// Points on the intersection of two blend surfaces: so many along it, and
// more where the curve through them strays from the surfaces by more than
// kMeetFit (mm).
constexpr int kMeetPoints = 32;
constexpr int kMoreMeetPoints = 96;
constexpr double kMeetFit = 1.0e-5;
// How closely a point common to the blend surfaces lies on each (mm).
constexpr double kOnSurfaces = 1.0e-6;
// The sine of the largest angle between a walked blend's normal and its
// contact face's at the contact line: the ball touches the face there
// (about 0.6 degrees, past the walk's approximation); a ball resting on an
// edge meets the face beside it at an angle.
constexpr double kTouchSine = 1.0e-2;

// The refusal of a weighted fillet of an edge, `why`: the edge painted,
// named for agents only.
std::string unsupported_weighted(const Shape& body, int edge, const std::string& why) {
  const std::string& name = body.edge_name(edge);
  return edge_error(name, "unsupported: a fillet with a tangency weight other than 1 of an edge" + why,
                    "unsupported: a fillet with a tangency weight other than 1 of " + name + why);
}

// A distance for an error's detail.
std::string number_text(double value) {
  char text[32];
  std::snprintf(text, sizeof text, "%.3g", value);
  return text;
}

// A walked blend's surface: the B-spline its walk approximated, its u
// across from one contact line to the other and v along the walk (as the
// geometry kernel stores walked rolling ball blends); null for others.
occ::handle<Geom_BSplineSurface> walked_surface(const TopoDS_Face& face) {
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  while (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
             occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  return occ::down_cast<Geom_BSplineSurface>(surface);
}

double distance_to(const occ::handle<Geom_Surface>& surface, const gp_Pnt& point) {
  GeomAPI_ProjectPointOnSurf projection(point, surface);
  return projection.NbPoints() == 0 ? 1.0e300 : projection.LowerDistance();
}

// The parameter of a curve's point nearest to `point` between `first` and
// `last` (its ends included) and how far it is.
std::pair<double, double> nearest_on(const occ::handle<Geom_Curve>& curve, double first, double last,
                                     const gp_Pnt& point) {
  double best = first;
  double distance = curve->Value(first).Distance(point);
  if (curve->Value(last).Distance(point) < distance) {
    best = last;
    distance = curve->Value(last).Distance(point);
  }
  GeomAPI_ProjectPointOnCurve projection(point, curve, first, last);
  if (projection.NbPoints() > 0 && projection.LowerDistance() < distance) {
    best = projection.LowerDistanceParameter();
    distance = projection.LowerDistance();
  }
  return {best, distance};
}

// Repeated projections onto one surface.
class Projector {
public:
  explicit Projector(const occ::handle<Geom_Surface>& surface) : m_surface(surface) {
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    surface->Bounds(u0, u1, v0, v1);
    init(u0, u1, v0, v1);
  }

  // A face's surface, within the face's parameters widened by a quarter of
  // their span each way (a period at most where the surface is periodic).
  explicit Projector(const TopoDS_Face& face) : m_surface(BRep_Tool::Surface(face)) {
    if (m_surface.IsNull()) {
      throw std::runtime_error("a face a fillet's blend is cut by has no surface");
    }
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const double du = 0.25 * (u1 - u0) + 1.0e-3;
    const double dv = 0.25 * (v1 - v0) + 1.0e-3;
    u0 -= du;
    u1 += du;
    v0 -= dv;
    v1 += dv;
    if (m_surface->IsUPeriodic() && u1 - u0 > m_surface->UPeriod()) {
      u1 = u0 + m_surface->UPeriod();
    }
    if (m_surface->IsVPeriodic() && v1 - v0 > m_surface->VPeriod()) {
      v1 = v0 + m_surface->VPeriod();
    }
    init(u0, u1, v0, v1);
  }

  // The surface's point nearest to `point` and its normal there.
  std::pair<gp_Pnt, gp_Dir> foot(const gp_Pnt& point) {
    m_projection.Perform(point);
    if (m_projection.NbPoints() == 0) {
      throw std::runtime_error("a point does not project onto a fillet's blend surface");
    }
    double u = 0.0;
    double v = 0.0;
    m_projection.LowerDistanceParameters(u, v);
    m_last_u = u;
    m_last_v = v;
    GeomLProp_SLProps props(m_surface, u, v, 1, Precision::Confusion());
    if (!props.IsNormalDefined()) {
      throw std::runtime_error("a fillet's blend surface has no normal where blends meet");
    }
    return {props.Value(), props.Normal()};
  }

  double distance(const gp_Pnt& point) { return foot(point).first.Distance(point); }

  // For an error's detail (mitcad#5042): how far `point` is from the
  // surface, and which end of the parameters the foot lies at when it lies
  // at one ("" inside: the surface reaches past the point's foot).
  std::string where(const gp_Pnt& point) {
    char text[160];
    double off = -1.0;
    try {
      off = distance(point);
    } catch (const std::bad_alloc&) {
      throw;
    } catch (const std::exception&) {
      return "no foot";
    }
    const double tu = 1.0e-7 * std::max(1.0, m_u1 - m_u0);
    const double tv = 1.0e-7 * std::max(1.0, m_v1 - m_v0);
    const char* end = m_last_u - m_u0 < tu   ? ", its foot at the surface's first u"
                      : m_u1 - m_last_u < tu ? ", its foot at the surface's last u"
                      : m_last_v - m_v0 < tv ? ", its foot at the surface's first v"
                      : m_v1 - m_last_v < tv ? ", its foot at the surface's last v"
                                             : "";
    std::snprintf(text, sizeof text, "%.3g mm off (u %.6g in [%.6g, %.6g], v %.6g in [%.6g, %.6g])%s", off, m_last_u,
                  m_u0, m_u1, m_last_v, m_v0, m_v1, end);
    return text;
  }

private:
  void init(double u0, double u1, double v0, double v1) {
    m_u0 = u0;
    m_u1 = u1;
    m_v0 = v0;
    m_v1 = v1;
    m_projection.Init(m_surface, u0, u1, v0, v1);
  }

  occ::handle<Geom_Surface> m_surface;
  GeomAPI_ProjectPointOnSurf m_projection;
  double m_u0 = 0.0;
  double m_u1 = 0.0;
  double m_v0 = 0.0;
  double m_v1 = 0.0;
  double m_last_u = 0.0;
  double m_last_v = 0.0;
};

// The point common to three planes, each through a point with a unit
// normal; none where they nearly share a line.
std::optional<gp_Pnt> on_planes(const std::array<gp_Pnt, 3>& points, const std::array<gp_Vec, 3>& normals) {
  const double det = normals[0].Dot(normals[1].Crossed(normals[2]));
  if (std::abs(det) < 1.0e-12) {
    return std::nullopt;
  }
  const double d0 = normals[0].Dot(gp_Vec(points[0].XYZ()));
  const double d1 = normals[1].Dot(gp_Vec(points[1].XYZ()));
  const double d2 = normals[2].Dot(gp_Vec(points[2].XYZ()));
  const gp_Vec y = (normals[1].Crossed(normals[2]) * d0 + normals[2].Crossed(normals[0]) * d1 +
                    normals[0].Crossed(normals[1]) * d2) /
                   det;
  return gp_Pnt(y.XYZ());
}

// The point on the surfaces (three, or two and `plane`) near `start`:
// Newton's steps over their tangent planes, each at most `reach` long.
// `place` names where for the error's detail ("the corner of …").
gp_Pnt common_point(const std::vector<Projector*>& surfaces, const std::optional<gp_Pln>& plane, gp_Pnt x,
                    double reach, const std::string& place) {
  constexpr int kSteps = 60;
  const gp_Pnt start = x;
  double last_move = 0.0;
  int steps = 0;
  for (int step = 0; step < kSteps; ++step) {
    steps = step + 1;
    std::array<gp_Pnt, 3> points;
    std::array<gp_Vec, 3> normals;
    for (std::size_t i = 0; i < surfaces.size() && i < 3; ++i) {
      const auto [p, n] = surfaces[i]->foot(x);
      points[i] = p;
      normals[i] = gp_Vec(n);
    }
    if (plane) {
      points[2] = plane->Location();
      normals[2] = gp_Vec(plane->Axis().Direction());
    }
    const std::optional<gp_Pnt> y = on_planes(points, normals);
    if (!y) {
      throw std::runtime_error("fillet blends meet tangentially where they are cut by one another");
    }
    const double moved = x.Distance(*y);
    x = moved > reach ? x.Translated(gp_Vec(x, *y) * (reach / moved)) : *y;
    last_move = moved;
    if (moved < 0.01 * kOnSurfaces) {
      break;
    }
  }
  for (Projector* surface : surfaces) {
    if (surface->distance(x) > kOnSurfaces) {
      // Where each surface is from the point the steps ended at (the
      // error's place), and whether one ends short of it (mitcad#5042).
      std::string detail = "fillet blends do not meet at " + place + ": after " + std::to_string(steps) +
                           " steps (the last " + number_text(last_move) + " mm long, " +
                           number_text(start.Distance(x)) + " mm from the rolling ball's point) the point lies";
      for (std::size_t i = 0; i < surfaces.size(); ++i) {
        detail += (i == 0 ? " " : "; ") + std::string("surface ") + std::to_string(i + 1) + " " +
                  surfaces[i]->where(x);
      }
      if (plane) {
        detail += "; the plane across the cut " + number_text(plane->Distance(x)) + " mm off";
      }
      throw std::runtime_error(placed_error("fillet blends do not meet where they are cut by one another", detail,
                                            {point_place(x)}));
    }
  }
  return x;
}

// The intersection of two blend surfaces from `from` to `to` (points of
// both): points in planes across the chord between them, found from the
// rolling ball blends' edge `old` (forward, from its first vertex to its
// last, which `from` and `to` take the place of), with `count` points, and
// how far the curve through them strays from the surfaces. `place` names
// the cut for an error's detail.
std::pair<occ::handle<Geom_BSplineCurve>, double> meet_curve(Projector& one, Projector& two, const gp_Pnt& from,
                                                             const gp_Pnt& to, const TopoDS_Edge& old, int count,
                                                             const std::string& place) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> before = BRep_Tool::Curve(old, first, last);
  if (before.IsNull()) {
    throw std::runtime_error("an edge between fillet blends has no curve");
  }
  const gp_Vec chord(from, to);
  const double length = chord.Magnitude();
  if (length < Precision::Confusion()) {
    throw std::runtime_error("fillet blends meet in an edge of no length");
  }
  const gp_Pnt old_from = before->Value(first);
  const gp_Vec old_chord(old_from, before->Value(last));
  std::vector<gp_Pnt> points{from};
  for (int k = 1; k < count; ++k) {
    const double s = static_cast<double>(k) / count;
    const gp_Pnt on_chord = from.Translated(chord * s);
    const gp_Vec offset(old_from.Translated(old_chord * s), before->Value(first + (last - first) * s));
    const gp_Pln plane(on_chord, gp_Dir(chord));
    points.push_back(common_point({&one, &two}, plane, on_chord.Translated(offset), 0.25 * length,
                                  place + ", point " + std::to_string(k) + " of " + std::to_string(count) + " along " +
                                      number_text(length) + " mm"));
  }
  points.push_back(to);
  const int n = static_cast<int>(points.size());
  occ::handle<NCollection_HArray1<gp_Pnt>> poles = new NCollection_HArray1<gp_Pnt>(1, n);
  occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, n);
  double run = 0.0;
  for (int i = 0; i < n; ++i) {
    if (i > 0) {
      const double step = points[static_cast<std::size_t>(i)].Distance(points[static_cast<std::size_t>(i) - 1]);
      if (step < Precision::Confusion()) {
        throw std::runtime_error("an edge between fillet blends folds back");
      }
      run += step;
    }
    poles->SetValue(i + 1, points[static_cast<std::size_t>(i)]);
    at->SetValue(i + 1, run);
  }
  GeomAPI_Interpolate interpolate(poles, at, false, Precision::Confusion());
  interpolate.Perform();
  if (!interpolate.IsDone()) {
    throw std::runtime_error("an edge between fillet blends could not be made");
  }
  const occ::handle<Geom_BSplineCurve> curve = interpolate.Curve();
  double strays = 0.0;
  for (int i = 1; i < n; ++i) {
    const gp_Pnt middle = curve->Value((at->Value(i) + at->Value(i + 1)) / 2);
    strays = std::max({strays, one.distance(middle), two.distance(middle)});
  }
  return {curve, strays};
}

// Whether a walked blend meets `face` tangentially at `point` of its side
// at `u` (`side`, that side's curve over the walk's v0 to v1): the ball
// touches the face there, the two normals within kTouchSine of one line.
// A ball resting on an edge (the geometry kernel's rounding past a narrow
// face's far edge) meets the face beside it at an angle.
bool touches(const occ::handle<Geom_BSplineSurface>& walked, double u, const occ::handle<Geom_Curve>& side,
             double v0, double v1, const gp_Pnt& point, const TopoDS_Face& face) {
  const double v = nearest_on(side, v0, v1, point).first;
  GeomLProp_SLProps blend(occ::handle<Geom_Surface>(walked), u, v, 1, Precision::Confusion());
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (!blend.IsNormalDefined() || surface.IsNull()) {
    return false;
  }
  GeomAPI_ProjectPointOnSurf projection(point, surface);
  if (projection.NbPoints() == 0) {
    return false;
  }
  double fu = 0.0;
  double fv = 0.0;
  projection.LowerDistanceParameters(fu, fv);
  GeomLProp_SLProps on_face(surface, fu, fv, 1, Precision::Confusion());
  if (!on_face.IsNormalDefined()) {
    return false;
  }
  return gp_Vec(blend.Normal()).Crossed(gp_Vec(on_face.Normal())).Magnitude() <= kTouchSine;
}

// How far an edge's curve on a face strays from its own curve, at most
// (sampled; -1 where either curve is missing).
double strays_on(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  double pfirst = 0.0;
  double plast = 0.0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, pfirst, plast);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (curve.IsNull() || pcurve.IsNull() || surface.IsNull()) {
    return -1.0;
  }
  constexpr int kSamples = 32;
  double worst = 0.0;
  for (int i = 0; i <= kSamples; ++i) {
    const gp_Pnt2d uv = pcurve->Value(pfirst + (plast - pfirst) * i / kSamples);
    const gp_Pnt on_face = surface->Value(uv.X(), uv.Y());
    worst = std::max(worst, curve->Value(first + (last - first) * i / kSamples).Distance(on_face));
  }
  return worst;
}

std::string status_words(const BRepCheck_Status status) {
  std::ostringstream text;
  BRepCheck::Print(status, text);
  std::string words = text.str();
  while (!words.empty() && std::isspace(static_cast<unsigned char>(words.back()))) {
    words.pop_back();
  }
  return words;
}

// (MITCAD_DRESSUP_TRACE, mitcad#5042) The rolled body's edges and vertices
// as the re-cut found them: each edge's curve, range and tolerance and its
// curves on its faces' surfaces, each vertex's tolerance. The edges the
// re-cut keeps are shared with the rolled body and changed in place where
// a curve on a new blend surface is added and measured, so that a re-cut
// that comes out invalid tells what it changed on a face it did not build.
struct PcurveBefore {
  occ::handle<Geom_Surface> surface;
  occ::handle<Geom2d_Curve> curve;
  double first = 0.0;
  double last = 0.0;
};
struct EdgeBefore {
  occ::handle<Geom_Curve> curve;
  double first = 0.0;
  double last = 0.0;
  double tolerance = 0.0;
  std::vector<PcurveBefore> on;
};
struct RolledBefore {
  std::map<int, EdgeBefore> edges;
  std::map<int, double> vertices;
};

RolledBefore rolled_before(const Shape& rolled) {
  RolledBefore before;
  for (int e = 0; e < rolled.edge_count(); ++e) {
    const TopoDS_Edge edge = TopoDS::Edge(rolled.edge(e).Oriented(TopAbs_FORWARD));
    EdgeBefore& was = before.edges[e];
    was.curve = BRep_Tool::Curve(edge, was.first, was.last);
    was.tolerance = BRep_Tool::Tolerance(edge);
    for (const int face : rolled.edge_faces(e)) {
      if (face < 0) {
        continue;
      }
      PcurveBefore on;
      on.surface = BRep_Tool::Surface(rolled.face(face));
      bool stored = false;
      on.curve = BRep_Tool::CurveOnSurface(edge, rolled.face(face), on.first, on.last, &stored);
      if (!stored) {
        on.curve.Nullify(); // a plane's, made anew each time it is asked for
      }
      was.on.push_back(on);
    }
  }
  for (int v = 0; v < rolled.vertex_count(); ++v) {
    before.vertices[v] = BRep_Tool::Tolerance(TopoDS::Vertex(rolled.vertex(v)));
  }
  return before;
}

// (mitcad#5042) The faults OCCT's checker finds in a face checked alone
// (the face, its wires, edges and vertices on it), each in words; none
// where it finds none, "refused" where it names no status.
std::set<std::string> face_fault_set(const TopoDS_Face& face) {
  const BRepCheck_Analyzer analyzer(face, true, true);
  std::set<std::string> found;
  if (analyzer.IsValid()) {
    return found;
  }
  const auto add = [&](const TopoDS_Shape& part, bool on_face) {
    const occ::handle<BRepCheck_Result>& checked = analyzer.Result(part);
    if (checked.IsNull() || (on_face && !checked->IsStatusOnShape(face))) {
      return;
    }
    for (const BRepCheck_Status status : on_face ? checked->StatusOnShape(face) : checked->Status()) {
      if (status != BRepCheck_NoError) {
        found.insert(status_words(status));
      }
    }
  };
  add(face, false);
  for (TopExp_Explorer it(face, TopAbs_WIRE); it.More(); it.Next()) {
    add(it.Current(), true);
  }
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    add(it.Current(), false);
    add(it.Current(), true);
  }
  for (TopExp_Explorer it(face, TopAbs_VERTEX); it.More(); it.Next()) {
    add(it.Current(), false);
    add(it.Current(), true);
  }
  if (found.empty()) {
    found.insert("refused");
  }
  return found;
}

// (MITCAD_DRESSUP_TRACE) face_fault_set in words; empty where the checker
// finds none.
std::string face_faults(const TopoDS_Face& face) {
  std::string words;
  for (const std::string& one : face_fault_set(face)) {
    words += (words.empty() ? "" : ", ") + one;
  }
  return words;
}

// The widest tolerance of a face's vertices (mm).
double widest_vertex(const TopoDS_Shape& face) {
  double widest = 0.0;
  for (TopExp_Explorer it(face, TopAbs_VERTEX); it.More(); it.Next()) {
    widest = std::max(widest, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  return widest;
}

// The number of edges of a face.
int edges_of(const TopoDS_Shape& face) {
  ShapeMap edges;
  TopExp::MapShapes(face, TopAbs_EDGE, edges);
  return edges.Extent();
}

// (MITCAD_DRESSUP_TRACE, mitcad#5074) Where a re-cut with the conics comes
// out invalid: a `dressup-trace: conic re-cut:` line for each face the
// checker refuses and each edge it refuses in a face, with the face's kind
// (a new blend surface, a plane, a cylinder, another), the edge's part (an
// end's conic or a seam, a cut between surfaces, an edge to a moved corner,
// one kept as the rolling ball's) and how far its curve on the face strays
// from its own curve against its tolerance, so that a re-cut that fails
// names what to mend. (mitcad#5042) A face the checker calls unorientable
// was refused for one of its wires: each refused wire's status, the face of
// the rolled body it bounds (by its surface), where it crosses itself the
// two edges that cross, its vertices the checker refuses on the face, and
// each of its edges: its part, what the re-cut changed on it against
// `before` (its curve or range, its curve on the face, its tolerance and
// its vertices'), and the gap on the face to the next edge against their
// vertex's tolerance. Each refused face the rolled body has is looked up
// by its names in the rounding's input (`body`): refused there too (the
// faults the stored body brought) or not (the rolling ball's), with the
// widest tolerance of its vertices and its edges there and here.
void trace_invalid_recut(const TopoDS_Shape& result, const std::vector<occ::handle<Geom_Surface>>& blends,
                         const std::map<int, TopoDS_Edge>& replacements, const std::set<int>& cuts,
                         const Shape& rolled, const RolledBefore& before, const Shape& body) {
  const BRepCheck_Analyzer analyzer(result, true, true);
  const auto face_kind = [&](const TopoDS_Face& face) -> std::string {
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    for (const occ::handle<Geom_Surface>& blend : blends) {
      if (!surface.IsNull() && surface == blend) {
        return "a new blend surface";
      }
    }
    const BRepAdaptor_Surface adaptor(face, false);
    switch (adaptor.GetType()) {
    case GeomAbs_Plane:
      return "a plane";
    case GeomAbs_Cylinder:
      return "a cylinder";
    default:
      return "another surface";
    }
  };
  const auto edge_part = [&](const TopoDS_Shape& edge) -> std::string {
    for (const auto& [index, made] : replacements) {
      if (made.IsSame(edge)) {
        return cuts.count(index) > 0 ? "a cut between surfaces"
                                     : "an end's conic, a seam or an edge to a moved corner";
      }
    }
    return "kept as the rolling ball's";
  };
  // The face of the rolled body on the same surface, for a trace line.
  const auto rolled_face = [&](const TopoDS_Face& face) -> std::string {
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    for (int f = 0; f < rolled.face_count(); ++f) {
      if (!surface.IsNull() && BRep_Tool::Surface(rolled.face(f)) == surface) {
        const NameList& names = rolled.face_names(f);
        return "#" + std::to_string(f) + " " + (names.empty() ? std::string("no name") : names.front());
      }
    }
    return "a face the rolled body does not have";
  };
  // The same face in the rounding's input, by the rolled face's names.
  const auto in_input = [&](const TopoDS_Face& face) -> std::string {
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    int index = -1;
    for (int f = 0; f < rolled.face_count() && index < 0; ++f) {
      if (!surface.IsNull() && BRep_Tool::Surface(rolled.face(f)) == surface) {
        index = f;
      }
    }
    if (index < 0 || rolled.face_names(index).empty()) {
      return "not looked up in the rounding's input (no name)";
    }
    const NameList& names = rolled.face_names(index);
    for (int f = 0; f < body.face_count(); ++f) {
      bool named = false;
      for (const std::string& name : body.face_names(f)) {
        named = named || std::find(names.begin(), names.end(), name) != names.end();
      }
      if (!named) {
        continue;
      }
      const TopoDS_Face& there = body.face(f);
      const std::string faults = face_faults(there);
      return std::string(faults.empty() ? "found valid there" : "refused there too (" + faults + ")") +
             ", the widest tolerance of its vertices there " + number_text(widest_vertex(there)) + " mm, here " +
             number_text(widest_vertex(face)) + " mm, its edges there " + std::to_string(edges_of(there)) +
             ", here " + std::to_string(edges_of(face));
    }
    return "none of its names in the rounding's input";
  };
  // A curve's parameter, to the digits that tell a changed range.
  const auto parameter_text = [](double value) {
    char text[32];
    std::snprintf(text, sizeof text, "%.9g", value);
    return std::string(text);
  };
  // What the re-cut changed on an edge of a face against `before`.
  const auto changed =[&](const TopoDS_Edge& edge, const TopoDS_Face& face) -> std::string {
    const int index = rolled.edge_index(edge);
    const auto was = index < 0 ? before.edges.end() : before.edges.find(index);
    if (was == before.edges.end()) {
      return "new";
    }
    std::string words;
    const auto add = [&](const std::string& what) { words += (words.empty() ? "" : ", ") + what; };
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve =
        BRep_Tool::Curve(TopoDS::Edge(edge.Oriented(TopAbs_FORWARD)), first, last);
    if (curve != was->second.curve) {
      add("its curve replaced");
    }
    if (first != was->second.first || last != was->second.last) {
      add("its range from [" + parameter_text(was->second.first) + ", " + parameter_text(was->second.last) +
          "] to [" + parameter_text(first) + ", " + parameter_text(last) + "]");
    }
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    for (const PcurveBefore& on : was->second.on) {
      if (on.surface != surface) {
        continue;
      }
      double pfirst = 0.0;
      double plast = 0.0;
      bool stored = false;
      const occ::handle<Geom2d_Curve> pcurve =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Oriented(TopAbs_FORWARD)), face, pfirst, plast, &stored);
      if (!stored) {
        if (!on.curve.IsNull()) {
          add("its stored curve on the face gone");
        }
      } else if (pcurve != on.curve) {
        add("its curve on the face replaced");
      } else if (pfirst != on.first || plast != on.last) {
        add("its range on the face from [" + parameter_text(on.first) + ", " + parameter_text(on.last) + "] to [" +
            parameter_text(pfirst) + ", " + parameter_text(plast) + "]");
      }
    }
    const double tolerance = BRep_Tool::Tolerance(edge);
    if (tolerance != was->second.tolerance) {
      add("its tolerance from " + number_text(was->second.tolerance) + " to " + number_text(tolerance) + " mm");
    }
    TopoDS_Vertex ends[2];
    TopExp::Vertices(edge, ends[0], ends[1]);
    for (const TopoDS_Vertex& end : ends) {
      const int vertex = end.IsNull() ? -1 : rolled.vertex_index(end);
      const auto tolerance_was = before.vertices.find(vertex);
      if (vertex < 0) {
        add("a vertex the rolled body does not have");
      } else if (tolerance_was != before.vertices.end() && BRep_Tool::Tolerance(end) != tolerance_was->second) {
        add("a vertex's tolerance from " + number_text(tolerance_was->second) + " to " +
            number_text(BRep_Tool::Tolerance(end)) + " mm");
      }
    }
    return words.empty() ? "unchanged" : words;
  };
  // The gap on a face from an oriented edge's end to the next one's start.
  const auto gap = [](const TopoDS_Edge& edge, const TopoDS_Edge& next, const TopoDS_Face& face) -> double {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> one = BRep_Tool::CurveOnSurface(edge, face, first, last);
    double next_first = 0.0;
    double next_last = 0.0;
    const occ::handle<Geom2d_Curve> two = BRep_Tool::CurveOnSurface(next, face, next_first, next_last);
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    if (one.IsNull() || two.IsNull() || surface.IsNull()) {
      return -1.0;
    }
    const gp_Pnt2d end = one->Value(edge.Orientation() == TopAbs_REVERSED ? first : last);
    const gp_Pnt2d start = two->Value(next.Orientation() == TopAbs_REVERSED ? next_last : next_first);
    return surface->Value(end.X(), end.Y()).Distance(surface->Value(start.X(), start.Y()));
  };
  int lines = 0;
  constexpr int kMostLines = 80;
  for (TopExp_Explorer it(result, TopAbs_FACE); it.More() && lines < kMostLines; it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const occ::handle<BRepCheck_Result>& own = analyzer.Result(face);
    bool refused = false;
    if (!own.IsNull()) {
      for (const BRepCheck_Status status : own->Status()) {
        if (status != BRepCheck_NoError && lines < kMostLines) {
          trace_line("conic re-cut: face on " + face_kind(face) + ": " + status_words(status));
          ++lines;
          refused = true;
        }
      }
    }
    if (refused && lines < kMostLines) {
      std::fprintf(stderr, "dressup-trace: conic re-cut: the face on %s (%s of the rolled body) in the rounding's "
                   "input: %s\n",
                   face_kind(face).c_str(), rolled_face(face).c_str(), in_input(face).c_str());
      ++lines;
    }
    for (TopoDS_Iterator w(face); refused && w.More() && lines < kMostLines; w.Next()) {
      if (w.Value().ShapeType() != TopAbs_WIRE) {
        continue;
      }
      const TopoDS_Wire& wire = TopoDS::Wire(w.Value());
      const occ::handle<BRepCheck_Result>& wire_checked = analyzer.Result(wire);
      std::string statuses;
      bool crosses = false;
      if (!wire_checked.IsNull() && wire_checked->IsStatusOnShape(face)) {
        for (const BRepCheck_Status status : wire_checked->StatusOnShape(face)) {
          if (status != BRepCheck_NoError) {
            statuses += (statuses.empty() ? "" : ", ") + status_words(status);
            crosses = crosses || status == BRepCheck_SelfIntersectingWire;
          }
        }
      }
      if (statuses.empty()) {
        continue;
      }
      std::vector<TopoDS_Edge> edges;
      for (TopoDS_Iterator e(wire); e.More(); e.Next()) {
        if (e.Value().ShapeType() == TopAbs_EDGE) {
          edges.push_back(TopoDS::Edge(e.Value()));
        }
      }
      const auto place = [&](const TopoDS_Edge& edge) -> std::string {
        for (std::size_t i = 0; i < edges.size(); ++i) {
          if (edges[i].IsSame(edge)) {
            return std::to_string(i + 1);
          }
        }
        return "none";
      };
      std::string crossing;
      if (crosses) {
        try {
          OCC_CATCH_SIGNALS
          const occ::handle<BRepCheck_Wire> again = new BRepCheck_Wire(wire);
          TopoDS_Edge one;
          TopoDS_Edge two;
          again->SelfIntersect(face, one, two, false);
          crossing = "; it crosses itself where its edges numbered " + place(one) + " and " + place(two) + " cross";
        } catch (const std::exception&) { // (Standard_Failure too)
        }
      }
      std::fprintf(stderr, "dressup-trace: conic re-cut: a wire of the face on %s (%s of the rolled body): %s%s\n",
                   face_kind(face).c_str(), rolled_face(face).c_str(), statuses.c_str(), crossing.c_str());
      ++lines;
      for (TopExp_Explorer v(wire, TopAbs_VERTEX); v.More() && lines < kMostLines; v.Next()) {
        const occ::handle<BRepCheck_Result>& vertex_checked = analyzer.Result(v.Current());
        if (vertex_checked.IsNull() || !vertex_checked->IsStatusOnShape(face)) {
          continue;
        }
        for (const BRepCheck_Status status : vertex_checked->StatusOnShape(face)) {
          if (status != BRepCheck_NoError && lines < kMostLines) {
            std::fprintf(stderr, "dressup-trace: conic re-cut:   a vertex of it: %s, its tolerance %s mm\n",
                         status_words(status).c_str(),
                         number_text(BRep_Tool::Tolerance(TopoDS::Vertex(v.Current()))).c_str());
            ++lines;
          }
        }
      }
      for (std::size_t i = 0; i < edges.size() && lines < kMostLines; ++i) {
        const TopoDS_Edge& edge = edges[i];
        const TopoDS_Edge& next = edges[(i + 1) % edges.size()];
        const TopoDS_Vertex end = TopExp::LastVertex(edge, true);
        const TopoDS_Vertex start = TopExp::FirstVertex(next, true);
        const std::string vertex = end.IsNull() || start.IsNull() || !end.IsSame(start)
                                       ? "not through one vertex"
                                       : "its vertex's tolerance " + number_text(BRep_Tool::Tolerance(end)) + " mm";
        std::fprintf(stderr,
                     "dressup-trace: conic re-cut:   its edge %zu of %zu (%s): %s; to the next %s mm on the face, "
                     "%s\n",
                     i + 1, edges.size(), edge_part(edge).c_str(), changed(edge, face).c_str(),
                     number_text(gap(edge, next, face)).c_str(), vertex.c_str());
        ++lines;
      }
    }
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More() && lines < kMostLines; e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      const occ::handle<BRepCheck_Result>& checked = analyzer.Result(edge);
      if (checked.IsNull() || !checked->IsStatusOnShape(face)) {
        continue;
      }
      for (const BRepCheck_Status status : checked->StatusOnShape(face)) {
        if (status != BRepCheck_NoError && lines < kMostLines) {
          char sizes[96];
          std::snprintf(sizes, sizeof sizes, "its curve on the face %.3g mm off, its tolerance %.3g mm",
                        strays_on(edge, face), BRep_Tool::Tolerance(edge));
          trace_line("conic re-cut: edge " + edge_part(edge) + " in a face on " + face_kind(face) + ": " +
                     status_words(status) + ", " + sizes);
          ++lines;
        }
      }
    }
  }
}

// (MITCAD_DRESSUP_TRACE, mitcad#5042) A face of the rolled body for a
// trace line: its index, its surface's kind, its first name (or none) and
// the faces it shares an edge with.
std::string traced_face(const Shape& rolled, int face) {
  if (face < 0 || face >= rolled.face_count()) {
    return "#" + std::to_string(face) + " (none)";
  }
  const TopoDS_Face& shape = rolled.face(face);
  std::string kind;
  switch (BRepAdaptor_Surface(shape, false).GetType()) {
  case GeomAbs_Plane:
    kind = "plane";
    break;
  case GeomAbs_Cylinder:
    kind = "cylinder";
    break;
  case GeomAbs_Torus:
    kind = "torus";
    break;
  case GeomAbs_Sphere:
    kind = "sphere";
    break;
  case GeomAbs_BSplineSurface:
    kind = "B-spline";
    break;
  default:
    kind = "other";
    break;
  }
  const NameList& names = rolled.face_names(face);
  std::string text = "#" + std::to_string(face) + " " + kind + " " + (names.empty() ? "no name" : names.front());
  std::set<int> next;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    const int edge = rolled.edge_index(it.Current());
    if (edge < 0) {
      continue;
    }
    for (const int other : rolled.edge_faces(edge)) {
      if (other >= 0 && other != face) {
        next.insert(other);
      }
    }
  }
  text += ", beside";
  for (const int other : next) {
    text += " #" + std::to_string(other);
  }
  return text;
}

// The point of a face's surface nearest to `point` and the face's normal
// there (out of its material); none where it does not project.
std::optional<std::pair<gp_Pnt, gp_Dir>> face_foot(const TopoDS_Face& face, const gp_Pnt& point) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return std::nullopt;
  }
  GeomAPI_ProjectPointOnSurf projection(point, surface);
  if (projection.NbPoints() == 0) {
    return std::nullopt;
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  GeomLProp_SLProps props(surface, u, v, 1, Precision::Confusion());
  if (!props.IsNormalDefined()) {
    return std::nullopt;
  }
  return std::make_pair(props.Value(), face.Orientation() == TopAbs_REVERSED ? props.Normal().Reversed()
                                                                             : props.Normal());
}

// A place the rolling ball rolls on to past an open end of its walk: its
// contact points on faces A and B and its centre.
struct RolledOn {
  gp_Pnt a;
  gp_Pnt b;
  gp_Pnt centre;
};

// The rolling ball at two contacts: its centre where the faces' normals
// there meet (the middle of their nearest points) and the signed distances
// along them.
struct Ball {
  gp_Pnt centre;
  double along_a = 0.0;
  double along_b = 0.0;
};

// The ball touching face A at `pa` and face B at `pb`; none where the
// normals there do not meet within kOnFace.
std::optional<Ball> ball_at(const TopoDS_Face& face_a, const TopoDS_Face& face_b, const gp_Pnt& pa,
                            const gp_Pnt& pb) {
  const auto fa = face_foot(face_a, pa);
  const auto fb = face_foot(face_b, pb);
  if (!fa || !fb) {
    return std::nullopt;
  }
  const gp_Vec na(fa->second);
  const gp_Vec nb(fb->second);
  const gp_Vec w(pb, pa);
  const double d = na.Dot(nb);
  const double denom = 1.0 - d * d;
  if (denom < 1.0e-8) {
    return std::nullopt;
  }
  const double wa = na.Dot(w);
  const double wb = nb.Dot(w);
  const double s = (d * wb - wa) / denom;
  const double t = (wb - d * wa) / denom;
  const gp_Pnt on_a = pa.Translated(na * s);
  const gp_Pnt on_b = pb.Translated(nb * t);
  if (on_a.Distance(on_b) > kOnFace) {
    return std::nullopt;
  }
  return Ball{gp_Pnt((on_a.XYZ() + on_b.XYZ()) / 2.0), s, t};
}

// Whether a curve runs straight from `from` to `to`: sampled points within
// Precision::Confusion() of its chord there.
bool runs_straight(const occ::handle<Geom_Curve>& curve, double from, double to) {
  const gp_Pnt start = curve->Value(from);
  const gp_Vec chord(start, curve->Value(to));
  const double length = chord.Magnitude();
  if (length < Precision::Confusion()) {
    return false;
  }
  constexpr int kSamples = 8;
  for (int k = 1; k < kSamples; ++k) {
    const gp_Vec there(start, curve->Value(from + (to - from) * k / kSamples));
    if (there.Crossed(chord).Magnitude() / length > Precision::Confusion()) {
      return false;
    }
  }
  return true;
}

// How far the ball's distances from the faces may differ between the tip of
// a walk's straight end piece and its start for the tip to be a contact.
constexpr double kSameBall = 1.0e-4;

// Where the ball's contacts end on a walked surface, at the start of its
// walk or its end, a parameter along the walk (mitcad#6842). Where both
// contacts leave their faces at an end, the kernel ends the surface with a
// straight piece past its last section (ChFi3d_Builder::StoreData,
// GeomLib::ExtendSurfByLength with continuity 1): both sides go on along
// their tangents, from a knot of the walk at which the surface goes on only
// tangentially. Round a curved edge the piece leaves the contacts, so at its
// tip the normals do not meet, or they meet at another distance than the
// ball's radius: the contacts end at that knot. Along a straight edge the
// tip is a contact as every point before it, and the walk ends there. Only
// knots on the end's own side of `middle` count.
double contacts_end(const occ::handle<Geom_BSplineSurface>& walked, const occ::handle<Geom_Curve>& guide_a,
                    const occ::handle<Geom_Curve>& guide_b, const TopoDS_Face& face_a, const TopoDS_Face& face_b,
                    double middle, bool at_start) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  walked->Bounds(u0, u1, v0, v1);
  double end = at_start ? v0 : v1;
  if (walked->IsVPeriodic()) {
    return end;
  }
  const int first = walked->FirstVKnotIndex();
  const int last = walked->LastVKnotIndex();
  std::optional<Ball> ball = ball_at(face_a, face_b, guide_a->Value(end), guide_b->Value(end));
  for (int k = at_start ? first + 1 : last - 1; k > first && k < last; k += at_start ? 1 : -1) {
    const double knot = walked->VKnot(k);
    if ((at_start ? knot >= middle : knot <= middle) || walked->VDegree() - walked->VMultiplicity(k) >= 2 ||
        !runs_straight(guide_a, knot, end) || !runs_straight(guide_b, knot, end)) {
      break;
    }
    const std::optional<Ball> there = ball_at(face_a, face_b, guide_a->Value(knot), guide_b->Value(knot));
    if (ball && there && std::abs(ball->along_a - there->along_a) <= kSameBall &&
        std::abs(ball->along_b - there->along_b) <= kSameBall) {
      break; // (the piece keeps to the contacts)
    }
    end = knot;
    ball = there;
  }
  return end;
}

// How far the ball rolls on past an open end of its walk, in steps of its
// radius (mitcad#5042).
constexpr int kRollOnSteps = 4;
// The most steps it takes besides them along the straight piece the kernel
// ends the walk with (mitcad#6842).
constexpr int kMostStepsAlongPiece = 8;

// The rolling ball rolled on past the end of its walk where its contacts
// are `a` and `b` (`a_in` and `b_in` a little inside the walk give the way
// out), by kRollOnSteps times its radius (mitcad#5042) and before that by
// `along_piece`, the length of the kernel's straight piece past the
// contacts (mitcad#6842; 0 without one), in even steps. Each place is
// exact: the centre at the ball's distance from both faces (Newton's steps
// over their tangent planes moved out by it) in the plane across the
// centre's path. Fewer places where a step does not converge, a face's
// surface ends, the contacts close up or the path turns back; none where
// the end's centre is not found (the faces' normals there do not meet).
std::vector<RolledOn> roll_on(const TopoDS_Face& face_a, const TopoDS_Face& face_b, const gp_Pnt& a, const gp_Pnt& b,
                              const gp_Pnt& a_in, const gp_Pnt& b_in, double along_piece) {
  std::vector<RolledOn> places;
  const std::optional<Ball> end = ball_at(face_a, face_b, a, b);
  const std::optional<Ball> inside = ball_at(face_a, face_b, a_in, b_in);
  if (!end || !inside) {
    return places;
  }
  const double radius = 0.5 * (std::abs(end->along_a) + std::abs(end->along_b));
  const double width = a.Distance(b);
  gp_Vec way(inside->centre, end->centre);
  if (radius < Precision::Confusion() || way.Magnitude() < 1.0e-9) {
    return places;
  }
  int count = kRollOnSteps;
  if (along_piece > Precision::Confusion()) {
    count += static_cast<int>(
        std::clamp(std::ceil(along_piece / radius), 1.0, static_cast<double>(kMostStepsAlongPiece)));
  }
  const double stride = (along_piece + kRollOnSteps * radius) / count;
  gp_Dir dir(way);
  gp_Pnt centre = end->centre;
  constexpr int kSteps = 40;
  for (int k = 0; k < count; ++k) {
    const gp_Pnt guess = centre.Translated(gp_Vec(dir) * stride);
    gp_Pnt c = guess;
    bool converged = false;
    for (int step = 0; step < kSteps; ++step) {
      const auto fa = face_foot(face_a, c);
      const auto fb = face_foot(face_b, c);
      if (!fa || !fb) {
        break;
      }
      const std::array<gp_Pnt, 3> points{fa->first.Translated(gp_Vec(fa->second) * end->along_a),
                                         fb->first.Translated(gp_Vec(fb->second) * end->along_b), guess};
      const std::array<gp_Vec, 3> normals{gp_Vec(fa->second), gp_Vec(fb->second), gp_Vec(dir)};
      const std::optional<gp_Pnt> y = on_planes(points, normals);
      if (!y) {
        break;
      }
      const double moved = c.Distance(*y);
      c = *y;
      if (moved < 0.01 * kOnSurfaces) {
        converged = true;
        break;
      }
    }
    if (!converged) {
      break;
    }
    const auto fa = face_foot(face_a, c);
    const auto fb = face_foot(face_b, c);
    if (!fa || !fb || std::abs(fa->first.Distance(c) - std::abs(end->along_a)) > kOnSurfaces ||
        std::abs(fb->first.Distance(c) - std::abs(end->along_b)) > kOnSurfaces ||
        gp_Vec(fa->first, c).Dot(gp_Vec(fa->second)) * end->along_a <= 0.0 ||
        gp_Vec(fb->first, c).Dot(gp_Vec(fb->second)) * end->along_b <= 0.0 ||
        fa->first.Distance(fb->first) < 0.25 * width || gp_Vec(centre, c).Dot(gp_Vec(dir)) < 0.5 * stride) {
      break;
    }
    places.push_back(RolledOn{fa->first, fb->first, c});
    dir = gp_Dir(gp_Vec(centre, c));
    centre = c;
  }
  return places;
}

// The curve through `points` (chord length parameters), tangent at its
// last point (`at_end`) or its first to `tangent`: a rail's piece past an
// open end of the walk, joining the walk's rail there. Along chord lengths a
// curve runs at unit speed, so the tangent is given as a unit one and not
// scaled: the kernel's scaling measures a single tangent on the parabola
// through the first three points, so a piece that ends at the walk got one
// of another length than a piece that starts there, and the two ends of a
// blend were not made alike (mitcad#6812).
occ::handle<Geom_BSplineCurve> rail_piece(const std::vector<gp_Pnt>& points, const gp_Vec& tangent, bool at_end) {
  const int n = static_cast<int>(points.size());
  occ::handle<NCollection_HArray1<gp_Pnt>> poles = new NCollection_HArray1<gp_Pnt>(1, n);
  occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, n);
  double run = 0.0;
  for (int i = 0; i < n; ++i) {
    if (i > 0) {
      run += points[static_cast<std::size_t>(i)].Distance(points[static_cast<std::size_t>(i) - 1]);
    }
    poles->SetValue(i + 1, points[static_cast<std::size_t>(i)]);
    at->SetValue(i + 1, run);
  }
  GeomAPI_Interpolate interpolate(poles, at, false, Precision::Confusion());
  NCollection_Array1<gp_Vec> tangents(1, n);
  occ::handle<NCollection_HArray1<bool>> flags = new NCollection_HArray1<bool>(1, n);
  for (int i = 1; i <= n; ++i) {
    tangents.SetValue(i, gp_Vec());
    flags->SetValue(i, false);
  }
  tangents.SetValue(at_end ? n : 1, gp_Vec(gp_Dir(tangent)));
  flags->SetValue(at_end ? n : 1, true);
  interpolate.Load(tangents, flags, false);
  interpolate.Perform();
  if (!interpolate.IsDone()) {
    throw std::runtime_error("a fillet's rail past its walk could not be made");
  }
  return interpolate.Curve();
}

// (mitcad#6082) The conic blend surface over the walk's own spline basis:
// across it each section's conic as it is (degree 2: its contact on A, the
// corner its tangents meet in with the middle weight, its contact on B),
// along it the walked surface's degree and knots, the contacts and the
// corners interpolated at the basis's Schoenberg points. The contact lines
// are the walked surface's sides, curves of that basis, so they come out as
// they are. Gordon's construction through the same curves takes three times
// their degrees and joins their knots: a valley of two tubes whose walk has
// 42 poles of degree 11 came to 7 x 699 poles of degree 6 x 24, and every
// boolean across it took seconds.
//
// The walk runs on A from lo_a to hi_a and on B from lo_b to hi_b;
// `across_at(a, b, v)` is the normal of the ball's own section plane through
// the contacts a and b, `section_across(normal, a, b)` the conic in a plane
// (its middle pole the corner). An end's conic lies in the plane of the face
// the blend ends on (`end_low`, `end_high` its normal), which need not be
// the ball's section plane there: over the first and the last `reach` of the
// walk, where the Gordon surface has its next section, the sections' planes
// turn from the one to the other. (In any plane through the two contacts the
// conic is tangent to both faces.) Knots are added where the turning ends
// and where the surface strays from the sections.
//
// Null where the surface does not come within a tenth of kFit of its
// sections: the caller goes on with the Gordon surface.
occ::handle<Geom_BSplineSurface> conics_over_walk(
    const occ::handle<Geom_Curve>& guide_a, const occ::handle<Geom_Curve>& guide_b, double lo_a, double hi_a,
    double lo_b, double hi_b, double reach, const gp_Dir& end_low, const gp_Dir& end_high,
    const std::function<gp_Dir(const gp_Pnt&, const gp_Pnt&, double)>& across_at,
    const std::function<occ::handle<Geom_BSplineCurve>(const gp_Dir&, const gp_Pnt&, const gp_Pnt&)>&
        section_across) {
  const occ::handle<Geom_BSplineCurve> walk = occ::down_cast<Geom_BSplineCurve>(guide_a);
  if (walk.IsNull() || walk->IsPeriodic() || !(reach > 0.0) || 2.0 * reach >= hi_a - lo_a) {
    return nullptr;
  }
  const int degree = walk->Degree();
  // The inner knots with their multiplicities. One hard by an end (a walk's
  // knot 0.00001 from the end's plane) is left out: over so short a piece
  // the curves run on from the piece before it.
  std::map<double, int> inner;
  const double hard_by = 1.0e-4 * (hi_a - lo_a);
  for (int k = 1; k <= walk->NbKnots(); ++k) {
    if (walk->Knot(k) > lo_a + hard_by && walk->Knot(k) < hi_a - hard_by) {
      inner[walk->Knot(k)] = std::min(walk->Multiplicity(k), degree);
    }
  }
  // A knot of the multiplicity, or the one hard by it raised to it.
  const auto add_knot = [&](double at, int multiplicity) {
    for (auto& [knot, count] : inner) {
      if (std::abs(knot - at) <= hard_by) {
        count = std::max(count, multiplicity);
        return;
      }
    }
    inner[at] = multiplicity;
  };
  // A section: its contacts, and its corner with the middle weight w as
  // (w x, w y, w z, w).
  using Row = std::array<double, 10>;
  const auto on_b = [&](double v) { return lo_b + (v - lo_a) * (hi_b - lo_b) / (hi_a - lo_a); };
  const auto own_across = [&](double v) {
    return gp_Vec(across_at(guide_a->Value(v), guide_b->Value(on_b(v)), 0.5 * (v + on_b(v))));
  };
  // How far each end's plane is turned from the ball's own section there.
  const auto turned = [&](const gp_Dir& end, double v) {
    const gp_Vec own = own_across(v);
    const gp_Vec there(end);
    const gp_Vec turn = (there.Dot(own) < 0.0 ? there.Reversed() : there) - own;
    return turn.Magnitude() > 1.0e-7 ? turn : gp_Vec(0.0, 0.0, 0.0);
  };
  const gp_Vec turn_low = turned(end_low, lo_a);
  const gp_Vec turn_high = turned(end_high, hi_a);
  // ((1 - x)^3 is twice differentiable where it ends, as the knot of
  // continuity C2 added there.)
  const auto share = [reach](double from_end) {
    const double left = std::clamp(1.0 - from_end / reach, 0.0, 1.0);
    return left * left * left;
  };
  if (turn_low.Magnitude() > 0.0) {
    add_knot(lo_a + reach, std::max(1, degree - 2));
  }
  if (turn_high.Magnitude() > 0.0) {
    add_knot(hi_a - reach, std::max(1, degree - 2));
  }
  const auto row_at = [&](double v) {
    const gp_Pnt a = guide_a->Value(v);
    const gp_Pnt b = guide_b->Value(on_b(v));
    gp_Vec across = own_across(v) + turn_low * share(v - lo_a) + turn_high * share(hi_a - v);
    const gp_Vec chord(a, b);
    across -= chord * (across.Dot(chord) / chord.SquareMagnitude()); // (the plane through both contacts)
    const occ::handle<Geom_BSplineCurve> section = section_across(gp_Dir(across), a, b);
    if (section.IsNull() || section->NbPoles() != 3) {
      throw std::runtime_error("a fillet's cross-section is not a conic");
    }
    const double w = section->Weight(2);
    const gp_XYZ corner = section->Pole(2).XYZ() * w;
    return Row{a.X(), a.Y(), a.Z(), corner.X(), corner.Y(), corner.Z(), w, b.X(), b.Y(), b.Z()};
  };
  constexpr int kRounds = 6;
  constexpr int kRow = 10;
  double off = 0.0;
  int count = 0;
  for (int round = 0; round < kRounds; ++round) {
    throw_if_cancelled();
    const int spans = static_cast<int>(inner.size()) + 1;
    NCollection_Array1<double> knots(1, spans + 1);
    NCollection_Array1<int> mults(1, spans + 1);
    knots(1) = lo_a;
    mults(1) = degree + 1;
    int k = 1;
    count = degree + 1;
    for (const auto& [knot, multiplicity] : inner) {
      ++k;
      knots(k) = knot;
      mults(k) = multiplicity;
      count += multiplicity;
    }
    knots(spans + 1) = hi_a;
    mults(spans + 1) = degree + 1;
    NCollection_Array1<double> flat(1, count + degree + 1);
    BSplCLib::KnotSequence(knots, mults, flat);
    NCollection_Array1<double> at(1, count);
    BSplCLib::BuildSchoenbergPoints(degree, flat, at);
    NCollection_Array1<int> orders(1, count);
    orders.Init(0);
    NCollection_Array1<double> values(1, kRow * count);
    for (int i = 1; i <= count; ++i) {
      const Row row = row_at(std::clamp(at(i), lo_a, hi_a));
      for (int j = 0; j < kRow; ++j) {
        values(kRow * (i - 1) + j + 1) = row[static_cast<std::size_t>(j)];
      }
    }
    int problem = 0;
    BSplCLib::Interpolate(degree, flat, at, orders, kRow, values.ChangeFirst(), problem);
    if (problem != 0) {
      return nullptr;
    }
    NCollection_Array2<gp_Pnt> poles(1, 3, 1, count);
    NCollection_Array2<double> weights(1, 3, 1, count);
    for (int i = 1; i <= count; ++i) {
      const auto value = [&](int j) { return values(kRow * (i - 1) + j); };
      const double w = value(7);
      if (!(w > 1.0e-3)) {
        return nullptr;
      }
      poles(1, i) = gp_Pnt(value(1), value(2), value(3));
      poles(2, i) = gp_Pnt(value(4) / w, value(5) / w, value(6) / w);
      poles(3, i) = gp_Pnt(value(8), value(9), value(10));
      weights(1, i) = 1.0;
      weights(2, i) = w;
      weights(3, i) = 1.0;
    }
    NCollection_Array1<double> across_knots(1, 2);
    across_knots(1) = 0.0;
    across_knots(2) = 1.0;
    NCollection_Array1<int> across_mults(1, 2);
    across_mults.Init(3);
    const occ::handle<Geom_BSplineSurface> surface =
        new Geom_BSplineSurface(poles, weights, across_knots, knots, across_mults, mults, 2, degree);
    // Between the interpolated sections: the surface's conic there against
    // the section's, pole by pole, span by span. (Of the same form, they are
    // no farther apart than their poles and weights.)
    off = 0.0;
    std::vector<double> split;
    for (int span = 1; span <= spans; ++span) {
      double worst = 0.0;
      const int samples = 2 * degree + 1;
      for (int i = 0; i < samples; ++i) {
        const double v = knots(span) + (knots(span + 1) - knots(span)) * (i + 0.5) / samples;
        const occ::handle<Geom_BSplineCurve> made = occ::down_cast<Geom_BSplineCurve>(surface->VIso(v));
        const Row row = row_at(v);
        const double w = made->Weight(2);
        const gp_XYZ corner = made->Pole(2).XYZ() * w - gp_XYZ(row[3], row[4], row[5]);
        worst = std::max({worst, made->Pole(1).Distance(gp_Pnt(row[0], row[1], row[2])),
                          corner.Modulus() + std::abs(w - row[6]),
                          made->Pole(3).Distance(gp_Pnt(row[7], row[8], row[9]))});
      }
      off = std::max(off, worst);
      if (worst > 0.1 * kFit) {
        split.push_back(0.5 * (knots(span) + knots(span + 1)));
      }
    }
    if (split.empty()) {
      if (chamfer_trace_on()) {
        std::fprintf(stderr,
                     "dressup-trace: conic re-cut: a blend surface over its walk's knots: 3 x %d poles of degree "
                     "2 x %d, within %.3g mm of its sections\n",
                     count, degree, off);
      }
      return surface;
    }
    for (const double v : split) {
      add_knot(v, 1);
    }
  }
  if (chamfer_trace_on()) {
    std::fprintf(stderr,
                 "dressup-trace: conic re-cut: no blend surface over its walk's knots: %.3g mm off its sections with "
                 "%d poles along the walk\n",
                 off, count);
  }
  return nullptr;
}

// (Defined after reweight_blends.)
ShapePtr with_vertices_tightened(ShapePtr recut, bool valid);

} // namespace

ShapePtr reweight_blends(const std::string& feature, const Shape& body, const Shape& rolled,
                         const std::map<std::string, BlendSection>& sections, const BlendSection* others,
                         bool over_walk) {
  // A rolling ball blend face to give the conic cross-sections.
  struct Stripe {
    int face = -1; // of the rolled body
    int edge = -1; // the rounded edge of the body
    BlendSection kind;
    occ::handle<Geom_BSplineSurface> walked;
    int face_a = -1; // the faces the contact lines lie on (rolled body)
    int face_b = -1;
    std::vector<int> meets; // edges shared with another blend
    std::vector<int> ends;  // edges on the faces the blend ends on
    int seam = -1;          // a closed blend's seam (round a closed edge)
    occ::handle<Geom_Curve> guide_a; // the contact lines: the walked surface's u isolines
    occ::handle<Geom_Curve> guide_b;
    double ua = 0.0;
    double ub = 0.0;
    double v0 = 0.0; // the walked surface's v range
    double v1 = 0.0;
    double middle = 0.0; // the middle of the face's v range
    occ::handle<Geom_Surface> surface; // the new one
  };
  // (MITCAD_DRESSUP_TRACE) The rolled body as found, for the trace of a
  // re-cut that comes out invalid.
  const std::optional<RolledBefore> rolled_was =
      chamfer_trace_on() ? std::optional<RolledBefore>(rolled_before(rolled)) : std::nullopt;
  const std::string prefix = feature + ":fillet(";
  std::vector<Stripe> stripes;
  std::map<int, std::size_t> stripe_of_face;
  for (int f = 0; f < rolled.face_count(); ++f) {
    for (const std::string& name : rolled.face_names(f)) {
      const std::optional<std::string> edge_name = blend_piece_edge(name, prefix);
      if (!edge_name) {
        continue;
      }
      const auto kind = sections.find(*edge_name);
      if (kind == sections.end() && others == nullptr) {
        continue;
      }
      const std::vector<int> edges = body.find_edges(*edge_name);
      if (edges.size() != 1) {
        throw std::runtime_error(edge_error(*edge_name, "a fillet's blend has no edge it rounds",
                                            "a fillet's blend has no edge " + *edge_name));
      }
      Stripe stripe;
      stripe.face = f;
      stripe.edge = edges.front();
      stripe.kind = kind == sections.end() ? *others : kind->second;
      if (stripe.kind.curvature) {
        throw std::invalid_argument(unsupported_fillet(body, stripe.edge, " whose blends meet one another"));
      }
      stripe.walked = walked_surface(rolled.face(f));
      if (stripe.walked.IsNull()) {
        throw std::invalid_argument(unsupported_weighted(body, stripe.edge, " whose rounding is not a walked blend"));
      }
      // (Several faces of one edge, the pieces of a blend split along its
      // walk, are each re-cut; where two of them meet other than across
      // the walk, the re-cut refuses below.)
      stripe_of_face[f] = stripes.size();
      stripes.push_back(stripe);
      break;
    }
  }
  if (stripes.empty()) {
    throw std::runtime_error("a fillet has no blends to give their cross-sections");
  }
  // (mitcad#5042) The kernel may build one rolling ball blend as several
  // faces along its walk, as where three blends meet past a tip they
  // consume: the piece towards the corner, on a walked surface of its own
  // that goes on from the blend's, may have no name. A face without a name
  // on a walked surface that meets a blend's face across both walks (their
  // shared edge running from one side of both walks to the other) is a
  // piece of that blend and is re-cut with it; the edge between them is a
  // joint, which takes the conic across the walk.
  const auto across_walk = [](const occ::handle<Geom_BSplineSurface>& walked, const TopoDS_Edge& edge) {
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    walked->Bounds(u0, u1, v0, v1);
    const std::array<occ::handle<Geom_Curve>, 2> sides{walked->UIso(u0), walked->UIso(u1)};
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    std::array<int, 2> side_of{-1, -1};
    std::size_t i = 0;
    for (const TopoDS_Vertex& vertex : {first, last}) {
      if (!vertex.IsNull()) {
        const gp_Pnt point = BRep_Tool::Pnt(vertex);
        const double reach = std::max(kOnFace, BRep_Tool::Tolerance(vertex));
        for (int side = 0; side < 2; ++side) {
          if (nearest_on(sides[static_cast<std::size_t>(side)], v0, v1, point).second <= reach) {
            side_of[i] = side;
            break;
          }
        }
      }
      ++i;
    }
    return side_of[0] >= 0 && side_of[1] >= 0 && side_of[0] != side_of[1];
  };
  for (std::size_t s = 0; s < stripes.size(); ++s) {
    const int face = stripes[s].face;
    for (TopExp_Explorer it(rolled.face(face), TopAbs_EDGE); it.More(); it.Next()) {
      const int edge = rolled.edge_index(it.Current());
      if (edge < 0) {
        continue;
      }
      const std::array<int, 2> faces = rolled.edge_faces(edge);
      const int other = faces[0] == face ? faces[1] : faces[0];
      if (other < 0 || other == face || stripe_of_face.count(other) > 0 || !rolled.face_names(other).empty()) {
        continue;
      }
      const occ::handle<Geom_BSplineSurface> walked = walked_surface(rolled.face(other));
      const TopoDS_Edge shared = TopoDS::Edge(rolled.edge(edge));
      if (walked.IsNull() || !across_walk(stripes[s].walked, shared) || !across_walk(walked, shared)) {
        continue;
      }
      Stripe piece;
      piece.face = other;
      piece.edge = stripes[s].edge;
      piece.kind = stripes[s].kind;
      piece.walked = walked;
      stripe_of_face[other] = stripes.size();
      stripes.push_back(piece);
      if (chamfer_trace_on()) {
        std::fprintf(stderr, "dressup-trace: conic re-cut: face %d (no name) is a piece of the blend of %s (face %d)\n",
                     other, body.edge_name(piece.edge).c_str(), face);
      }
    }
  }

  // What bounds each blend, and its walk: its contact lines (the walked
  // surface's sides at u's ends) on the faces the ball touches, a closed
  // blend's seam, the edges it shares with another blend, and the rest,
  // where it ends or is cut. The faces it touches are its edge's own two,
  // found by their names; where the ball rolled off a narrow face beside
  // the edge and came to rest on a face further on (rolled_past.hpp,
  // mitcad#5074), that face, along the side of the walked surface the
  // edge's own face is not on. The ball touches each of them tangentially:
  // where it rests on an edge instead (the geometry kernel's rounding past
  // a narrow face's far edge), no conic tangent to both faces runs between
  // its contacts, and the re-cut fails (the caller's other ways follow).
  for (Stripe& stripe : stripes) {
    const std::array<int, 2> sides = body.edge_faces(stripe.edge);
    if (sides[0] < 0 || sides[1] < 0 || sides[0] == sides[1]) {
      throw std::invalid_argument(unsupported_weighted(body, stripe.edge, ", which does not lie between two faces"));
    }
    double u0 = 0.0;
    double u1 = 0.0;
    stripe.walked->Bounds(u0, u1, stripe.v0, stripe.v1);
    double fu0 = 0.0;
    double fu1 = 0.0;
    double fv0 = 0.0;
    double fv1 = 0.0;
    BRepTools::UVBounds(rolled.face(stripe.face), fu0, fu1, fv0, fv1);
    stripe.middle = (fv0 + fv1) / 2;
    const std::array<occ::handle<Geom_Curve>, 2> walk_sides{stripe.walked->UIso(u0), stripe.walked->UIso(u1)};
    // The side of the walked surface an edge runs along (0 at u0, 1 at
    // u1; -1 for neither): its ends and its middle within kOnFace of it.
    const auto side_of = [&](int edge) {
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(rolled.edge(edge), first, last);
      if (curve.IsNull()) {
        return -1;
      }
      for (int side = 0; side < 2; ++side) {
        bool along = true;
        for (const double t : {first, 0.5 * (first + last), last}) {
          along = along && nearest_on(walk_sides[static_cast<std::size_t>(side)], stripe.v0, stripe.v1,
                                      curve->Value(t))
                                   .second <= kOnFace;
        }
        if (along) {
          return side;
        }
      }
      return -1;
    };
    std::vector<int> contacts; // edges with faces that are not blends (candidates for the contact lines)
    std::vector<int> unnamed;  // those of them with faces that are neither of the edge's own
    std::set<int> seen;
    for (TopExp_Explorer it(rolled.face(stripe.face), TopAbs_EDGE); it.More(); it.Next()) {
      const int edge = rolled.edge_index(it.Current());
      if (!seen.insert(edge).second) {
        continue; // a seam, the second time
      }
      const std::array<int, 2> faces = rolled.edge_faces(edge);
      const int other = faces[0] == stripe.face ? faces[1] : faces[0];
      if (other < 0) {
        throw std::runtime_error("a fillet's blend has a free edge");
      }
      if (other == stripe.face) {
        if (stripe.seam >= 0) {
          throw std::invalid_argument(unsupported_weighted(body, stripe.edge, " whose blend has more than one seam"));
        }
        stripe.seam = edge;
        continue;
      }
      if (stripe_of_face.count(other) > 0) {
        stripe.meets.push_back(edge);
        continue;
      }
      const NameList& names = rolled.face_names(other);
      const bool on_a = shares_name(names, body.face_names(sides[0]));
      const bool on_b = shares_name(names, body.face_names(sides[1]));
      contacts.push_back(edge);
      if (on_a && !on_b) {
        stripe.face_a = stripe.face_a < 0 ? other : stripe.face_a;
      } else if (on_b && !on_a) {
        stripe.face_b = stripe.face_b < 0 ? other : stripe.face_b;
      } else {
        unnamed.push_back(edge);
      }
    }
    // The side each face found by its name lies on; the other side, where
    // no face of the edge's own runs along it, takes the face along it.
    const auto side_of_face = [&](int face) {
      const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(rolled.face(face));
      return distance_to(surface, stripe.walked->Value(u0, stripe.middle)) <
                     distance_to(surface, stripe.walked->Value(u1, stripe.middle))
                 ? 0
                 : 1;
    };
    const int side_a = stripe.face_a >= 0   ? side_of_face(stripe.face_a)
                       : stripe.face_b >= 0 ? 1 - side_of_face(stripe.face_b)
                                            : 0;
    const int side_b = 1 - side_a;
    for (const int edge : unnamed) {
      const std::array<int, 2> faces = rolled.edge_faces(edge);
      const int other = faces[0] == stripe.face ? faces[1] : faces[0];
      const int side = side_of(edge);
      if (side < 0) {
        stripe.ends.push_back(edge);
      } else if (side == side_a && stripe.face_a < 0) {
        stripe.face_a = other;
      } else if (side == side_b && stripe.face_b < 0) {
        stripe.face_b = other;
      }
      // (Else another piece of a contact line: it stays as it is.)
    }
    if (stripe.face_a < 0 || stripe.face_b < 0) {
      throw std::invalid_argument(unsupported_weighted(body, stripe.edge, " whose blend does not run along both faces"));
    }
    stripe.ua = side_a == 0 ? u0 : u1;
    stripe.ub = side_b == 0 ? u0 : u1;
    const occ::handle<Geom_Surface> surface_a = BRep_Tool::Surface(rolled.face(stripe.face_a));
    const occ::handle<Geom_Surface> surface_b = BRep_Tool::Surface(rolled.face(stripe.face_b));
    if (distance_to(surface_a, stripe.walked->Value(stripe.ua, stripe.middle)) > kOnFace ||
        distance_to(surface_b, stripe.walked->Value(stripe.ub, stripe.middle)) > kOnFace) {
      throw std::invalid_argument(
          unsupported_weighted(body, stripe.edge, " whose rounding's contact lines are not its surface's sides"));
    }
    stripe.guide_a = walk_sides[static_cast<std::size_t>(side_a)];
    stripe.guide_b = walk_sides[static_cast<std::size_t>(side_b)];
    // Every edge along a side touches the face across it tangentially.
    for (const int edge : contacts) {
      const int side = side_of(edge);
      if (side < 0) {
        continue;
      }
      const std::array<int, 2> faces = rolled.edge_faces(edge);
      const int other = faces[0] == stripe.face ? faces[1] : faces[0];
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(rolled.edge(edge), first, last);
      if (curve.IsNull() || !touches(stripe.walked, side == 0 ? u0 : u1, walk_sides[static_cast<std::size_t>(side)],
                                     stripe.v0, stripe.v1, curve->Value(0.5 * (first + last)), rolled.face(other))) {
        throw std::runtime_error("a fillet's rolling ball rests on an edge, where no conic is tangent to both faces");
      }
    }
  }
  // Which of a blend's contact lines a vertex lies on (0: A, 1: B) and
  // where along it; none where it lies on neither.
  const auto on_contact = [](const Stripe& stripe,
                             const TopoDS_Vertex& vertex) -> std::optional<std::pair<int, double>> {
    const gp_Pnt point = BRep_Tool::Pnt(vertex);
    const double reach = std::max(kOnFace, BRep_Tool::Tolerance(vertex));
    const std::pair<double, double> a = nearest_on(stripe.guide_a, stripe.v0, stripe.v1, point);
    const std::pair<double, double> b = nearest_on(stripe.guide_b, stripe.v0, stripe.v1, point);
    if (a.second <= reach && a.second <= b.second) {
      return std::make_pair(0, a.first);
    }
    if (b.second <= reach) {
      return std::make_pair(1, b.first);
    }
    return std::nullopt;
  };

  // Each blend's conic surface across its walk. An edge of the blend from
  // one contact line to the other ends it: the conic there, in the plane of
  // the flat face it ends on, or across the walk where two blends of one
  // chain join. Its other edges cut it (where another blend or a face
  // across its walk takes over, as where three blends meet past a tip they
  // consume): they become the intersections of the new surfaces there.
  std::map<int, TopoDS_Edge> replacements;
  std::set<int> cuts;
  ShapeBuild_ReShape reshape;
  for (Stripe& stripe : stripes) {
    throw_if_cancelled();
    const TopoDS_Face& face_a = rolled.face(stripe.face_a);
    const TopoDS_Face& face_b = rolled.face(stripe.face_b);
    const occ::handle<Geom_Curve>& guide_a = stripe.guide_a;
    const occ::handle<Geom_Curve>& guide_b = stripe.guide_b;
    // The normal of the plane through a section's contact points and the
    // walk's middle at v.
    const auto across_at = [&stripe](const gp_Pnt& a, const gp_Pnt& b, double v) {
      const gp_Vec across = gp_Vec(a, b).Crossed(gp_Vec(a, stripe.walked->Value((stripe.ua + stripe.ub) / 2, v)));
      if (across.Magnitude() < 1.0e-12) {
        throw std::runtime_error("a fillet's rolling ball section has no width");
      }
      return gp_Dir(across);
    };
    const auto iso_section = [&](double v) {
      const gp_Pnt a = guide_a->Value(v);
      const gp_Pnt b = guide_b->Value(v);
      return section_curve(across_at(a, b, v), a, face_a, b, face_b, stripe.kind);
    };
    double lo_a = stripe.v0;
    double lo_b = stripe.v0;
    double hi_a = stripe.v1;
    double hi_b = stripe.v1;
    occ::handle<Geom_BSplineCurve> low;
    occ::handle<Geom_BSplineCurve> high;
    gp_Dir across_low; // the normals of the planes they lie in
    gp_Dir across_high;
    // A closed blend (round a closed edge, mitcad#5074) runs from its seam
    // round to it: the conic there at both ends of the walk (a period apart
    // where the walked surface is periodic), the seam taking that conic.
    if (stripe.seam >= 0) {
      if (!stripe.meets.empty() || !stripe.ends.empty()) {
        throw std::invalid_argument(unsupported_weighted(body, stripe.edge, " whose closed blend is cut"));
      }
      const TopoDS_Edge seam = TopoDS::Edge(rolled.edge(stripe.seam).Oriented(TopAbs_FORWARD));
      TopoDS_Vertex vertex1;
      TopoDS_Vertex vertex2;
      TopExp::Vertices(seam, vertex1, vertex2);
      const std::optional<std::pair<int, double>> on1 = on_contact(stripe, vertex1);
      const std::optional<std::pair<int, double>> on2 = on_contact(stripe, vertex2);
      if (!on1 || !on2 || on1->first == on2->first) {
        throw std::runtime_error("a fillet's closed blend has its seam off its contact lines");
      }
      const bool first_is_a = on1->first == 0;
      const double at = first_is_a ? on1->second : on2->second;
      if (stripe.walked->IsVPeriodic()) {
        lo_a = at;
        hi_a = at + stripe.walked->VPeriod();
      } else if (std::min(std::abs(at - stripe.v0), std::abs(at - stripe.v1)) >
                 1.0e-6 * std::max(1.0, stripe.v1 - stripe.v0)) {
        throw std::invalid_argument(
            unsupported_weighted(body, stripe.edge, " whose closed blend's seam is not where its walk ends"));
      }
      lo_b = lo_a;
      hi_b = hi_a;
      low = iso_section(lo_a);
      high = iso_section(hi_a);
      occ::handle<Geom_BSplineCurve> along_edge = occ::down_cast<Geom_BSplineCurve>(low->Copy());
      if (!first_is_a) {
        along_edge->Reverse();
      }
      BRep_Builder builder;
      for (const auto& [vertex, point] :
           {std::make_pair(vertex1, along_edge->StartPoint()), std::make_pair(vertex2, along_edge->EndPoint())}) {
        const double off = BRep_Tool::Pnt(vertex).Distance(point);
        if (off > BRep_Tool::Tolerance(vertex)) {
          builder.UpdateVertex(vertex, 1.01 * off);
        }
      }
      BRepBuilderAPI_MakeEdge made(along_edge, vertex1, vertex2);
      if (!made.IsDone()) {
        throw std::runtime_error("a fillet's closed blend's seam could not take the conic");
      }
      replacements[stripe.seam] = made.Edge();
    }
    std::vector<int> bounds = stripe.meets;
    bounds.insert(bounds.end(), stripe.ends.begin(), stripe.ends.end());
    for (int end : bounds) {
      const std::array<int, 2> faces = rolled.edge_faces(end);
      const int other = faces[0] == stripe.face ? faces[1] : faces[0];
      const bool joint = stripe_of_face.count(other) > 0;
      const TopoDS_Edge edge = TopoDS::Edge(rolled.edge(end).Oriented(TopAbs_FORWARD));
      TopoDS_Vertex vertex1;
      TopoDS_Vertex vertex2;
      TopExp::Vertices(edge, vertex1, vertex2);
      const std::optional<std::pair<int, double>> on1 = on_contact(stripe, vertex1);
      const std::optional<std::pair<int, double>> on2 = on_contact(stripe, vertex2);
      const std::optional<gp_Pln> plane = joint ? std::nullopt : face_plane(rolled.face(other));
      if (!on1 || !on2 || on1->first == on2->first || (!joint && !plane)) {
        if (joint && stripes[stripe_of_face.at(other)].edge == stripe.edge) {
          throw std::invalid_argument(
              unsupported_weighted(body, stripe.edge, " whose rounding is split into several faces"));
        }
        cuts.insert(end);
        continue;
      }
      const bool first_is_a = on1->first == 0;
      const double va = first_is_a ? on1->second : on2->second;
      const double vb = first_is_a ? on2->second : on1->second;
      const bool at_low = va + vb < 2 * stripe.middle;
      if (at_low ? !low.IsNull() : !high.IsNull()) {
        throw std::invalid_argument(unsupported_weighted(body, stripe.edge, " whose blend has more than two ends"));
      }
      const gp_Pnt a = guide_a->Value(va);
      const gp_Pnt b = guide_b->Value(vb);
      const gp_Dir across = plane ? plane->Axis().Direction() : across_at(a, b, (va + vb) / 2);
      const occ::handle<Geom_BSplineCurve> section = section_curve(across, a, face_a, b, face_b, stripe.kind);
      (at_low ? low : high) = section;
      (at_low ? across_low : across_high) = across;
      (at_low ? lo_a : hi_a) = va;
      (at_low ? lo_b : hi_b) = vb;
      if (replacements.count(end) > 0) {
        continue; // a joint the other blend's conic took
      }
      // The edge takes the conic, from its first vertex.
      occ::handle<Geom_BSplineCurve> along_edge = occ::down_cast<Geom_BSplineCurve>(section->Copy());
      if (!first_is_a) {
        along_edge->Reverse();
      }
      BRep_Builder builder;
      for (const auto& [vertex, point] :
           {std::make_pair(vertex1, along_edge->StartPoint()), std::make_pair(vertex2, along_edge->EndPoint())}) {
        const double off = BRep_Tool::Pnt(vertex).Distance(point);
        if (off > BRep_Tool::Tolerance(vertex)) {
          builder.UpdateVertex(vertex, 1.01 * off);
        }
      }
      BRepBuilderAPI_MakeEdge made(along_edge, vertex1, vertex2);
      if (!made.IsDone()) {
        throw std::runtime_error("a fillet's end could not take the conic");
      }
      replacements[end] = made.Edge();
      if (!joint) {
        reshape.Replace(edge, made.Edge().Oriented(TopAbs_FORWARD));
      }
    }
    // (mitcad#5042) Past an open end of the walk (where the blend is cut,
    // not ended by a conic) the conic surface goes on as the rolling ball
    // rolls on: the conic lies nearer the edge than the ball's arc, so a
    // face that crosses the blend at a shallow angle cuts it further along
    // than the rolling ball's blend, past the walk's end, and the cut must
    // lie on the surface. The walk's own sections and rails stay as they
    // are up to where the ball's contacts end; the pieces past that go
    // through the rolled-on contacts, tangent to the rails where they join
    // them.
    struct OpenEnd {
      double at = 0.0;              // where the surface leaves the walk
      std::vector<RolledOn> places; // from there outwards
      std::vector<occ::handle<Geom_Curve>> sections;
    };
    // The section of each rolled-on place, in the plane of its contacts and
    // its centre; the places from the first whose section is not made are
    // left out.
    const auto rolled_sections = [&](std::vector<RolledOn>& places) {
      std::vector<occ::handle<Geom_Curve>> sections_there;
      for (std::size_t k = 0; k < places.size(); ++k) {
        const RolledOn& place = places[k];
        const gp_Vec across = gp_Vec(place.a, place.b).Crossed(gp_Vec(place.a, place.centre));
        occ::handle<Geom_Curve> section;
        if (across.Magnitude() > 1.0e-12) {
          try {
            OCC_CATCH_SIGNALS
            section = section_curve(gp_Dir(across), place.a, face_a, place.b, face_b, stripe.kind);
          } catch (const Cancelled&) {
            throw;
          } catch (const std::bad_alloc&) {
            throw;
          } catch (const std::exception&) { // (Standard_Failure too)
          }
        }
        if (section.IsNull()) {
          places.resize(k);
          break;
        }
        sections_there.push_back(section);
      }
      return sections_there;
    };
    // The ball rolled on from the walk's sections at `at`.
    const auto rolled_from = [&](double at, bool at_start, double along_piece) {
      OpenEnd end;
      end.at = at;
      const double inside = at + (at_start ? 1.0e-3 : -1.0e-3) * (stripe.v1 - stripe.v0);
      try {
        OCC_CATCH_SIGNALS
        end.places = roll_on(face_a, face_b, guide_a->Value(at), guide_b->Value(at), guide_a->Value(inside),
                             guide_b->Value(inside), along_piece);
      } catch (const Cancelled&) {
        throw;
      } catch (const std::bad_alloc&) {
        throw;
      } catch (const std::exception&) { // (Standard_Failure too)
        end.places.clear();
      }
      end.sections = rolled_sections(end.places);
      return end;
    };
    // Whether the blend's outline follows a contact line past `at` (beyond
    // the ball's contacts, along the kernel's straight piece). The faces
    // beside it end on that piece there, so the surface must keep to it.
    const auto outlined_past = [&](double at, bool at_start) {
      for (TopExp_Explorer it(rolled.face(stripe.face), TopAbs_VERTEX); it.More(); it.Next()) {
        const TopoDS_Vertex& vertex = TopoDS::Vertex(it.Current());
        const std::optional<std::pair<int, double>> on = on_contact(stripe, vertex);
        if (!on || (at_start ? on->second >= at : on->second <= at)) {
          continue;
        }
        const gp_Pnt there = (on->first == 0 ? guide_a : guide_b)->Value(at);
        if (BRep_Tool::Pnt(vertex).Distance(there) > std::max(kOnFace, BRep_Tool::Tolerance(vertex))) {
          return true;
        }
      }
      return false;
    };
    // (mitcad#6842) An open end leaves the walk where the ball's contacts
    // end, not at the tip of the straight piece the kernel ends it with:
    // from that tip the ball was not found (the normals there do not meet),
    // or it rolled on with a slightly wrong radius from a point off the
    // contacts. The surface must reach the tip all the same, the rolling
    // ball's blend being cut there; where the ball does not roll that far (a
    // face's surface ends), or the outline follows the piece, the end stays
    // at the tip.
    const auto open_end = [&](bool at_start) {
      const double tip = at_start ? stripe.v0 : stripe.v1;
      double leave = tip;
      try {
        OCC_CATCH_SIGNALS
        leave = contacts_end(stripe.walked, guide_a, guide_b, face_a, face_b, stripe.middle, at_start);
      } catch (const Cancelled&) {
        throw;
      } catch (const std::bad_alloc&) {
        throw;
      } catch (const std::exception&) { // (Standard_Failure too)
        leave = tip;
      }
      if (leave != tip) {
        const gp_Vec piece_a(guide_a->Value(leave), guide_a->Value(tip));
        const gp_Vec piece_b(guide_b->Value(leave), guide_b->Value(tip));
        const double length = std::max(piece_a.Magnitude(), piece_b.Magnitude());
        const bool outlined = outlined_past(leave, at_start);
        OpenEnd end;
        if (!outlined) {
          end = rolled_from(leave, at_start, length);
        }
        const bool reaches = !end.places.empty() &&
                             gp_Vec(guide_a->Value(tip), end.places.back().a).Dot(piece_a) > 0.0 &&
                             gp_Vec(guide_b->Value(tip), end.places.back().b).Dot(piece_b) > 0.0;
        if (chamfer_trace_on()) {
          std::fprintf(stderr,
                       "dressup-trace: conic re-cut: the walk of the blend of %s ends in a straight piece %.3g mm "
                       "long at its %s, off the ball's contacts: %s\n",
                       body.edge_name(stripe.edge).c_str(), length, at_start ? "start" : "end",
                       reaches    ? "left out"
                       : outlined ? "kept, the blend's outline follows it"
                                  : "kept, the ball does not roll on past it");
        }
        if (reaches) {
          return end;
        }
      }
      return rolled_from(tip, at_start, 0.0);
    };
    OpenEnd before; // past the walk's start
    OpenEnd after;  // past its end
    if (stripe.seam < 0 && low.IsNull()) {
      before = open_end(true);
      lo_a = before.at;
      lo_b = before.at;
    }
    if (stripe.seam < 0 && high.IsNull()) {
      after = open_end(false);
      hi_a = after.at;
      hi_b = after.at;
    }
    double inner_lo = std::max(lo_a, lo_b);
    double inner_hi = std::min(hi_a, hi_b);
    if (!(inner_hi > inner_lo)) {
      throw std::invalid_argument(unsupported_weighted(body, stripe.edge, " whose blend is too short for its conics"));
    }
    const double turn = turning(guide_a, inner_lo, inner_hi);
    const int count =
        std::clamp(static_cast<int>(std::ceil(turn / kTurnPerSection)), kInnerSections, kMostSections);
    if (over_walk && stripe.seam < 0 && !low.IsNull() && !high.IsNull()) {
      try {
        OCC_CATCH_SIGNALS
        stripe.surface = conics_over_walk(
            guide_a, guide_b, lo_a, hi_a, lo_b, hi_b, (inner_hi - inner_lo) / (count + 1), across_low, across_high,
            across_at, [&](const gp_Dir& across, const gp_Pnt& a, const gp_Pnt& b) {
              return section_curve(across, a, face_a, b, face_b, stripe.kind);
            });
      } catch (const Cancelled&) {
        throw;
      } catch (const std::bad_alloc&) {
        throw;
      } catch (const std::exception& e) { // (Standard_Failure too)
        if (chamfer_trace_on()) {
          std::fprintf(stderr, "dressup-trace: conic re-cut: no blend surface over its walk's knots: %s\n", e.what());
        }
      }
    }
    // The walk's own sections, from where the surface joins it to where it
    // leaves it.
    const auto walk_sections = [&]() {
      std::vector<occ::handle<Geom_Curve>> profiles;
      profiles.push_back(low.IsNull() ? occ::handle<Geom_Curve>(iso_section(lo_a)) : occ::handle<Geom_Curve>(low));
      for (int k = 1; k <= count; ++k) {
        profiles.push_back(iso_section(inner_lo + (inner_hi - inner_lo) * k / (count + 1)));
      }
      profiles.push_back(high.IsNull() ? occ::handle<Geom_Curve>(iso_section(hi_a)) : occ::handle<Geom_Curve>(high));
      return profiles;
    };
    const auto trimmed = [](const occ::handle<Geom_Curve>& guide, double from, double to) {
      return occ::handle<Geom_Curve>(GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(guide, from, to)));
    };
    // A rail: the walk's from `from` to `to`, with the pieces past its open
    // ends through the rolled-on contacts on its side.
    const auto rail = [&](const occ::handle<Geom_Curve>& guide, double from, double to, bool side_a) {
      const occ::handle<Geom_BSplineCurve> walk =
          GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(guide, from, to));
      GeomConvert_CompCurveToBSplineCurve joined(walk);
      if (!before.places.empty()) {
        std::vector<gp_Pnt> points;
        for (auto it = before.places.rbegin(); it != before.places.rend(); ++it) {
          points.push_back(side_a ? it->a : it->b);
        }
        points.push_back(guide->Value(from));
        if (!joined.Add(rail_piece(points, guide->DN(from, 1), true), Precision::Confusion(), false)) {
          throw std::runtime_error("a fillet's rail past the start of its walk does not join it");
        }
      }
      if (!after.places.empty()) {
        std::vector<gp_Pnt> points{guide->Value(to)};
        for (const RolledOn& place : after.places) {
          points.push_back(side_a ? place.a : place.b);
        }
        if (!joined.Add(rail_piece(points, guide->DN(to, 1), false), Precision::Confusion(), true)) {
          throw std::runtime_error("a fillet's rail past the end of its walk does not join it");
        }
      }
      return occ::handle<Geom_Curve>(joined.BSplineCurve());
    };
    if (!before.places.empty() || !after.places.empty()) {
      try {
        OCC_CATCH_SIGNALS
        const std::vector<occ::handle<Geom_Curve>> profiles = walk_sections();
        std::vector<occ::handle<Geom_Curve>> network(before.sections.rbegin(), before.sections.rend());
        network.insert(network.end(), profiles.begin(), profiles.end());
        network.insert(network.end(), after.sections.begin(), after.sections.end());
        stripe.surface =
            blend_surface(network, {rail(guide_a, lo_a, hi_a, true), rail(guide_b, lo_b, hi_b, false)}, true);
      } catch (const Cancelled&) {
        throw;
      } catch (const std::bad_alloc&) {
        throw;
      } catch (const std::exception& e) { // (Standard_Failure too)
        if (chamfer_trace_on()) {
          std::fprintf(stderr, "dressup-trace: conic re-cut: the blend of %s not extended past its walk: %s\n",
                       body.edge_name(stripe.edge).c_str(), e.what());
        }
      }
    }
    if (stripe.surface.IsNull()) {
      // The walk's alone, all of it: an open end back at the walk's tip.
      before = OpenEnd{};
      after = OpenEnd{};
      if (low.IsNull()) {
        lo_a = stripe.v0;
        lo_b = stripe.v0;
      }
      if (high.IsNull()) {
        hi_a = stripe.v1;
        hi_b = stripe.v1;
      }
      inner_lo = std::max(lo_a, lo_b);
      inner_hi = std::min(hi_a, hi_b);
      stripe.surface =
          blend_surface(walk_sections(), {trimmed(guide_a, lo_a, hi_a), trimmed(guide_b, lo_b, hi_b)}, true);
    }
    if (chamfer_trace_on()) {
      // (mitcad#5042) With the size of its surface: the operations after
      // the re-cut intersect it.
      const occ::handle<Geom_BSplineSurface> spline = occ::down_cast<Geom_BSplineSurface>(stripe.surface);
      const std::string size = spline.IsNull()
                                   ? std::string("not a B-spline")
                                   : std::to_string(spline->NbUPoles()) + " x " + std::to_string(spline->NbVPoles()) +
                                         " poles of degree " + std::to_string(spline->UDegree()) + " x " +
                                         std::to_string(spline->VDegree()) +
                                         (spline->IsURational() || spline->IsVRational() ? ", rational" : "");
      std::fprintf(stderr,
                   "dressup-trace: conic re-cut: the blend of %s extended by %zu sections past its walk's start "
                   "and %zu past its end; its surface %s\n",
                   body.edge_name(stripe.edge).c_str(), before.places.size(), after.places.size(), size.c_str());
    }
    if (chamfer_trace_on()) {
      // (MITCAD_DRESSUP_TRACE, mitcad#5042) Each blend: the faces it runs
      // along, its walk, and where its conic surface ends.
      std::fprintf(stderr,
                   "dressup-trace: conic re-cut: the blend of %s (face %d) along %s and %s: walk v [%.6g, %.6g], "
                   "the conic surface from A %.6g B %.6g (%s) to A %.6g B %.6g (%s); %zu meets, %zu ends, %s\n",
                   body.edge_name(stripe.edge).c_str(), stripe.face, traced_face(rolled, stripe.face_a).c_str(),
                   traced_face(rolled, stripe.face_b).c_str(), stripe.v0, stripe.v1, lo_a, lo_b,
                   !low.IsNull()       ? "an end's conic"
                   : lo_a == stripe.v0 ? "the walk's start"
                                       : "where its contacts start",
                   hi_a, hi_b,
                   !high.IsNull()      ? "an end's conic"
                   : hi_a == stripe.v1 ? "the walk's end"
                                       : "where its contacts end",
                   stripe.meets.size(), stripe.ends.size(),
                   stripe.seam >= 0 ? "a seam" : "no seam");
    }
  }

  // The new surfaces, and those of the faces that cut a blend.
  std::map<int, std::unique_ptr<Projector>> projectors;
  const auto projector = [&](int face) -> Projector& {
    auto found = projectors.find(face);
    if (found == projectors.end()) {
      const auto stripe = stripe_of_face.find(face);
      found = projectors
                  .emplace(face, stripe == stripe_of_face.end()
                                     ? std::make_unique<Projector>(rolled.face(face))
                                     : std::make_unique<Projector>(stripes[stripe->second].surface))
                  .first;
    }
    return *found->second;
  };
  // A face of the rolled body for an error's detail: a blend by the edge
  // it rounds, another face by its name (its index without one).
  const auto face_text = [&](int face) -> std::string {
    const auto stripe = stripe_of_face.find(face);
    if (stripe != stripe_of_face.end()) {
      return "the blend of " + body.edge_name(stripes[stripe->second].edge);
    }
    const NameList& names = rolled.face_names(face);
    return names.empty() ? "#" + std::to_string(face) : names.front();
  };
  // Where the cuts end off the contact lines (where three blends meet, or
  // blends and a face across them): the common point of the surfaces there,
  // from the rolling ball's. Where they end on a contact line (the contact
  // lines crossing, or reaching a face) the new surfaces pass as the old.
  std::map<int, TopoDS_Vertex> moved; // vertices of the rolled body
  std::set<int> stays;
  for (int cut : cuts) {
    const std::array<int, 2> faces = rolled.edge_faces(cut);
    const int blend = stripe_of_face.count(faces[0]) > 0 ? faces[0] : faces[1];
    const int rounded = stripes[stripe_of_face.at(blend)].edge;
    TopoDS_Vertex ends[2];
    TopExp::Vertices(rolled.edge(cut), ends[0], ends[1]);
    for (const TopoDS_Vertex& end : ends) {
      const int vertex = rolled.vertex_index(end);
      if (vertex < 0) {
        throw std::runtime_error("a fillet's blend ends at a vertex the body does not have");
      }
      if (moved.count(vertex) > 0 || stays.count(vertex) > 0) {
        continue;
      }
      const std::vector<int>& around = rolled.vertex_faces(vertex);
      bool contact = false;
      for (int face : around) {
        const auto found = stripe_of_face.find(face);
        contact = contact || (found != stripe_of_face.end() && on_contact(stripes[found->second], end).has_value());
      }
      if (contact) {
        stays.insert(vertex);
        continue;
      }
      if (around.size() != 3) {
        throw std::invalid_argument(
            unsupported_weighted(body, rounded, " whose blend is cut at a corner of other than three faces"));
      }
      std::vector<Projector*> three;
      std::string corner = "the corner of";
      for (int face : around) {
        three.push_back(&projector(face));
        corner += (three.size() == 1 ? " " : three.size() == 3 ? " and " : ", ") + face_text(face);
      }
      const gp_Pnt point = common_point(three, std::nullopt, BRep_Tool::Pnt(end), 1.0, corner);
      TopoDS_Vertex vertex_new;
      BRep_Builder().MakeVertex(vertex_new, point, kMeetFit);
      moved[vertex] = vertex_new;
    }
  }
  // The cuts: the intersections of the new surfaces, or of a new surface
  // and the face across it.
  std::vector<TopoDS_Edge> rebuilt;
  for (int cut : cuts) {
    const std::array<int, 2> faces = rolled.edge_faces(cut);
    Projector& one = projector(faces[0]);
    Projector& two = projector(faces[1]);
    const TopoDS_Edge old = TopoDS::Edge(rolled.edge(cut).Oriented(TopAbs_FORWARD));
    TopoDS_Vertex ends[2];
    TopExp::Vertices(old, ends[0], ends[1]);
    TopoDS_Vertex now[2];
    for (int i = 0; i < 2; ++i) {
      const auto found = moved.find(rolled.vertex_index(ends[i]));
      now[i] = found == moved.end() ? ends[i] : found->second;
    }
    const gp_Pnt from = BRep_Tool::Pnt(now[0]);
    const gp_Pnt to = BRep_Tool::Pnt(now[1]);
    const std::string place = "the cut between " + face_text(faces[0]) + " and " + face_text(faces[1]);
    if (chamfer_trace_on()) {
      // (MITCAD_DRESSUP_TRACE, mitcad#5042) Each cut: its faces, its ends
      // (moved to a common point or kept), and where its ends and the
      // rolling ball's middle lie on the surfaces that are to meet there.
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom_Curve> before = BRep_Tool::Curve(old, first, last);
      const gp_Pnt middle = before.IsNull() ? from : before->Value(0.5 * (first + last));
      std::fprintf(stderr,
                   "dressup-trace: conic re-cut: %s (faces %s; %s): from a %s end to a %s end, %s mm apart; the "
                   "start on one %s, on two %s; the rolling ball's middle on one %s, on two %s; the end on one %s, "
                   "on two %s\n",
                   place.c_str(), traced_face(rolled, faces[0]).c_str(), traced_face(rolled, faces[1]).c_str(),
                   now[0].IsSame(ends[0]) ? "kept" : "moved", now[1].IsSame(ends[1]) ? "kept" : "moved",
                   number_text(from.Distance(to)).c_str(), one.where(from).c_str(), two.where(from).c_str(), one.where(middle).c_str(),
                   two.where(middle).c_str(), one.where(to).c_str(), two.where(to).c_str());
    }
    std::pair<occ::handle<Geom_BSplineCurve>, double> made =
        meet_curve(one, two, from, to, old, kMeetPoints, place);
    if (made.second > kMeetFit) {
      made = meet_curve(one, two, from, to, old, kMoreMeetPoints, place);
    }
    const occ::handle<Geom_BSplineCurve>& curve = made.first;
    BRep_Builder builder;
    TopoDS_Edge edge;
    builder.MakeEdge(edge, curve, std::max(made.second, Precision::Confusion()));
    builder.Add(edge, now[0].Oriented(TopAbs_FORWARD));
    builder.Add(edge, now[1].Oriented(TopAbs_REVERSED));
    builder.Range(edge, curve->FirstParameter(), curve->LastParameter());
    replacements[cut] = edge;
    rebuilt.push_back(edge);
    if (stripe_of_face.count(faces[0]) == 0 || stripe_of_face.count(faces[1]) == 0) {
      reshape.Replace(old, edge);
    }
  }
  // The other faces' edges through a moved vertex (between two faces that
  // cut a blend): their curves, to the vertex where it moved.
  for (int e = 0; e < rolled.edge_count() && !moved.empty(); ++e) {
    if (replacements.count(e) > 0) {
      continue;
    }
    const TopoDS_Edge old = TopoDS::Edge(rolled.edge(e).Oriented(TopAbs_FORWARD));
    TopoDS_Vertex ends[2];
    TopExp::Vertices(old, ends[0], ends[1]);
    const auto found0 = moved.find(rolled.vertex_index(ends[0]));
    const auto found1 = moved.find(rolled.vertex_index(ends[1]));
    if (found0 == moved.end() && found1 == moved.end()) {
      continue;
    }
    const std::array<int, 2> faces = rolled.edge_faces(e);
    if (stripe_of_face.count(faces[0]) > 0 || stripe_of_face.count(faces[1]) > 0) {
      throw std::runtime_error("a fillet's contact line ends where its blend is cut");
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(old, first, last);
    if (curve.IsNull()) {
      throw std::runtime_error("an edge that cuts a fillet's blend has no curve");
    }
    TopoDS_Vertex now[2] = {found0 == moved.end() ? ends[0] : found0->second,
                            found1 == moved.end() ? ends[1] : found1->second};
    double at[2] = {first, last};
    for (int i = 0; i < 2; ++i) {
      if (now[i].IsSame(ends[i])) {
        continue;
      }
      const gp_Pnt point = BRep_Tool::Pnt(now[i]);
      GeomAPI_ProjectPointOnCurve projection(point, curve);
      std::optional<double> best;
      double distance = 0.0;
      for (int k = 1; k <= projection.NbPoints(); ++k) {
        double t = projection.Parameter(k);
        if (curve->IsPeriodic()) {
          const double period = curve->Period();
          t += period * std::round((at[i] - t) / period);
        }
        if (!best || std::abs(t - at[i]) < std::abs(*best - at[i])) {
          best = t;
          distance = projection.Distance(k);
        }
      }
      if (!best || distance > kOnFace) {
        throw std::runtime_error("a face that cuts a fillet's blend does not reach where the blends meet");
      }
      if (distance > BRep_Tool::Tolerance(now[i])) {
        BRep_Builder().UpdateVertex(now[i], 1.01 * distance);
      }
      at[i] = *best;
    }
    BRepBuilderAPI_MakeEdge made(curve, now[0], now[1], at[0], at[1]);
    if (!made.IsDone()) {
      throw std::runtime_error("a face that cuts a fillet's blend could not reach where the blends meet");
    }
    replacements[e] = made.Edge();
    rebuilt.push_back(made.Edge());
    reshape.Replace(old, made.Edge().Oriented(TopAbs_FORWARD));
  }
  for (Stripe& stripe : stripes) {
    reshape.Replace(rolled.face(stripe.face), blend_face(stripe.surface, rolled.face(stripe.face), rolled, replacements));
  }
  const TopoDS_Shape replaced = reshape.Apply(rolled.occt());
  ShapeFix_Edge fix;
  for (TopExp_Explorer face(replaced, TopAbs_FACE); face.More(); face.Next()) {
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      fix.FixAddPCurve(TopoDS::Edge(edge.Current()), TopoDS::Face(face.Current()), false, kFit);
    }
  }
  // The rebuilt edges' tolerances for their pcurves on the faces that cut
  // the blends, and the ends' conics' and seams' on the faces the blends
  // end on: an end's conic runs through the contact lines' points, which
  // the walk puts within kOnFace of the end's plane, not on it, and its
  // pcurve on the plane (added above) was never measured against it; on
  // an oblique end of the blend of two tubes it strayed past the edge's
  // tolerance (mitcad#5074). A curve on a plane is not stored: the kernel
  // projects the edge's curve onto the plane whenever it is asked for it, so
  // FixSameParameter, which measures the stored curves only, never saw it,
  // while the checker measured the projection and refused the edge (its
  // curve 5e-7 mm off the plane against the tolerance 1e-7 mm). Each
  // rebuilt edge's curve on a plane it bounds is stored first, then measured.
  for (TopExp_Explorer face(replaced, TopAbs_FACE); face.More(); face.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(face.Current()), false).GetType() != GeomAbs_Plane) {
      continue;
    }
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      for (const auto& [index, made] : replacements) {
        if (made.IsSame(edge.Current())) {
          BRepLib::BuildPCurveForEdgeOnPlane(TopoDS::Edge(edge.Current()), TopoDS::Face(face.Current()));
          break;
        }
      }
    }
  }
  for (const auto& [index, edge] : replacements) {
    fix.FixSameParameter(edge);
  }
  FaceNamer namer(replaced);
  namer.carry(*reshape.History(), rolled);
  namer.finish();
  // (mitcad#5042) Found valid, the re-cut is marked so, as a rounding's
  // result found valid is (dressup.cpp): a boolean on it then checks only
  // the faces it changes (is_valid_where_changed), not the whole body over
  // and over. Taken with its input's faults, it is not marked.
  const bool valid = BRepCheck_Analyzer(namer.result(), true, true).IsValid();
  namer.set_valid(valid);
  if (!valid) {
    // (mitcad#5042) Faults the rolled body has in faces the re-cut leaves
    // as they were are its input's, as the rolling ball's own result was
    // taken with them (inherited_faults_only, mitcad#5263: a stored body's
    // face whose outline crosses itself or whose wires are not oriented).
    // The re-cut refused a frame corner's re-cut for a plane and a cylinder
    // it never rebuilt: the checker found them unorientable, with no edge of
    // theirs refused, the faults of the stored body the rounding ran on
    // (cleaned of a face narrower than the import tolerance). A fault in a
    // face the re-cut made or rebuilt, in an edge beside one, or of the
    // shell or solid, still refuses it; the blends' rolling ball faces are
    // the ones it must change.
    ShapeMap touched;
    for (const Stripe& stripe : stripes) {
      touched.Add(rolled.face(stripe.face));
    }
    const bool inherited = inherited_faults_only(namer.result(), rolled.occt(), touched);
    if (chamfer_trace_on()) {
      std::vector<occ::handle<Geom_Surface>> surfaces;
      for (const Stripe& stripe : stripes) {
        surfaces.push_back(stripe.surface);
      }
      trace_invalid_recut(namer.result(), surfaces, replacements, cuts, rolled,
                          rolled_was ? *rolled_was : RolledBefore{}, body);
      std::fprintf(stderr, "dressup-trace: conic re-cut: %s\n",
                   inherited ? "its faults are all the rolled body's own, in faces it left as they were: taken"
                             : "a fault of its own: refused");
    }
    if (!inherited) {
      require_valid(namer.result(), "fillet"); // throws with the problem
    }
  }
  return with_vertices_tightened(namer.shape(), valid);
}

namespace {

// (mitcad#5042) The re-cut with its vertices wider than their faces cut
// down to what their edges need (detail::vertices_wider_than_their_faces),
// on a copy: such a tolerance swallows a face at the vertex, and the
// operations after the rounding fail there (mitcad#4463). A rounding's
// result is tightened only where it is then valid (dressup.cpp), so a body
// with its input's faults kept them: after a frame corner's weighted
// rounding, taken with a stored body's faults, two vertices of a cylinder
// held 0.458 mm, and every definition of the cut after it ran out of its
// time, where the cut took 0.05 s on the file's body. The copy is taken
// where no face at a tightened vertex gains a fault (a face faulty before
// may keep its faults, or lose some); else the re-cut stays as it is.
ShapePtr with_vertices_tightened(ShapePtr recut, bool valid) {
  if (vertices_wider_than_their_faces(recut->occt(), false) == 0) {
    return recut;
  }
  const ShapePtr tightened =
      changed_copy(*recut, [](const TopoDS_Shape& copy) { vertices_wider_than_their_faces(copy, true); });
  // (The copy has the re-cut's vertices in the same order.)
  std::vector<double> was;
  for (int v = 0; v < recut->vertex_count(); ++v) {
    was.push_back(BRep_Tool::Tolerance(TopoDS::Vertex(recut->vertex(v))));
  }
  ShapeMap moved;
  std::string changes;
  for (int v = 0; v < tightened->vertex_count(); ++v) {
    const TopoDS_Vertex vertex = TopoDS::Vertex(tightened->vertex(v));
    if (BRep_Tool::Tolerance(vertex) != was[static_cast<std::size_t>(v)]) {
      moved.Add(vertex);
      changes += (changes.empty() ? "" : ", ") + number_text(was[static_cast<std::size_t>(v)]) + " to " +
                 number_text(BRep_Tool::Tolerance(vertex)) + " mm";
    }
  }
  std::string gained;
  for (int f = 0; f < tightened->face_count() && gained.empty(); ++f) {
    bool at = false;
    for (TopExp_Explorer it(tightened->face(f), TopAbs_VERTEX); it.More() && !at; it.Next()) {
      at = moved.Contains(it.Current());
    }
    if (!at) {
      continue;
    }
    const std::set<std::string> before = face_fault_set(recut->face(f));
    for (const std::string& fault : face_fault_set(tightened->face(f))) {
      if (before.count(fault) == 0) {
        gained = fault;
      }
    }
  }
  if (chamfer_trace_on()) {
    std::fprintf(stderr, "dressup-trace: conic re-cut: vertices wider than their faces: %s; %s\n", changes.c_str(),
                 gained.empty() ? "tightened" : ("kept as they were: a face at one would gain " + gained).c_str());
  }
  if (!gained.empty()) {
    return recut;
  }
  if (valid) {
    tightened->set_checked_valid(true);
  }
  return tightened;
}

} // namespace

} // namespace mitcad::geometry::detail
