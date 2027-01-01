// SPDX-License-Identifier: MIT
//
// The integrals of a face over its surface, span by span with fixed Gauss
// rules (mitcad#140).
//
// The face's integral over its domain D in the parameter space is turned
// into one along D's boundary (Green's theorem), as OCCT's BRepGProp does:
//
//   integral over D of f du dv = integral along the boundary of F dv,
//   F(u, v) = integral of f(s, v) ds from the face's first u to u,
//
// or the same with u and v swapped (minus the boundary integral of G du).
// OCCT's fixed rule (BRepGProp_Gauss) takes one set of Gauss points across
// the whole face and along each whole boundary curve, at most 61. Its
// adaptive rule splits the boundary curves only: across the face it keeps
// SIntOrder points (6) per interval of the face's "knots" (a third of a
// turn of a cylinder; one interval for the whole curve of an extrusion or
// beyond a cylinder's first turn), as its error bound there starts at zero
// and is only set in a branch the loop never reaches; and it takes at most
// 32 * 61 + 1 = 1953 intervals per curve, so on a curve of more spans it
// zeroes the 1953rd before it is integrated and never comes back to it.
// Integrated from the face's first u across, that span's part is large on
// a thin face: a thread's crest bounded by helices stored as cubics of 2574
// spans lost 1.4 % of its area, the side of a prism over a closed spline of
// 200 spans moved the solid's centre by 0.009 mm. Here both integrals are
// split where the integrand is not smooth, into pieces short enough for a
// fixed rule:
//
// - across the face, at the surface's knots (B-spline surfaces, the curves
//   of extrusions and revolutions, the basis of offsets; read from the
//   B-splines themselves, as OCCT's intervals leave out the knots of a
//   B-spline of high degree, mitcad#5398, and those of an extruded or
//   revolved offset curve, mitcad#7155), every eighth of a
//   turn of an angle parameter (a cylinder's, a sphere's, a revolution's)
//   and in quarters of rational spans (an area's integrand, a square root,
//   has branch points near them);
// - along a boundary curve, at its knots, where it crosses a knot line of
//   the surface, at those steps of the surface's parameters it passes, and
//   every eighth of a turn along a circle;
// - on each piece Gauss points exact for the polynomial pieces' second
//   moments (8 for cubics), more for rational and offset geometry.
//
// The direction across is the one the surface needs fewer pieces in (along
// a cylinder's axis, not around it). The number of points is fixed by the
// geometry, so a face always measures the same.
//
// The integrals across the face are taken piece by piece for many boundary
// points at once (settle), so that a B-spline surface's evaluation keeps
// its span's polynomial from point to point; each point's sum still takes
// its pieces and points in order, so the result is the same to the last
// bit. The volume and surface integrals can be taken in one pass, and the
// volume integral of the face reversed with them (integrate_face_both,
// mitcad#4882).
//
// A B-spline face of many spans whose boundary curves have many pieces is
// not integrated across once for every boundary point (condense,
// mitcad#7336): over one whole piece across, the integral is a smooth
// function of the other parameter within a span of it (a polynomial for the
// volume), so the span's boundary points are first put onto a few nodes of
// that span, which hold the same sum, and the piece is evaluated there only.
//
// The integral of such a large B-spline face is kept (kept_integrals.hpp,
// mitcad#7336) and used again for the same face in the next body, also for
// one that a rigid motion placed elsewhere (face_sums, mitcad#8151).

#include "face_integral.hpp"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstddef>
#include <limits>
#include <memory>
#include <numeric>
#include <tuple>
#include <utility>
#include <vector>

#include <Adaptor3d_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BndLib_Add2dCurve.hxx>
#include <Bnd_Box2d.hxx>
#include <BRep_TFace.hxx>
#include <BRep_Tool.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom2d_OffsetCurve.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_OffsetCurve.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_DataMap.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Mat.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>
#include <gp_XYZ.hxx>
#include <math.hxx>
#include <math_Vector.hxx>

#include "kept_integrals.hpp"

namespace mitcad::analysis::detail {

namespace {

std::atomic<std::size_t> integrated_curves{0}; // curves_integrated()

constexpr double kPi = 3.14159265358979323846;
// The longest piece of an angle parameter: an eighth of a turn, where 8
// points integrate the second moments' terms (up to three times the
// angle) to rounding.
constexpr double kAngleStep = kPi / 4.0;
// Rational spans in quarters: the square root in an area's integrand has
// its branch points near a rational span (a circle scaled into an ellipse
// of 2 to 1, its 120 degree spans: 1e-7 off with 12 points per span).
constexpr int kRationalSplit = 4;
constexpr int kMinPoints = 8;
constexpr int kMaxPoints = 30;
constexpr double kMaxSteps = 1024.0;

// Gauss-Legendre points and weights on [-1, 1].
struct Rule {
  std::vector<double> points;
  std::vector<double> weights;
};

const Rule& gauss_rule(int n) {
  static const std::vector<Rule> rules = [] {
    std::vector<Rule> all(static_cast<std::size_t>(kMaxPoints) + 1);
    for (int k = 1; k <= kMaxPoints; ++k) {
      math_Vector points(1, k);
      math_Vector weights(1, k);
      math::GaussPoints(k, points);
      math::GaussWeights(k, weights);
      Rule& rule = all[static_cast<std::size_t>(k)];
      for (int i = 1; i <= k; ++i) {
        rule.points.push_back(points(i));
        rule.weights.push_back(weights(i));
      }
    }
    return all;
  }();
  return rules[static_cast<std::size_t>(std::min(std::max(n, 1), kMaxPoints))];
}

// The surface points a face's whole pieces across take before its boundary
// points are put onto nodes (FaceIntegrator::condense), and how many times
// fewer they must then be.
constexpr std::size_t kManyEvaluations = 1000000;
constexpr std::size_t kLeastGain = 4;
// The largest share the last Chebyshev coefficients of |N| over a span's
// nodes may have for the nodes to stand for the span.
constexpr double kResolved = 1e-9;
// The surface points a face's integral takes, one boundary point after
// another, before it is kept for the next body (kept_integrals.hpp).
constexpr std::size_t kKeptEvaluations = 10000;
// The pieces across a face, of 8 to 30 surface points each, between two
// questions whether to stop: under a millisecond on a B-spline surface.
constexpr std::size_t kAskEvery = 64;

// The Chebyshev points of [-1, 1], onto which values at any points between
// are put: for a function g that the polynomial through its values at the
// nodes gives, the sum of w g(t) over the points is the sum of the nodes'
// weights times g there.
class Nodes {
public:
  explicit Nodes(std::size_t count) {
    for (std::size_t j = 0; j < count; ++j) {
      const double angle = kPi * (2.0 * static_cast<double>(j) + 1.0) / (2.0 * static_cast<double>(count));
      points_.push_back(std::cos(angle));
      scales_.push_back((j % 2 == 0 ? 1.0 : -1.0) * std::sin(angle));
    }
    // The cosines of the two last coefficients.
    for (std::size_t back = 1; back <= 2; ++back) {
      for (std::size_t j = 0; j < count; ++j) {
        last_.push_back(std::cos(kPi * static_cast<double>(count - back) * (2.0 * static_cast<double>(j) + 1.0) /
                                 (2.0 * static_cast<double>(count))));
      }
    }
  }

  double point(std::size_t j) const { return points_[j]; }

  // Adds `weight` at `t` to the nodes' weights (barycentric interpolation).
  void put(double t, double weight, double* weights) const {
    double sum = 0.0;
    for (std::size_t j = 0; j < points_.size(); ++j) {
      const double away = t - points_[j];
      if (away == 0.0) {
        weights[j] += weight;
        return;
      }
      sum += scales_[j] / away;
    }
    for (std::size_t j = 0; j < points_.size(); ++j) {
      weights[j] += weight * (scales_[j] / (t - points_[j])) / sum;
    }
  }

  // Whether the values at the nodes give the function between them too:
  // their last two Chebyshev coefficients are nothing beside the largest
  // value.
  bool resolve(const std::vector<double>& values) const {
    double largest = 0.0;
    double coefficients[2] = {0.0, 0.0};
    for (std::size_t j = 0; j < points_.size(); ++j) {
      largest = std::max(largest, std::abs(values[j]));
      coefficients[0] += values[j] * last_[j];
      coefficients[1] += values[j] * last_[points_.size() + j];
    }
    const double share = 2.0 / static_cast<double>(points_.size());
    const double most = share * std::max(std::abs(coefficients[0]), std::abs(coefficients[1]));
    return most <= kResolved * largest;
  }

private:
  std::vector<double> points_;
  std::vector<double> scales_;
  std::vector<double> last_;
};

// Points for a polynomial piece of `degree`: the volume's second moments
// over it are of degree 5 degree - 1.
int polynomial_points(int degree) { return std::min(std::max((5 * degree + 2) / 2, kMinPoints), kMaxPoints); }

// GProp_GProps from the sums: mass, centre relative to the reference point
// and the matrix of inertia about it.
class FaceProps : public GProp_GProps {
public:
  FaceProps(const gp_Pnt& at, const Sums& s) : GProp_GProps(at) {
    dim = s.m;
    if (std::abs(dim) >= 1e-30) {
      g.SetCoord(s.x / dim, s.y / dim, s.z / dim);
    } else {
      dim = 0.0;
      g.SetCoord(0.0, 0.0, 0.0);
    }
    inertia = gp_Mat(s.yy + s.zz, -s.xy, -s.xz, -s.xy, s.xx + s.zz, -s.yz, -s.xz, -s.yz, s.xx + s.yy);
  }
};

bool angular_curve(GeomAbs_CurveType type) {
  switch (type) {
  case GeomAbs_Circle:
  case GeomAbs_Ellipse:
  case GeomAbs_Hyperbola:
  case GeomAbs_OffsetCurve:
  case GeomAbs_OtherCurve:
    return true;
  default:
    return false;
  }
}

template <class Curve>
int curve_points(const Curve& curve) {
  switch (curve.GetType()) {
  case GeomAbs_BezierCurve:
  case GeomAbs_BSplineCurve:
    return std::min(polynomial_points(curve.Degree()) + (curve.IsRational() ? 4 : 0), kMaxPoints);
  case GeomAbs_OffsetCurve:
  case GeomAbs_OtherCurve:
    return 12;
  default:
    return kMinPoints;
  }
}

template <class Curve>
int curve_split(const Curve& curve) {
  const GeomAbs_CurveType type = curve.GetType();
  return (type == GeomAbs_BezierCurve || type == GeomAbs_BSplineCurve) && curve.IsRational() ? kRationalSplit : 1;
}

// One parameter direction of the surface.
struct Direction {
  double first = 0.0;
  double last = 0.0;
  bool angular = false;
  int split = 1; // pieces per span
  int points = kMinPoints;
  std::vector<double> breaks; // knots inside (first, last), sorted
  std::vector<double> cuts;   // breaks, every kAngleStep of an angle, spans split

  void finish() {
    cuts = breaks;
    if (angular) {
      // At most kMaxSteps (a parameter taken as an angle may be a length).
      const int steps = static_cast<int>(std::min(std::ceil((last - first) / kAngleStep), kMaxSteps));
      for (int k = 1; k < steps; ++k) {
        cuts.push_back(first + (last - first) * k / steps);
      }
    }
    if (split > 1) {
      std::vector<double> ends{first};
      ends.insert(ends.end(), breaks.begin(), breaks.end());
      ends.push_back(last);
      for (std::size_t k = 0; k + 1 < ends.size(); ++k) {
        for (int j = 1; j < split; ++j) {
          cuts.push_back(ends[k] + (ends[k + 1] - ends[k]) * j / split);
        }
      }
    }
    std::sort(cuts.begin(), cuts.end());
    cuts.erase(std::unique(cuts.begin(), cuts.end()), cuts.end());
  }

  // The pieces a stretch from a to b of this parameter takes: one more
  // than the cuts inside it (a boundary curve is already split where it
  // crosses a knot, so only the angle steps and split spans count).
  double pieces(double a, double b) const {
    if (cuts.size() == breaks.size()) {
      return 1.0;
    }
    const auto low = std::upper_bound(cuts.begin(), cuts.end(), std::min(a, b));
    const auto high = std::lower_bound(cuts.begin(), cuts.end(), std::max(a, b));
    return 1.0 + static_cast<double>(high > low ? high - low : 0);
  }
};

// Whether a patch's weights vary along its U poles (`u`) and along its V
// poles (`v`). OCCT's IsURational and IsVRational name them the other way
// round (a cylinder converted to a B-spline, its circles along U, is
// "V rational"), so the weights are read here.
template <class Patch>
void weights_vary(const Patch& patch, bool& u, bool& v) {
  u = false;
  v = false;
  if (!patch.IsURational() && !patch.IsVRational()) {
    return;
  }
  for (int i = 1; i <= patch.NbUPoles(); ++i) {
    for (int j = 1; j <= patch.NbVPoles(); ++j) {
      const double w = patch.Weight(i, j);
      u = u || (i > 1 && std::abs(w - patch.Weight(i - 1, j)) > 1e-12 * std::abs(w));
      v = v || (j > 1 && std::abs(w - patch.Weight(i, j - 1)) > 1e-12 * std::abs(w));
    }
  }
}

// Which of the surface's parameters are angles, and the points their
// pieces need.
void describe(const Adaptor3d_Surface& surface, Direction& u, Direction& v) {
  switch (surface.GetType()) {
  case GeomAbs_Plane:
    break;
  case GeomAbs_Cylinder:
  case GeomAbs_Cone:
    u.angular = true;
    break;
  case GeomAbs_Sphere:
  case GeomAbs_Torus:
    u.angular = true;
    v.angular = true;
    break;
  case GeomAbs_BezierSurface:
  case GeomAbs_BSplineSurface: {
    bool u_rational = false;
    bool v_rational = false;
    if (surface.GetType() == GeomAbs_BSplineSurface) {
      weights_vary(*surface.BSpline(), u_rational, v_rational);
    } else {
      weights_vary(*surface.Bezier(), u_rational, v_rational);
    }
    u.points = std::min(polynomial_points(surface.UDegree()) + (u_rational ? 4 : 0), kMaxPoints);
    v.points = std::min(polynomial_points(surface.VDegree()) + (v_rational ? 4 : 0), kMaxPoints);
    u.split = u_rational ? kRationalSplit : 1;
    v.split = v_rational ? kRationalSplit : 1;
    break;
  }
  case GeomAbs_SurfaceOfRevolution: {
    u.angular = true;
    const occ::handle<Adaptor3d_Curve> curve = surface.BasisCurve();
    v.angular = angular_curve(curve->GetType());
    v.points = curve_points(*curve);
    v.split = curve_split(*curve);
    break;
  }
  case GeomAbs_SurfaceOfExtrusion: {
    const occ::handle<Adaptor3d_Curve> curve = surface.BasisCurve();
    u.angular = angular_curve(curve->GetType());
    u.points = curve_points(*curve);
    u.split = curve_split(*curve);
    break;
  }
  case GeomAbs_OffsetSurface:
    describe(*surface.BasisSurface(), u, v);
    u.points = std::min(u.points + 4, kMaxPoints);
    v.points = std::min(v.points + 4, kMaxPoints);
    break;
  default:
    u.angular = true;
    v.angular = true;
    u.points = 12;
    v.points = 12;
    break;
  }
}

// `values` from index `from` on sorted, each within OCCT's parametric
// confusion of the one before dropped (a periodic B-spline's first and last
// knots a period apart, repeated).
void sort_apart(std::vector<double>& values, std::size_t from) {
  std::sort(values.begin() + static_cast<std::ptrdiff_t>(from), values.end());
  std::size_t kept = from;
  for (std::size_t i = from; i < values.size(); ++i) {
    if (kept == from || values[i] - values[kept - 1] > Precision::PConfusion()) {
      values[kept++] = values[i];
    }
  }
  values.resize(kept);
}

// A B-spline's knots inside (first, last), those of a periodic one repeated
// over every period the range reaches. They are read from the B-spline
// itself: OCCT's NbIntervals(GeomAbs_CN) gives a non-periodic B-spline one
// interval wherever its degree exceeds its knots' largest multiplicity by
// four or more, which it counts as CN. A screw surface's helices (degree
// 7, simple knots) then had no breaks along them, so a rounded thread's arc
// joined over all its turns was integrated along the helix in one piece of
// 18 points. Its volume and its moment along the axis came out right,
// but about a point off the axis (a body's vertex mean) its moments across
// the axis were 3 % off, so its body's centre of mass lay 0.0115 mm off in
// a test and 0.13 to 0.16 mm off in an imported design (mitcad#5398).
void add_knots(const NCollection_Array1<double>& knots, bool periodic, double period, double first, double last,
               std::vector<double>& breaks) {
  for (int i = knots.Lower(); i <= knots.Upper(); ++i) {
    double knot = knots(i);
    if (periodic && period > 0.0) {
      // (Moved to the last copy at or before `first`, then on a period at a time.)
      knot -= std::ceil((knot - first) / period) * period;
      for (; knot < last; knot += period) {
        if (knot > first) {
          breaks.push_back(knot);
        }
      }
    } else if (knot > first && knot < last) {
      breaks.push_back(knot);
    }
  }
}

// The B-spline an offset curve is an offset of (its parameters are the
// offset's), through trims and offsets of offsets; null for another basis.
template <class Spline, class Trimmed, class Offset, class Curve>
occ::handle<Spline> offset_spline(occ::handle<Curve> curve) {
  while (!curve.IsNull()) {
    if (const auto offset = occ::down_cast<Offset>(curve)) {
      curve = offset->BasisCurve();
    } else if (const auto trimmed = occ::down_cast<Trimmed>(curve)) {
      curve = trimmed->BasisCurve();
    } else {
      break;
    }
  }
  return occ::down_cast<Spline>(curve);
}

// The knots of the basis curve of an extrusion or a revolution inside
// (first, last), a B-spline's or an offset's of one; whether the curve is
// either. OCCT gives the surface of an offset curve one interval whatever
// its basis (GeomAdaptor_Surface::NbUIntervals and NbVIntervals ask the
// curve only when it is a B-spline): the outside of a thin wall along a
// closed spline, whose offset turns sharply at a knot inside a face, was
// integrated across that knot in one piece, and the wall's volume came out
// 0.2 % low (mitcad#7155).
bool curve_knots(const Adaptor3d_Curve& curve, double first, double last, std::vector<double>& breaks) {
  occ::handle<Geom_BSplineCurve> spline;
  if (curve.GetType() == GeomAbs_BSplineCurve) {
    spline = curve.BSpline();
  } else if (curve.GetType() == GeomAbs_OffsetCurve) {
    spline = offset_spline<Geom_BSplineCurve, Geom_TrimmedCurve, Geom_OffsetCurve>(
        occ::handle<Geom_Curve>(curve.OffsetCurve()));
  }
  if (spline.IsNull()) {
    return false;
  }
  add_knots(spline->Knots(), spline->IsPeriodic(), spline->IsPeriodic() ? spline->Period() : 0.0, first, last,
            breaks);
  return true;
}

// The surface's B-spline knots in one direction inside (first, last), as
// surface_breaks takes them (an offset's those of its basis); whether that
// direction is a B-spline's.
bool surface_knots(const Adaptor3d_Surface& surface, bool along_u, double first, double last,
                   std::vector<double>& breaks) {
  switch (surface.GetType()) {
  case GeomAbs_BSplineSurface: {
    const occ::handle<Geom_BSplineSurface> spline = surface.BSpline();
    if (along_u) {
      add_knots(spline->UKnots(), spline->IsUPeriodic(), spline->IsUPeriodic() ? spline->UPeriod() : 0.0, first,
                last, breaks);
    } else {
      add_knots(spline->VKnots(), spline->IsVPeriodic(), spline->IsVPeriodic() ? spline->VPeriod() : 0.0, first,
                last, breaks);
    }
    return true;
  }
  case GeomAbs_SurfaceOfExtrusion:
    return along_u && curve_knots(*surface.BasisCurve(), first, last, breaks);
  case GeomAbs_SurfaceOfRevolution:
    return !along_u && curve_knots(*surface.BasisCurve(), first, last, breaks);
  case GeomAbs_OffsetSurface:
    return surface_knots(*surface.BasisSurface(), along_u, first, last, breaks);
  default:
    return false;
  }
}

// The surface's knots inside its bounds in one direction: a B-spline's own
// (surface_knots), else where OCCT's intervals end.
std::vector<double> surface_breaks(const BRepAdaptor_Surface& surface, bool along_u) {
  std::vector<double> breaks;
  try {
    const double first = along_u ? surface.FirstUParameter() : surface.FirstVParameter();
    const double last = along_u ? surface.LastUParameter() : surface.LastVParameter();
    if (surface_knots(surface, along_u, first, last, breaks)) {
      sort_apart(breaks, 0);
      return breaks;
    }
  } catch (const Standard_Failure&) {
    breaks.clear();
  }
  try {
    const int count = along_u ? surface.NbUIntervals(GeomAbs_CN) : surface.NbVIntervals(GeomAbs_CN);
    if (count > 1) {
      NCollection_Array1<double> bounds(1, count + 1);
      if (along_u) {
        surface.UIntervals(bounds, GeomAbs_CN);
      } else {
        surface.VIntervals(bounds, GeomAbs_CN);
      }
      for (int i = 2; i <= count; ++i) {
        breaks.push_back(bounds(i));
      }
    }
  } catch (const Standard_Failure&) {
    breaks.clear();
  }
  std::sort(breaks.begin(), breaks.end());
  return breaks;
}

// The parameters of a boundary curve where its pieces join: its knots (a
// B-spline's own or those of the B-spline it is an offset of, as add_knots
// says why, else where OCCT's intervals end).
std::vector<double> curve_breaks(const Geom2dAdaptor_Curve& curve) {
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  std::vector<double> breaks{first};
  if (curve.GetType() == GeomAbs_BSplineCurve || curve.GetType() == GeomAbs_OffsetCurve) {
    try {
      const occ::handle<Geom2d_BSplineCurve> spline =
          curve.GetType() == GeomAbs_BSplineCurve
              ? curve.BSpline()
              : offset_spline<Geom2d_BSplineCurve, Geom2d_TrimmedCurve, Geom2d_OffsetCurve>(curve.Curve());
      if (!spline.IsNull()) {
        add_knots(spline->Knots(), spline->IsPeriodic(), spline->IsPeriodic() ? spline->Period() : 0.0, first, last,
                  breaks);
        sort_apart(breaks, 1);
        breaks.push_back(last);
        return breaks;
      }
    } catch (const Standard_Failure&) {
      breaks.resize(1);
    }
  }
  try {
    const int count = curve.NbIntervals(GeomAbs_CN);
    if (count > 1) {
      NCollection_Array1<double> bounds(1, count + 1);
      curve.Intervals(bounds, GeomAbs_CN);
      for (int i = 2; i <= count; ++i) {
        if (bounds(i) > first && bounds(i) < last) {
          breaks.push_back(bounds(i));
        }
      }
    }
  } catch (const Standard_Failure&) {
    breaks.resize(1);
  }
  std::sort(breaks.begin(), breaks.end());
  breaks.push_back(last);
  return breaks;
}

// The sums of both integrands at once: the volume's (r.N) and the
// surface's (|N|), each kept only when wanted (the other stays zero).
struct Pair {
  Sums volume;
  Sums surface;

  void add(const Pair& other, double weight) {
    volume.add(other.volume, weight);
    surface.add(other.surface, weight);
  }
};

// The divergence theorem: the volume r.N / 3, its moments r r.N / 4 and
// r r r.N / 5.
Sums volume_of(const Sums& total) {
  Sums volume;
  volume.add(total, 1.0);
  volume.m /= 3.0;
  volume.x /= 4.0;
  volume.y /= 4.0;
  volume.z /= 4.0;
  volume.xx /= 5.0;
  volume.yy /= 5.0;
  volume.zz /= 5.0;
  volume.xy /= 5.0;
  volume.xz /= 5.0;
  volume.yz /= 5.0;
  return volume;
}

// The sums of the face reversed: every one negated, as integrating the
// reversed face gives them to the last bit (its normal is the negated one,
// and a negated product or sum rounds to the negated value).
Sums negated(const Sums& s) {
  Sums out;
  out.m = -s.m;
  out.x = -s.x;
  out.y = -s.y;
  out.z = -s.z;
  out.xx = -s.xx;
  out.yy = -s.yy;
  out.zz = -s.zz;
  out.xy = -s.xy;
  out.xz = -s.xz;
  out.yz = -s.yz;
  return out;
}

// The sums of the same integrand about another point, `d` from the new one
// to the old: times 1, r + d and (r + d) (r + d).
Sums moved(const Sums& s, const gp_Vec& d) {
  Sums out = s;
  out.x += d.X() * s.m;
  out.y += d.Y() * s.m;
  out.z += d.Z() * s.m;
  out.xx += 2.0 * d.X() * s.x + d.X() * d.X() * s.m;
  out.yy += 2.0 * d.Y() * s.y + d.Y() * d.Y() * s.m;
  out.zz += 2.0 * d.Z() * s.z + d.Z() * d.Z() * s.m;
  out.xy += d.X() * s.y + d.Y() * s.x + d.X() * d.Y() * s.m;
  out.xz += d.X() * s.z + d.Z() * s.x + d.X() * d.Z() * s.m;
  out.yz += d.Y() * s.z + d.Z() * s.y + d.Y() * d.Z() * s.m;
  return out;
}

// A kept face's sums about `at`, of the face reversed when it is.
Pair about(const KeptIntegral& kept, const gp_Pnt& at, bool reversed) {
  const gp_Vec d(at, kept.at);
  Pair out;
  out.volume = kept.sums.volume;
  out.volume.add(kept.sums.normal[0], d.X());
  out.volume.add(kept.sums.normal[1], d.Y());
  out.volume.add(kept.sums.normal[2], d.Z());
  out.volume = moved(out.volume, d);
  if (reversed) {
    out.volume = negated(out.volume);
  }
  out.surface = moved(kept.sums.surface, d);
  return out;
}

class FaceIntegrator {
public:
  FaceIntegrator(const TopoDS_Face& face, const gp_Pnt& at, bool volume, bool surface, Across across = Across::Auto)
      : forward_(TopoDS::Face(face.Oriented(TopAbs_FORWARD))), surface_(forward_, true),
        reversed_(face.Orientation() == TopAbs_REVERSED), at_(at), want_volume_(volume), want_surface_(surface),
        across_(across) {
    u_.first = surface_.FirstUParameter();
    u_.last = surface_.LastUParameter();
    v_.first = surface_.FirstVParameter();
    v_.last = surface_.LastVParameter();
    widen_past_trim();
  }

  bool finite() const {
    return !Precision::IsInfinite(u_.first) && !Precision::IsInfinite(u_.last) &&
           !Precision::IsInfinite(v_.first) && !Precision::IsInfinite(v_.last);
  }

  // Takes `points` points in each piece at most, across the face and along
  // its boundary (quick_area).
  void limit_points(int points) { most_points_ = points; }

  // Asks `stop` as it goes (null or empty: never), and throws Stopped.
  void stop_on(const StopAsked* stop) { stop_ = stop != nullptr && *stop ? stop : nullptr; }

  // The pieces the surface alone is cut into, both ways together.
  static std::size_t surface_pieces(const TopoDS_Face& face) {
    const BRepAdaptor_Surface surface(face, true);
    return (surface_breaks(surface, true).size() + 1) * (surface_breaks(surface, false).size() + 1);
  }

  // The face's sums of the integrands wanted (the volume's before the
  // divergence theorem's factors, volume_of).
  Pair run() {
    lay_out();
    return settled();
  }

  // The same once laid out.
  Pair settled() {
    Pair total;
    settle(total);
    return total;
  }

  // The surface points the integral takes, one boundary point after
  // another, once laid out.
  std::size_t evaluations_ahead() const {
    const Direction& inner = along_u_ ? u_ : v_;
    std::size_t pieces = 0;
    for (const Query& q : queries_) {
      if (inner.first < q.to) {
        pieces += static_cast<std::size_t>(std::lower_bound(inner.cuts.begin(), inner.cuts.end(), q.to) -
                                           inner.cuts.begin()) +
                  1;
      }
    }
    return pieces * gauss_rule(inner.points).points.size();
  }

  // The forward face's sums about a point of its own, once laid out, to be
  // kept: the point depends on the face alone.
  std::shared_ptr<const KeptIntegral> settled_on_its_own() {
    auto own = std::make_shared<KeptIntegral>();
    at_ = surface_.Value(0.5 * (u_.first + u_.last), 0.5 * (v_.first + v_.last));
    reversed_ = false;
    own->at = at_;
    settle(own->sums);
    own->cost = cost();
    return own;
  }

  // The points of the boundary integral (queries_).
  void lay_out() {
    describe(surface_, u_, v_);
    u_.points = std::min(u_.points, most_points_);
    v_.points = std::min(v_.points, most_points_);
    u_.breaks = surface_breaks(surface_, true);
    v_.breaks = surface_breaks(surface_, false);
    u_.finish();
    v_.finish();
    along_u_ = across_ == Across::Auto ? u_.cuts.size() <= v_.cuts.size() : across_ == Across::U;

    if (forward_.NbChildren() == 0) {
      // Natural bounds: the rectangle's side at the far end of the inner
      // parameter is the only one that adds anything.
      if (along_u_) {
        boundary(Geom2dAdaptor_Curve(new Geom2d_Line(gp_Pnt2d(u_.last, v_.first), gp_Dir2d(0.0, 1.0)), 0.0,
                                     v_.last - v_.first));
      } else {
        boundary(Geom2dAdaptor_Curve(new Geom2d_Line(gp_Pnt2d(u_.last, v_.last), gp_Dir2d(-1.0, 0.0)), 0.0,
                                     u_.last - u_.first));
      }
    } else {
      TopLoc_Location location;
      const occ::handle<Geom_Surface> geometry = BRep_Tool::Surface(forward_, location);
      std::vector<Piece> pieces;
      for (TopExp_Explorer it(forward_, TopAbs_EDGE); it.More(); it.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
        const TopAbs_Orientation orientation = edge.Orientation();
        if (orientation != TopAbs_FORWARD && orientation != TopAbs_REVERSED) {
          continue;
        }
        double first = 0.0;
        double last = 0.0;
        occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, geometry, location, first, last);
        if (curve.IsNull()) {
          // As OCCT: a face with an edge off its surface measures nothing.
          queries_.clear();
          return;
        }
        if (orientation == TopAbs_REVERSED) {
          const double start = first;
          first = curve->ReversedParameter(last);
          last = curve->ReversedParameter(start);
          curve = curve->Reversed();
        }
        boundary(Geom2dAdaptor_Curve(curve, first, last));
        pieces.push_back(
            {curve->Value(first), curve->Value(last), TopExp::FirstVertex(edge, true), TopExp::LastVertex(edge, true)});
      }
      close_gaps(pieces);
    }
  }

  IntegralCost cost() const {
    IntegralCost cost;
    cost.surface = static_cast<int>(surface_.GetType());
    cost.across_pieces = (along_u_ ? u_ : v_).cuts.size() + 1;
    cost.along_pieces = (along_u_ ? v_ : u_).cuts.size() + 1;
    cost.curves = curves_;
    cost.boundary_points = points_;
    cost.evaluations = evaluations_;
    cost.across_u = along_u_;
    cost.clamped = clamped_;
    cost.next_curves = next_curves_;
    return cost;
  }

private:
  void ask() const {
    if (stop_ != nullptr && ++pieces_taken_ % kAskEvery == 0 && (*stop_)()) {
      throw Stopped();
    }
  }

  // A point of the boundary integral: the integral across the face from
  // its first inner parameter to `to`, at `other` of the outer one, times
  // `weight`.
  struct Query {
    double to = 0.0;
    double other = 0.0;
    double weight = 0.0;
  };

  // The points of the boundary integral, a chunk at a time: each one's
  // integral across the face as `across` took it, piece by piece from the
  // face's first inner parameter with the same points in the same order
  // (so each sum is the same to the last bit), but each piece for all the
  // points of the chunk at once, ordered by their outer parameter. A
  // B-spline surface (and a swept one's curve) keeps the polynomial of the
  // span it last evaluated and builds it anew in another span: point after
  // point across the face, every piece was a new span (mitcad#4882: a
  // 225-face body's integrals took over 30 s); piece by piece, the points
  // in one span of the outer parameter share it. The sums are then added
  // in the boundary's order, as before. (Total: a Pair, or the FaceSums of
  // an integral to be kept.)
  template <class Total>
  void settle(Total& total) {
    if (condense(total)) {
      queries_.clear();
      return;
    }
    const Direction& inner = along_u_ ? u_ : v_;
    const Rule& rule = gauss_rule(inner.points);
    const std::vector<double>& cuts = inner.cuts;
    constexpr std::size_t kChunk = 4096;
    std::vector<Total> sums;
    std::vector<std::size_t> full; // the whole pieces before `to`
    std::vector<std::size_t> order;
    const auto key = [](double other) { return std::isnan(other) ? std::numeric_limits<double>::infinity() : other; };
    for (std::size_t start = 0; start < queries_.size(); start += kChunk) {
      const std::size_t count = std::min(kChunk, queries_.size() - start);
      const Query* chunk = queries_.data() + start;
      sums.assign(count, Total());
      full.assign(count, 0);
      order.resize(count);
      std::size_t most = 0;
      for (std::size_t k = 0; k < count; ++k) {
        order[k] = k;
        if (inner.first < chunk[k].to) {
          // (The cuts are sorted: those before `to` come first.)
          full[k] = static_cast<std::size_t>(std::lower_bound(cuts.begin(), cuts.end(), chunk[k].to) - cuts.begin());
          most = std::max(most, full[k]);
        }
      }
      std::stable_sort(order.begin(), order.end(),
                       [&](std::size_t a, std::size_t b) { return key(chunk[a].other) < key(chunk[b].other); });
      for (std::size_t piece = 0; piece < most; ++piece) {
        const double from = piece == 0 ? inner.first : cuts[piece - 1];
        const double end = cuts[piece];
        const double middle = 0.5 * (from + end);
        const double half = 0.5 * (end - from);
        for (const std::size_t k : order) {
          if (full[k] > piece) {
            across_piece(rule, middle, half, chunk[k].other, sums[k]);
          }
        }
      }
      // The last piece of each, up to its `to`.
      for (const std::size_t k : order) {
        if (inner.first < chunk[k].to) {
          const double from = full[k] == 0 ? inner.first : cuts[full[k] - 1];
          across_piece(rule, 0.5 * (from + chunk[k].to), 0.5 * (chunk[k].to - from), chunk[k].other, sums[k]);
        }
      }
      for (std::size_t k = 0; k < count; ++k) {
        total.add(sums[k], chunk[k].weight);
      }
    }
    queries_.clear();
  }

  // The same sums for a B-spline face of many spans with many boundary
  // points, its whole pieces across evaluated at a few nodes of each span of
  // the outer parameter instead of at every boundary point (mitcad#7336: a
  // face of 45 x 97 spans with 70 056 boundary points took 20 million
  // surface points, 2.5 s, each time a body with it was measured, and an
  // import's replay of four joins measured four such faces 17 times). False,
  // with nothing added, for any other face.
  //
  // Within one span of the outer parameter a whole piece's integral is a
  // polynomial of degree 5 degree - 1 at most for the volume, which twice
  // the span's Gauss points as nodes give exactly, and a smooth function for
  // the area. Whether the nodes resolve it is looked at piece by piece on
  // |N|, whichever integrals are wanted (so that each comes out the same on
  // its own and in one pass); where they do not (a surface folded inside a
  // span), that piece is integrated at the boundary points themselves.
  template <class Total>
  bool condense(Total& total) const {
    const GeomAbs_SurfaceType type = surface_.GetType();
    if ((type != GeomAbs_BSplineSurface && type != GeomAbs_BezierSurface) || most_points_ < kMaxPoints) {
      return false;
    }
    const Direction& inner = along_u_ ? u_ : v_;
    const Direction& outer = along_u_ ? v_ : u_;
    const Rule& rule = gauss_rule(inner.points);
    const std::size_t node_count = 2 * static_cast<std::size_t>(outer.points);
    // Each boundary point's whole pieces across and its span of the outer
    // parameter, and the most whole pieces of a span's points.
    std::vector<std::size_t> full(queries_.size(), 0);
    std::vector<std::size_t> span(queries_.size(), 0);
    std::vector<std::size_t> most(outer.cuts.size() + 1, 0);
    std::size_t pieces = 0;
    for (std::size_t k = 0; k < queries_.size(); ++k) {
      const Query& q = queries_[k];
      if (!std::isfinite(q.to) || !std::isfinite(q.other) || !std::isfinite(q.weight)) {
        return false;
      }
      if (inner.first < q.to) {
        full[k] = static_cast<std::size_t>(std::lower_bound(inner.cuts.begin(), inner.cuts.end(), q.to) -
                                           inner.cuts.begin());
      }
      span[k] = static_cast<std::size_t>(std::upper_bound(outer.cuts.begin(), outer.cuts.end(), q.other) -
                                         outer.cuts.begin());
      most[span[k]] = std::max(most[span[k]], full[k]);
      pieces += full[k];
    }
    const std::size_t blocks = std::accumulate(most.begin(), most.end(), std::size_t{0});
    if (pieces * rule.points.size() < kManyEvaluations || pieces < kLeastGain * blocks * node_count) {
      return false;
    }
    const Nodes nodes(node_count);
    // (By span, then by the piece the point lies in, so that the surface
    // keeps its span from point to point.)
    std::vector<std::size_t> order(queries_.size());
    std::iota(order.begin(), order.end(), std::size_t{0});
    std::stable_sort(order.begin(), order.end(), [&](std::size_t a, std::size_t b) {
      return std::tie(span[a], full[a], queries_[a].other) < std::tie(span[b], full[b], queries_[b].other);
    });
    std::vector<double> weights; // the nodes' for the first piece, the second, ...
    std::vector<double> lengths(node_count);
    std::vector<Total> sums(node_count);
    for (std::size_t begin = 0, end = 0; begin < order.size(); begin = end) {
      const std::size_t at = span[order[begin]];
      while (end < order.size() && span[order[end]] == at) {
        ++end;
      }
      const double low = at == 0 ? outer.first : outer.cuts[at - 1];
      const double high = at == outer.cuts.size() ? outer.last : outer.cuts[at];
      const double centre = 0.5 * (low + high);
      const double reach = 0.5 * (high - low);
      // A point counts for every piece before its own: put under the last of
      // them, then summed from the last piece back.
      weights.assign(most[at] * node_count, 0.0);
      for (std::size_t i = begin; i < end; ++i) {
        const Query& q = queries_[order[i]];
        if (const std::size_t whole = full[order[i]]; whole > 0) {
          nodes.put((q.other - centre) / reach, q.weight, &weights[(whole - 1) * node_count]);
        }
      }
      for (std::size_t j = weights.size(); j > node_count; --j) {
        weights[j - 1 - node_count] += weights[j - 1];
      }
      for (std::size_t piece = 0; piece < most[at]; ++piece) {
        const double from = piece == 0 ? inner.first : inner.cuts[piece - 1];
        const double middle = 0.5 * (from + inner.cuts[piece]);
        const double half = 0.5 * (inner.cuts[piece] - from);
        for (std::size_t j = 0; j < node_count; ++j) {
          sums[j] = Total();
          lengths[j] = 0.0;
          across_piece(rule, middle, half, centre + reach * nodes.point(j), sums[j], &lengths[j]);
        }
        if (nodes.resolve(lengths)) {
          for (std::size_t j = 0; j < node_count; ++j) {
            total.add(sums[j], weights[piece * node_count + j]);
          }
          continue;
        }
        for (std::size_t i = begin; i < end; ++i) {
          if (full[order[i]] > piece) {
            const Query& q = queries_[order[i]];
            Total one;
            across_piece(rule, middle, half, q.other, one);
            total.add(one, q.weight);
          }
        }
      }
      // The last piece of each point, up to its `to`.
      for (std::size_t i = begin; i < end; ++i) {
        const Query& q = queries_[order[i]];
        if (inner.first < q.to) {
          const std::size_t whole = full[order[i]];
          const double from = whole == 0 ? inner.first : inner.cuts[whole - 1];
          Total one;
          across_piece(rule, 0.5 * (from + q.to), 0.5 * (q.to - from), q.other, one);
          total.add(one, q.weight);
        }
      }
    }
    return true;
  }

  // One piece of an integral across the face: the inner parameter from
  // middle - half to middle + half, at `other` of the outer one. `length`,
  // where given, gets the integral of |N| over it added, whichever integrals
  // are wanted.
  template <class Total>
  void across_piece(const Rule& rule, double middle, double half, double other, Total& sums,
                    double* length = nullptr) const {
    ask();
    for (std::size_t i = 0; i < rule.points.size(); ++i) {
      const double s = middle + half * rule.points[i];
      const double weight = rule.weights[i] * half;
      const gp_Vec normal = along_u_ ? add_point(s, other, weight, sums) : add_point(other, s, weight, sums);
      if (length != nullptr) {
        *length += weight * normal.Magnitude();
      }
    }
  }

  // A face on a trimmed surface may run past the trim where its basis
  // surface goes on (a fillet's corner extends a cone stored trimmed at its
  // rim, OCCT port patch 0490, mitcad#236): the face's bounds then clip its
  // boundary curves at the trim (BRepTools::UVBounds clips them to the
  // surface's bounds), and the clamp below cut the face there. The bounds
  // are widened to the boundary curves' extent within the basis surface's
  // own bounds in each direction that is not periodic.
  void widen_past_trim() {
    TopLoc_Location location;
    const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
        occ::down_cast<Geom_RectangularTrimmedSurface>(BRep_Tool::Surface(forward_, location));
    if (trimmed.IsNull()) {
      return;
    }
    Bnd_Box2d box;
    for (TopExp_Explorer it(forward_, TopAbs_EDGE); it.More(); it.Next()) {
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom2d_Curve> curve =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(it.Current()), forward_, first, last);
      if (!curve.IsNull()) {
        BndLib_Add2dCurve::Add(curve, first, last, 0.0, box);
      }
    }
    if (box.IsVoid()) {
      return;
    }
    double umin = 0.0, vmin = 0.0, umax = 0.0, vmax = 0.0;
    box.Get(umin, vmin, umax, vmax);
    const occ::handle<Geom_Surface>& basis = trimmed->BasisSurface();
    double bu1 = 0.0, bu2 = 0.0, bv1 = 0.0, bv2 = 0.0;
    basis->Bounds(bu1, bu2, bv1, bv2);
    if (!basis->IsUPeriodic()) {
      u_.first = std::max(std::min(u_.first, umin), bu1);
      u_.last = std::min(std::max(u_.last, umax), bu2);
    }
    if (!basis->IsVPeriodic()) {
      v_.first = std::max(std::min(v_.first, vmin), bv1);
      v_.last = std::min(std::max(v_.last, vmax), bv2);
    }
  }

  static void accumulate(Sums& sums, double x, double y, double z, double d) {
    sums.m += d;
    sums.x += x * d;
    sums.y += y * d;
    sums.z += z * d;
    sums.xx += x * x * d;
    sums.yy += y * y * d;
    sums.zz += z * z * d;
    sums.xy += x * y * d;
    sums.xz += x * z * d;
    sums.yz += y * z * d;
  }

  // The integrands wanted, at the point (x, y, z) from the reference point
  // with this normal.
  void take(Pair& sums, double x, double y, double z, const gp_Vec& normal, double weight) const {
    if (want_volume_) {
      accumulate(sums.volume, x, y, z, weight * (x * normal.X() + y * normal.Y() + z * normal.Z()));
    }
    if (want_surface_) {
      accumulate(sums.surface, x, y, z, weight * normal.Magnitude());
    }
  }

  // All that an integral is kept with.
  void take(FaceSums& sums, double x, double y, double z, const gp_Vec& normal, double weight) const {
    accumulate(sums.volume, x, y, z, weight * (x * normal.X() + y * normal.Y() + z * normal.Z()));
    accumulate(sums.surface, x, y, z, weight * normal.Magnitude());
    accumulate(sums.normal[0], x, y, z, weight * normal.X());
    accumulate(sums.normal[1], x, y, z, weight * normal.Y());
    accumulate(sums.normal[2], x, y, z, weight * normal.Z());
  }

  // Adds the integrands at the surface point (u, v), times `weight`; the
  // normal there, as long as the surface is stretched.
  template <class Total>
  gp_Vec add_point(double u, double v, double weight, Total& sums) const {
    ++evaluations_;
    gp_Pnt point;
    gp_Vec du;
    gp_Vec dv;
    surface_.D1(u, v, point, du, dv);
    gp_Vec normal = du.Crossed(dv);
    if (reversed_) {
      normal.Reverse();
    }
    const double x = point.X() - at_.X();
    const double y = point.Y() - at_.Y();
    const double z = point.Z() - at_.Z();
    take(sums, x, y, z, normal, weight);
    return normal;
  }

  // Where the curve's coordinate (x or y) crosses `value` between ta and tb,
  // where it is ha and hb: halving and secant steps in turn, a fixed number.
  static double crossing(const Geom2dAdaptor_Curve& curve, bool x, double value, double ta, double tb, double ha,
                         double hb) {
    if (curve.GetType() == GeomAbs_Line) {
      return ta + (value - ha) / (hb - ha) * (tb - ta);
    }
    double a = ta;
    double b = tb;
    double fa = ha - value;
    double fb = hb - value;
    const double resolution = 1e-14 * (tb - ta);
    for (int i = 0; i < 120 && b - a > resolution; ++i) {
      double t = (i % 2 == 0 && fb != fa) ? a - fa * (b - a) / (fb - fa) : 0.5 * (a + b);
      if (!(t > a && t < b)) {
        t = 0.5 * (a + b);
      }
      const gp_Pnt2d p = curve.Value(t);
      const double f = (x ? p.X() : p.Y()) - value;
      if (f == 0.0) {
        return t;
      }
      if ((f < 0.0) == (fa < 0.0)) {
        a = t;
        fa = f;
      } else {
        b = t;
        fb = f;
      }
    }
    return 0.5 * (a + b);
  }

  static void add_crossings(const Geom2dAdaptor_Curve& curve, bool x, const std::vector<double>& breaks,
                            double ta, double tb, double ha, double hb, std::vector<double>& cuts) {
    if (breaks.empty() || ha == hb) {
      return;
    }
    const double low = std::min(ha, hb);
    const double high = std::max(ha, hb);
    for (auto it = std::upper_bound(breaks.begin(), breaks.end(), low); it != breaks.end() && *it < high; ++it) {
      cuts.push_back(crossing(curve, x, *it, ta, tb, ha, hb));
    }
  }

  // The boundary integral along one curve of the face's domain: its points
  // (queries_), each integrated across the face by settle().
  void boundary(const Geom2dAdaptor_Curve& curve) {
    ++curves_;
    const GeomAbs_CurveType type = curve.GetType();
    if (type == GeomAbs_Line) {
      // A line along the inner parameter adds nothing.
      const gp_Dir2d direction = curve.Line().Direction();
      if ((along_u_ ? direction.Y() : direction.X()) == 0.0) {
        return;
      }
    }
    const bool curve_angular = angular_curve(type);
    const int points = std::min(std::max({curve_points(curve), u_.points, v_.points}), most_points_);
    const Rule& rule = gauss_rule(points);
    const std::vector<double> spans = curve_breaks(curve);
    std::vector<double> cuts;
    for (std::size_t k = 0; k + 1 < spans.size(); ++k) {
      const double ta = spans[k];
      const double tb = spans[k + 1];
      if (!(tb > ta)) {
        continue;
      }
      const gp_Pnt2d pa = curve.Value(ta);
      const gp_Pnt2d pb = curve.Value(tb);
      cuts.assign({ta, tb});
      add_crossings(curve, true, u_.breaks, ta, tb, pa.X(), pb.X(), cuts);
      add_crossings(curve, false, v_.breaks, ta, tb, pa.Y(), pb.Y(), cuts);
      std::sort(cuts.begin(), cuts.end());
      for (std::size_t j = 0; j + 1 < cuts.size(); ++j) {
        const double sa = cuts[j];
        const double sb = cuts[j + 1];
        if (!(sb > sa)) {
          continue;
        }
        const gp_Pnt2d qa = curve.Value(sa);
        const gp_Pnt2d qb = curve.Value(sb);
        double pieces = std::max({u_.pieces(qa.X(), qb.X()), v_.pieces(qa.Y(), qb.Y()),
                                  static_cast<double>(curve_split(curve))});
        if (curve_angular) {
          pieces = std::max(pieces, std::ceil((sb - sa) / kAngleStep));
          if (type == GeomAbs_OffsetCurve || type == GeomAbs_OtherCurve) {
            pieces = std::max(pieces, 8.0);
          }
        }
        const int count = static_cast<int>(std::min(pieces, kMaxSteps));
        const double step = (sb - sa) / count;
        for (int p = 0; p < count; ++p) {
          ask();
          const double from = sa + step * p;
          const double to = p + 1 == count ? sb : sa + step * (p + 1);
          const double middle = 0.5 * (from + to);
          const double half = 0.5 * (to - from);
          for (std::size_t i = 0; i < rule.points.size(); ++i) {
            gp_Pnt2d point;
            gp_Vec2d tangent;
            curve.D1(middle + half * rule.points[i], point, tangent);
            const double weight = rule.weights[i] * half * (along_u_ ? tangent.Y() : -tangent.X());
            if (weight == 0.0) {
              continue;
            }
            // Within the face's bounds, as OCCT clamps them.
            const double u = std::min(std::max(point.X(), u_.first), u_.last);
            const double v = std::min(std::max(point.Y(), v_.first), v_.last);
            if (std::abs(u - point.X()) > Precision::PConfusion() || std::abs(v - point.Y()) > Precision::PConfusion()) {
              ++clamped_;
            }
            queries_.push_back(along_u_ ? Query{u, v, weight} : Query{v, u, weight});
            ++points_;
          }
        }
      }
    }
  }

  // A boundary curve of the face as the face runs it: its ends in the
  // parameter plane and its vertices.
  struct Piece {
    gp_Pnt2d start;
    gp_Pnt2d end;
    TopoDS_Vertex from;
    TopoDS_Vertex to;
  };

  // Closes the loops in the parameter plane where a boundary curve ends
  // short of the vertex it shares with the next one: a valid face can bridge
  // such a gap with the vertex's tolerance (a fillet's result whose blend
  // face's curve stopped 0.36 mm short of a vertex of 0.74 mm tolerance,
  // mitcad#325), and the boundary integral then misses the strip between
  // the gap and the face's first parameter (a third of that face's area).
  // Each curve's end is joined to the start of a curve beginning at the same
  // vertex (the nearest, where several do) by a straight segment, where the
  // two lie apart on the surface; on a closed loop the segments add nothing.
  // (The curves by the vertex they begin at, in their order: looked for
  // among all of the face's curves, a plate's top round a dense drawing's
  // regions, 20 121 edges, took 7 s, mitcad#6127.)
  void close_gaps(const std::vector<Piece>& pieces) {
    NCollection_DataMap<TopoDS_Shape, std::vector<std::size_t>, TopTools_ShapeMapHasher> starts;
    for (std::size_t j = 0; j < pieces.size(); ++j) {
      if (pieces[j].from.IsNull()) {
        continue;
      }
      if (std::vector<std::size_t>* at = starts.ChangeSeek(pieces[j].from)) {
        at->push_back(j);
      } else {
        starts.Bind(pieces[j].from, std::vector<std::size_t>{j});
      }
    }
    std::vector<bool> taken(pieces.size(), false);
    for (const Piece& piece : pieces) {
      const std::vector<std::size_t>* from_here = piece.to.IsNull() ? nullptr : starts.Seek(piece.to);
      if (from_here == nullptr) {
        continue;
      }
      std::size_t next = pieces.size();
      double nearest = 0.0;
      for (const std::size_t j : *from_here) {
        ++next_curves_;
        if (taken[j]) {
          continue;
        }
        const double d = piece.end.Distance(pieces[j].start);
        if (next == pieces.size() || d < nearest) {
          next = j;
          nearest = d;
        }
      }
      if (next == pieces.size()) {
        continue;
      }
      taken[next] = true;
      const gp_Pnt2d& a = piece.end;
      const gp_Pnt2d& b = pieces[next].start;
      // (The same point of the surface, also a period apart: no gap.)
      if (surface_.Value(a.X(), a.Y()).Distance(surface_.Value(b.X(), b.Y())) <= Precision::Confusion()) {
        continue;
      }
      boundary(Geom2dAdaptor_Curve(new Geom2d_Line(a, gp_Dir2d(b.XY() - a.XY())), 0.0, a.Distance(b)));
    }
  }

  TopoDS_Face forward_;
  BRepAdaptor_Surface surface_;
  bool reversed_;
  gp_Pnt at_;
  bool want_volume_;
  bool want_surface_;
  Across across_;
  Direction u_;
  Direction v_;
  bool along_u_ = true;
  int most_points_ = kMaxPoints;
  std::vector<Query> queries_;
  std::size_t curves_ = 0;
  std::size_t points_ = 0;
  std::size_t clamped_ = 0;
  std::size_t next_curves_ = 0;
  mutable std::size_t evaluations_ = 0;
  const StopAsked* stop_ = nullptr;
  mutable std::size_t pieces_taken_ = 0;
};

// The sums along the axes that `turn` turns the present ones onto.
Sums turned(const Sums& s, const gp_Mat& turn) {
  gp_XYZ first(s.x, s.y, s.z);
  first.Multiply(turn);
  const gp_Mat second = turn * gp_Mat(s.xx, s.xy, s.xz, s.xy, s.yy, s.yz, s.xz, s.yz, s.zz) * turn.Transposed();
  Sums out;
  out.m = s.m;
  out.x = first.X();
  out.y = first.Y();
  out.z = first.Z();
  out.xx = second.Value(1, 1);
  out.yy = second.Value(2, 2);
  out.zz = second.Value(3, 3);
  out.xy = second.Value(1, 2);
  out.xz = second.Value(1, 3);
  out.yz = second.Value(2, 3);
  return out;
}

// A face where its surface lies, and the rigid motion from there to where the
// face stands.
struct FaceAtSurface {
  TopoDS_Face face;
  gp_Trsf motion;
};

// Empty for a face that stands where its surface lies, and for one mirrored or
// scaled from there.
std::optional<FaceAtSurface> at_its_surface(const TopoDS_Face& face) {
  // (The scale of a rotation read from a matrix is 1 but for rounding.)
  constexpr double kNoScale = 1e-14;
  TopLoc_Location location;
  if (BRep_Tool::Surface(face, location).IsNull() || location.IsIdentity()) {
    return std::nullopt;
  }
  FaceAtSurface out;
  out.motion = location.Transformation();
  const occ::handle<BRep_TFace> own = occ::down_cast<BRep_TFace>(face.TShape());
  if (own.IsNull() || out.motion.IsNegative() || std::abs(out.motion.ScaleFactor() - 1.0) > kNoScale) {
    return std::nullopt;
  }
  out.face = TopoDS::Face(face.Located(own->Location().Inverted()));
  BRep_Tool::Surface(out.face, location);
  if (!location.IsIdentity()) {
    return std::nullopt;
  }
  return out;
}

// The face's sums about `at` of the integrands wanted: from the integral
// kept under the key, where there is one. A large face's is made about a
// point of its own and moved to `at` whether it was kept or not, so that it
// is the same to the last bit both ways. Empty for a face reaching to
// infinity.
std::optional<Pair> sums_by_key(const TopoDS_Face& face, std::optional<FaceKey> key, const gp_Pnt& at, bool volume,
                                bool surface, IntegralCost* cost, Across across, const StopAsked* stop) {
  const bool reversed = face.Orientation() == TopAbs_REVERSED;
  if (key) {
    if (const std::shared_ptr<const KeptIntegral> kept = kept_integral(*key)) {
      if (cost != nullptr) {
        *cost = kept->cost;
        cost->evaluations = 0;
      }
      return about(*kept, at, reversed);
    }
  }
  FaceIntegrator integrator(face, at, volume, surface, across);
  if (!integrator.finite()) {
    return std::nullopt;
  }
  integrator.stop_on(stop);
  integrator.lay_out();
  integrated_curves.fetch_add(integrator.cost().curves, std::memory_order_relaxed);
  if (key && integrator.evaluations_ahead() >= kKeptEvaluations) {
    const std::shared_ptr<const KeptIntegral> own = integrator.settled_on_its_own();
    if (cost != nullptr) {
      *cost = own->cost;
    }
    keep_integral(std::move(*key), own);
    return about(*own, at, reversed);
  }
  const Pair total = integrator.settled();
  if (cost != nullptr) {
    *cost = integrator.cost();
  }
  return total;
}

// The same with the face's key, where it has one. A face that a rigid motion
// took from where its surface lies is looked for, and integrated, back there,
// and its sums are turned: so the copies of a body by location (a pattern's 63
// turned rings of some 160 spline faces, mitcad#8151) find each other's
// integrals, where each copy's faces were integrated anew.
std::optional<Pair> face_sums(const TopoDS_Face& face, const gp_Pnt& at, bool volume, bool surface, IntegralCost* cost,
                              Across across, const StopAsked* stop = nullptr) {
  if (across != Across::Auto) {
    return sums_by_key(face, std::nullopt, at, volume, surface, cost, across, stop);
  }
  const std::optional<FaceAtSurface> back = at_its_surface(face);
  std::optional<FaceKey> key = face_key(back ? back->face : face);
  if (!back || !key) {
    return sums_by_key(face, std::move(key), at, volume, surface, cost, across, stop);
  }
  std::optional<Pair> total = sums_by_key(back->face, std::move(key), at.Transformed(back->motion.Inverted()), volume,
                                          surface, cost, across, stop);
  if (total) {
    const gp_Mat turn = back->motion.HVectorialPart();
    total->volume = turned(total->volume, turn);
    total->surface = turned(total->surface, turn);
  }
  return total;
}

} // namespace

std::optional<GProp_GProps> integrate_face(const TopoDS_Face& face, const gp_Pnt& at, Integral integral,
                                           IntegralCost* cost, Across across, const StopAsked* stop) {
  const std::optional<Pair> total =
      face_sums(face, at, integral == Integral::Volume, integral == Integral::Surface, cost, across, stop);
  if (!total) {
    return std::nullopt;
  }
  if (integral == Integral::Volume) {
    return FaceProps(at, volume_of(total->volume));
  }
  return FaceProps(at, total->surface);
}

std::optional<FaceIntegrals> integrate_face_both(const TopoDS_Face& face, const gp_Pnt& at, IntegralCost* cost,
                                                 const StopAsked* stop) {
  const std::optional<Pair> total = face_sums(face, at, true, true, cost, Across::Auto, stop);
  if (!total) {
    return std::nullopt;
  }
  const Sums volume = volume_of(total->volume);
  return FaceIntegrals{FaceProps(at, volume), FaceProps(at, total->surface), FaceProps(at, negated(volume))};
}

std::optional<double> quick_area(const TopoDS_Face& face) {
  // Below this many pieces a face's exact integral is quick.
  constexpr std::size_t kManyPieces = 100;
  constexpr int kQuickPoints = 3;
  const GeomAbs_SurfaceType type = BRepAdaptor_Surface(face, false).GetType();
  if ((type != GeomAbs_BSplineSurface && type != GeomAbs_BezierSurface) ||
      FaceIntegrator::surface_pieces(face) < kManyPieces) {
    return std::nullopt;
  }
  FaceIntegrator integrator(face, gp::Origin(), false, true);
  if (!integrator.finite()) {
    return std::nullopt;
  }
  integrator.limit_points(kQuickPoints);
  return integrator.run().surface.m;
}

} // namespace mitcad::analysis::detail

namespace mitcad::analysis {

std::size_t curves_integrated() { return detail::integrated_curves.load(std::memory_order_relaxed); }

} // namespace mitcad::analysis
