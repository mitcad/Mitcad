// SPDX-License-Identifier: MIT
#include "helix_brep.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BSplCLib.hxx>
#include <BRepLib.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomConvert.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Plane.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
#include <ShapeFix_Shell.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <Precision.hxx>
#include <gp_Ax3.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>

#include "history.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

constexpr double kTwoPi = 6.28318530717958647692;
// How far the helices may lie from the exact screw motion of their points
// (mm): the interpolation's points a turn are chosen for it.
constexpr double kHelixExact = 1.0e-7;
// The edges' tolerance before OCCT measures them.
constexpr double kEdgeTolerance = 1.0e-7;

// The screw motion: about the axis by `sign` turns of `v / 2 pi` while
// rising `pitch` a turn.
struct Screw {
  gp_Ax1 axis;
  gp_Dir x;
  gp_Dir y;
  double pitch = 0.0;
  double sign = 1.0;
  // Flat ends (mitcad#7961): the rise at each angle, in place of the pitch.
  std::optional<RiseLaw> law;

  // The rise along the axis at `v`.
  double rise(double v) const {
    if (!law) {
      return pitch * v / kTwoPi;
    }
    double z = 0.0;
    double dz = 0.0;
    double d2z = 0.0;
    law->at(v, z, dz, d2z);
    return z;
  }

  gp_Trsf at(double v) const {
    gp_Trsf turn;
    turn.SetRotation(axis, sign * v);
    gp_Trsf up;
    up.SetTranslation(gp_Vec(axis.Direction()) * rise(v));
    return up * turn;
  }
  // A point's height along the axis, and its radial part in x and y.
  double height(const gp_Pnt& p) const { return gp_Vec(axis.Location(), p).Dot(gp_Vec(axis.Direction())); }
  double along_x(const gp_Pnt& p) const { return gp_Vec(axis.Location(), p).Dot(gp_Vec(x)); }
  double along_y(const gp_Pnt& p) const { return gp_Vec(axis.Location(), p).Dot(gp_Vec(y)); }
};

// The helices of all points as one family of cubic B-splines interpolated
// at the same parameters (the screw's v, `per_turn` points a turn, from two
// turns before the start to two after the end): a point's helix is a
// combination of the helices of the frame's directions (interpolation is
// linear), so the helices of points a pitch apart along the axis are the
// same curve shifted by a turn, to rounding, away from the family's ends.
class Helices {
public:
  Helices(const Screw& screw, double turns, double radius, double exact = kHelixExact, int degree = 3)
      : m_screw(screw) {
    if (degree > 3 || screw.law) {
      build_of_degree(turns, radius, exact, degree);
      return;
    }
    // The cubic interpolation of a circle of radius r at steps h deviates
    // about 5/384 r h^4.
    const double step = std::pow(exact * 384.0 / (5.0 * std::max(radius, 1.0e-3)), 0.25);
    const int per_turn = std::clamp(static_cast<int>(std::ceil(kTwoPi / step / 8.0)) * 8, 32, 1024);
    const int from = -2 * per_turn;
    const int to = static_cast<int>(std::ceil(turns * per_turn)) + 2 * per_turn;
    const int count = to - from + 1;
    occ::handle<NCollection_HArray1<double>> params = new NCollection_HArray1<double>(1, count);
    occ::handle<NCollection_HArray1<gp_Pnt>> cos_points = new NCollection_HArray1<gp_Pnt>(1, count);
    occ::handle<NCollection_HArray1<gp_Pnt>> sin_points = new NCollection_HArray1<gp_Pnt>(1, count);
    occ::handle<NCollection_HArray1<gp_Pnt>> rise_points = new NCollection_HArray1<gp_Pnt>(1, count);
    for (int i = 0; i < count; ++i) {
      const double v = kTwoPi * (from + i) / per_turn;
      const double a = screw.sign * v;
      params->SetValue(i + 1, v);
      // Where the screw takes the frame's x and y directions (as points).
      const gp_XYZ x = screw.x.XYZ() * std::cos(a) + screw.y.XYZ() * std::sin(a);
      const gp_XYZ y = screw.y.XYZ() * std::cos(a) - screw.x.XYZ() * std::sin(a);
      cos_points->SetValue(i + 1, gp_Pnt(x));
      sin_points->SetValue(i + 1, gp_Pnt(y));
      rise_points->SetValue(i + 1, gp_Pnt(screw.axis.Direction().XYZ() * (screw.pitch * v / kTwoPi)));
    }
    const auto interpolated = [&](const occ::handle<NCollection_HArray1<gp_Pnt>>& points) {
      GeomAPI_Interpolate interpolate(points, params, false, 1.0e-12);
      interpolate.Perform();
      if (!interpolate.IsDone()) {
        throw std::runtime_error("the helix could not be built");
      }
      return interpolate.Curve();
    };
    m_x = interpolated(cos_points);
    m_y = interpolated(sin_points);
    m_rise = interpolated(rise_points);
    if (m_x->NbPoles() != m_y->NbPoles() || m_x->NbPoles() != m_rise->NbPoles() ||
        m_x->NbKnots() != m_rise->NbKnots()) {
      throw std::runtime_error("the helix could not be built");
    }
  }

  int poles() const { return m_x->NbPoles(); }
  const occ::handle<Geom_BSplineCurve>& basis() const { return m_x; }

  // The poles of the point's helix.
  std::vector<gp_Pnt> of(const gp_Pnt& p) const {
    const gp_XYZ base = m_screw.axis.Location().XYZ() + m_screw.axis.Direction().XYZ() * m_screw.height(p);
    const double a = m_screw.along_x(p);
    const double b = m_screw.along_y(p);
    std::vector<gp_Pnt> out;
    out.reserve(static_cast<std::size_t>(poles()));
    for (int j = 1; j <= poles(); ++j) {
      out.emplace_back(base + m_x->Pole(j).XYZ() * a + m_y->Pole(j).XYZ() * b + m_rise->Pole(j).XYZ());
    }
    return out;
  }

  // The point's helix as a curve.
  occ::handle<Geom_BSplineCurve> curve(const gp_Pnt& p) const {
    const std::vector<gp_Pnt> points = of(p);
    NCollection_Array1<gp_Pnt> poles(1, static_cast<int>(points.size()));
    for (std::size_t j = 0; j < points.size(); ++j) {
      poles.SetValue(static_cast<int>(j) + 1, points[j]);
    }
    return new Geom_BSplineCurve(poles, m_x->Knots(), m_x->Multiplicities(), m_x->Degree());
  }

private:
  // The family interpolated at the Greville points of uniform knots with
  // the given degree, with as few spans a turn as keep the helices within
  // `exact` of the screw motion, measured: the bound of an interpolation of
  // degree d at steps h, r h^(d+1) / (d+1)!, asks about four times as many
  // as are needed, and on the surfaces swept along them a boolean samples
  // and evaluates each span (mitcad#343: the grooves of a thread cut near
  // another thread's faces took a tenth longer with them than with the
  // sweeps a turn at a time).
  void build_of_degree(double turns, double radius, double exact, int degree) {
    double factorial = 1.0;
    for (int k = 2; k <= degree + 1; ++k) {
      factorial *= k;
    }
    const double r = std::max(radius, 1.0e-3);
    const double step = std::pow(exact * factorial / r, 1.0 / (degree + 1));
    const int bound = std::clamp(static_cast<int>(std::ceil(kTwoPi / step)), 4, 1024);
    for (int per_turn = std::max(4, bound / 8);; ++per_turn) {
      interpolate(turns, degree, per_turn);
      if (per_turn >= bound || deviation(per_turn) * r <= exact) {
        return;
      }
    }
  }

  // The family interpolated with `per_turn` spans a turn.
  void interpolate(double turns, int degree, int per_turn) {
    std::vector<double> at;
    std::vector<int> times;
    if (m_screw.law) {
      // (mitcad#7961) Over the law's turn alone: before a flat start and
      // after a flat end the surfaces would lie on themselves. Knots where
      // the law's pieces meet, the helices C1 there: the rise, a parabola
      // or a line on each piece, is then in the family exactly.
      std::vector<double> parts{0.0};
      for (const double b : m_screw.law->breaks()) {
        parts.push_back(b);
      }
      parts.push_back(m_screw.law->total());
      for (std::size_t s = 0; s + 1 < parts.size(); ++s) {
        const double length = parts[s + 1] - parts[s];
        const int spans = std::max(1, static_cast<int>(std::ceil(length * per_turn / kTwoPi - 1.0e-9)));
        for (int k = 0; k < spans; ++k) {
          at.push_back(parts[s] + length * k / spans);
          times.push_back(k > 0 ? 1 : s == 0 ? degree + 1 : degree - 1);
        }
      }
      at.push_back(parts.back());
      times.push_back(degree + 1);
    } else {
      const int spans = static_cast<int>(std::ceil((turns + 4.0) * per_turn));
      for (int k = 0; k <= spans; ++k) {
        at.push_back(-2.0 * kTwoPi + kTwoPi * k / per_turn);
        times.push_back(k == 0 || k == spans ? degree + 1 : 1);
      }
    }
    NCollection_Array1<double> knots(1, static_cast<int>(at.size()));
    NCollection_Array1<int> multiplicities(1, static_cast<int>(at.size()));
    int count = -degree - 1;
    for (std::size_t k = 0; k < at.size(); ++k) {
      knots.SetValue(static_cast<int>(k) + 1, at[k]);
      multiplicities.SetValue(static_cast<int>(k) + 1, times[k]);
      count += times[k];
    }
    NCollection_Array1<double> flat(1, count + degree + 1);
    BSplCLib::KnotSequence(knots, multiplicities, flat);
    NCollection_Array1<double> params(1, count);
    BSplCLib::BuildSchoenbergPoints(degree, flat, params);
    NCollection_Array1<int> contact(1, count);
    contact.Init(0);
    NCollection_Array1<gp_Pnt> cos_poles(1, count), sin_poles(1, count), rise_poles(1, count);
    for (int i = 1; i <= count; ++i) {
      const double v = params(i);
      cos_poles.SetValue(i, gp_Pnt(cos_of(v)));
      sin_poles.SetValue(i, gp_Pnt(sin_of(v)));
      rise_poles.SetValue(i, gp_Pnt(m_screw.axis.Direction().XYZ() * m_screw.rise(v)));
    }
    for (NCollection_Array1<gp_Pnt>* poles : {&cos_poles, &sin_poles, &rise_poles}) {
      int problem = 0;
      BSplCLib::Interpolate(degree, flat, params, contact, *poles, problem);
      if (problem != 0) {
        throw std::runtime_error("the helix could not be built");
      }
    }
    m_x = new Geom_BSplineCurve(cos_poles, knots, multiplicities, degree);
    m_y = new Geom_BSplineCurve(sin_poles, knots, multiplicities, degree);
    m_rise = new Geom_BSplineCurve(rise_poles, knots, multiplicities, degree);
  }

  // The largest distance of the unit circle's interpolation from it, over
  // a turn in the middle of the family (all spans alike but the end ones,
  // which lie beyond the turns used), sixteen points a span.
  double deviation(int per_turn) const {
    double worst = 0.0;
    const auto measure = [&](double from, double length, int samples) {
      for (int k = 0; k <= samples; ++k) {
        const double v = from + length * k / samples;
        worst = std::max({worst, m_x->Value(v).XYZ().Subtracted(cos_of(v)).Modulus(),
                          m_y->Value(v).XYZ().Subtracted(sin_of(v)).Modulus()});
      }
    };
    if (m_screw.law) {
      // (The spans differ where the law's pieces meet and at the ends, which
      // are used: every span.)
      for (int k = 1; k < m_x->NbKnots(); ++k) {
        measure(m_x->Knot(k), m_x->Knot(k + 1) - m_x->Knot(k), 16);
      }
    } else {
      measure(0.5 * (m_x->FirstParameter() + m_x->LastParameter()), kTwoPi, 16 * per_turn);
    }
    return worst;
  }

  gp_XYZ cos_of(double v) const {
    const double a = m_screw.sign * v;
    return m_screw.x.XYZ() * std::cos(a) + m_screw.y.XYZ() * std::sin(a);
  }

  gp_XYZ sin_of(double v) const {
    const double a = m_screw.sign * v;
    return m_screw.y.XYZ() * std::cos(a) - m_screw.x.XYZ() * std::sin(a);
  }

  Screw m_screw;
  occ::handle<Geom_BSplineCurve> m_x;
  occ::handle<Geom_BSplineCurve> m_y;
  occ::handle<Geom_BSplineCurve> m_rise;
};

// What a profile edge sweeps.
enum class Role { Side, Bottom, Top };

// An edge of the profile loop in the loop's order, as a B-spline from its
// corner to the next.
struct ProfileEdge {
  occ::handle<Geom_BSplineCurve> curve;
  // The names of its face: several where the profiles' merge joined the
  // edges of several sketch curves into one.
  NameList names;
  Role role = Role::Side;
  // A line along the axis: it sweeps a cylinder.
  bool along_axis = false;
  // An edge of the core that replaces the side whose turns meet.
  bool core = false;
};

// An edge of the solid used by a face: oriented along the face's wire, with
// its curve on the face.
struct Use {
  TopoDS_Edge edge;
  bool reversed = false;
  occ::handle<Geom2d_Curve> pcurve;
};

// A piece of the helix through a corner of the profile: the edge, the range
// of the screw's v it spans at this corner, and how much more the edge's own
// parameter is (the edge belongs to the corner a pitch below this one when
// the turns meet there).
struct HelixPiece {
  TopoDS_Edge edge;
  double from = 0.0;
  double to = 0.0;
  double shift = 0.0;
};

occ::handle<Geom_BSplineCurve> as_bspline(const TopoDS_Edge& edge) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull()) {
    throw std::invalid_argument("a profile edge has no curve");
  }
  occ::handle<Geom_BSplineCurve> spline =
      GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(curve, first, last));
  if (spline.IsNull()) {
    throw std::invalid_argument("a profile edge cannot be swept as a B-spline");
  }
  if (edge.Orientation() == TopAbs_REVERSED) {
    spline->Reverse();
  }
  return spline;
}

occ::handle<Geom_BSplineCurve> segment(const gp_Pnt& a, const gp_Pnt& b) {
  NCollection_Array1<gp_Pnt> poles(1, 2);
  poles.SetValue(1, a);
  poles.SetValue(2, b);
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, a.Distance(b));
  NCollection_Array1<int> mults(1, 2);
  mults.SetValue(1, 2);
  mults.SetValue(2, 2);
  return new Geom_BSplineCurve(poles, knots, mults, 1);
}

// A straight 2D curve from `a` at t0 to `b` at t1, parametrised by t.
occ::handle<Geom2d_Curve> line2d(const gp_Pnt2d& a, const gp_Pnt2d& b, double t0, double t1) {
  NCollection_Array1<gp_Pnt2d> poles(1, 2);
  poles.SetValue(1, a);
  poles.SetValue(2, b);
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, t0);
  knots.SetValue(2, t1);
  NCollection_Array1<int> mults(1, 2);
  mults.SetValue(1, 2);
  mults.SetValue(2, 2);
  return new Geom2d_BSplineCurve(poles, knots, mults, 1);
}

// The curve of a corner's helix on the unrolled cylinder about the screw's
// axis, parametrised by the screw's v from `from` to `to`: the angle from
// `alpha`, the height from `height`. A line; with a rise law a C1 chain of
// parabolas, which is the motion exactly (mitcad#7961).
occ::handle<Geom2d_Curve> helix2d(const Screw& screw, double alpha, double height, double from, double to) {
  const auto at = [&](double v) { return gp_Pnt2d(alpha + screw.sign * v, height + screw.rise(v)); };
  if (!screw.law) {
    return line2d(at(from), at(to), from, to);
  }
  std::vector<double> stops{from};
  for (const double b : screw.law->breaks()) {
    if (b > from + 1.0e-9 && b < to - 1.0e-9) {
      stops.push_back(b);
    }
  }
  stops.push_back(to);
  const int spans = static_cast<int>(stops.size()) - 1;
  NCollection_Array1<gp_Pnt2d> poles(1, spans + 2);
  NCollection_Array1<double> knots(1, spans + 1);
  NCollection_Array1<int> mults(1, spans + 1);
  poles.SetValue(1, at(from));
  for (int k = 0; k < spans; ++k) {
    const double a = stops[static_cast<std::size_t>(k)];
    const double b = stops[static_cast<std::size_t>(k) + 1];
    // The middle pole of the parabola through the ends and the middle.
    const double middle = 0.5 * (a + b);
    poles.SetValue(k + 2, gp_Pnt2d(alpha + screw.sign * middle,
                                   height + 2.0 * screw.rise(middle) - 0.5 * (screw.rise(a) + screw.rise(b))));
  }
  poles.SetValue(spans + 2, at(to));
  for (int k = 0; k <= spans; ++k) {
    knots.SetValue(k + 1, stops[static_cast<std::size_t>(k)]);
    mults.SetValue(k + 1, k == 0 || k == spans ? 3 : 1);
  }
  return new Geom2d_BSplineCurve(poles, knots, mults, 2);
}

// The signed area the wire's curves on the face enclose (positive against
// the clock in the face's parameters).
double uv_area(const std::vector<Use>& wire) {
  std::vector<gp_Pnt2d> points;
  for (const Use& use : wire) {
    double first = 0.0;
    double last = 0.0;
    BRep_Tool::Range(use.edge, first, last);
    constexpr int kSteps = 32;
    for (int i = 0; i < kSteps; ++i) {
      const double s = static_cast<double>(i) / kSteps;
      const double t = use.reversed ? last + (first - last) * s : first + (last - first) * s;
      points.push_back(use.pcurve->Value(t));
    }
  }
  double area = 0.0;
  for (std::size_t i = 0; i < points.size(); ++i) {
    const gp_Pnt2d& a = points[i];
    const gp_Pnt2d& b = points[(i + 1) % points.size()];
    area += a.X() * b.Y() - b.X() * a.Y();
  }
  return area / 2.0;
}

} // namespace

ShapePtr screwed_brep(const NamedWire& loop, const gp_Ax1& axis, double pitch, double revolutions,
                      bool left_handed, const NameList& first, const NameList& last,
                      const std::optional<MeetingSide>& meeting, double piece_turns, int helix_degree,
                      const std::optional<RiseLaw>& law) {
  if (meeting && law) {
    throw std::invalid_argument("turns that meet have no flat ends");
  }
  Screw screw;
  screw.axis = axis;
  const gp_Ax3 frame(axis.Location(), axis.Direction());
  screw.x = frame.XDirection();
  screw.y = frame.YDirection();
  screw.pitch = pitch;
  screw.sign = left_handed ? -1.0 : 1.0;
  screw.law = law;
  const double end = law ? law->total() : kTwoPi * revolutions;
  const gp_Vec up(axis.Direction());

  // The profile's edges, the meeting side replaced by the core beyond it:
  // from its lower end (Lo) out to Lo', to the core's middle M, to Hi' and
  // back to its upper end Hi = Lo + pitch along the axis.
  std::vector<ProfileEdge> edges;
  bool met = false;
  NameList meeting_names;
  for (BRepTools_WireExplorer w(loop.wire); w.More(); w.Next()) {
    const TopoDS_Edge& edge = w.Current();
    NameList names;
    for (const auto& [named, n] : loop.edges) {
      if (named.IsSame(edge) && !n.empty() && std::find(names.begin(), names.end(), n) == names.end()) {
        names.push_back(n);
      }
    }
    if (meeting && edge.IsSame(meeting->edge)) {
      const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(edge, true));
      gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(edge, true));
      const bool rising = screw.height(b) > screw.height(a);
      // The side as long as the pitch exactly: its upper end moved onto the
      // lower one's next turn (it was within 1e-6 of it).
      const gp_Pnt lo = rising ? a : b;
      const gp_Pnt hi = lo.Translated(up * pitch);
      const gp_Vec out = gp_Vec(meeting->away) * meeting->depth;
      const gp_Pnt lo_out = lo.Translated(out);
      const gp_Pnt hi_out = hi.Translated(out);
      const gp_Pnt middle = lo.Translated(up * (pitch / 2.0) + out * 2.0);
      const auto add = [&](const gp_Pnt& p, const gp_Pnt& q, Role role) {
        edges.push_back({segment(p, q), names, role, false, true});
      };
      if (rising) {
        add(lo, lo_out, Role::Bottom);
        add(lo_out, middle, Role::Side);
        add(middle, hi_out, Role::Side);
        add(hi_out, hi, Role::Top);
      } else {
        add(hi, hi_out, Role::Top);
        add(hi_out, middle, Role::Side);
        add(middle, lo_out, Role::Side);
        add(lo_out, lo, Role::Bottom);
      }
      met = true;
      meeting_names = names;
      continue;
    }
    ProfileEdge e;
    e.curve = as_bspline(edge);
    e.names = names;
    const BRepAdaptor_Curve adaptor(edge);
    if (adaptor.GetType() == GeomAbs_Line) {
      const gp_Vec d(e.curve->StartPoint(), e.curve->EndPoint());
      e.along_axis = d.Magnitude() > Precision::Confusion() &&
                     std::abs(std::abs(d.Normalized().Dot(up)) - 1.0) < 1.0e-12 &&
                     gp_Lin(axis).Distance(e.curve->StartPoint()) > Precision::Confusion();
    }
    edges.push_back(e);
  }
  if (meeting && !met) {
    throw std::invalid_argument("the side whose turns meet is not in the profile");
  }
  const std::size_t n = edges.size();
  if (n == 0) {
    throw std::invalid_argument("the profile has no edges");
  }
  // The corners: corner i starts edge i. Edges meet exactly there, at the
  // core's ends where the core meets the profile's other edges.
  std::vector<gp_Pnt> corners(n);
  for (std::size_t i = 0; i < n; ++i) {
    const ProfileEdge& before = edges[(i + n - 1) % n];
    corners[i] = before.core ? before.curve->EndPoint() : edges[i].curve->StartPoint();
  }
  for (std::size_t i = 0; i < n; ++i) {
    const std::size_t next = (i + 1) % n;
    occ::handle<Geom_BSplineCurve>& c = edges[i].curve;
    if (c->StartPoint().Distance(corners[i]) > 1.0e-5 || c->EndPoint().Distance(corners[next]) > 1.0e-5) {
      throw std::invalid_argument("the profile's edges do not join");
    }
    c->SetPole(1, corners[i]);
    c->SetPole(c->NbPoles(), corners[next]);
  }
  if (met && revolutions <= 1.0 + 1.0e-9) {
    throw std::invalid_argument("turns that meet need more than one turn");
  }

  double radius = 0.0;
  for (const ProfileEdge& e : edges) {
    for (int k = 1; k <= e.curve->NbPoles(); ++k) {
      radius = std::max(radius, gp_Lin(axis).Distance(e.curve->Pole(k)));
    }
  }
  const Helices helices(screw, revolutions, radius, kHelixExact, law ? 7 : helix_degree);

  // The range of v each edge's face spans.
  const auto range = [&](const ProfileEdge& e) {
    switch (e.role) {
    case Role::Bottom:
      return std::make_pair(0.0, kTwoPi);
    case Role::Top:
      return std::make_pair(end - kTwoPi, end);
    case Role::Side:
      break;
    }
    return std::make_pair(0.0, end);
  };

  BRep_Builder builder;
  const gp_Trsf at_end = screw.at(end);
  std::vector<TopoDS_Vertex> start_vertices(n);
  std::vector<TopoDS_Vertex> end_vertices(n);
  for (std::size_t i = 0; i < n; ++i) {
    builder.MakeVertex(start_vertices[i], corners[i], kEdgeTolerance);
    builder.MakeVertex(end_vertices[i], corners[i].Transformed(at_end), kEdgeTolerance);
  }
  // The edges of the caps: each profile edge at the start and at the end.
  std::vector<TopoDS_Edge> start_edges(n);
  std::vector<TopoDS_Edge> end_edges(n);
  std::vector<occ::handle<Geom_BSplineCurve>> end_curves(n);
  for (std::size_t i = 0; i < n; ++i) {
    const std::size_t next = (i + 1) % n;
    const occ::handle<Geom_BSplineCurve>& c = edges[i].curve;
    builder.MakeEdge(start_edges[i], c, kEdgeTolerance);
    builder.Add(start_edges[i], start_vertices[i].Oriented(TopAbs_FORWARD));
    builder.Add(start_edges[i], start_vertices[next].Oriented(TopAbs_REVERSED));
    builder.Range(start_edges[i], c->FirstParameter(), c->LastParameter());
    end_curves[i] = occ::down_cast<Geom_BSplineCurve>(c->Transformed(at_end));
    builder.MakeEdge(end_edges[i], end_curves[i], kEdgeTolerance);
    builder.Add(end_edges[i], end_vertices[i].Oriented(TopAbs_FORWARD));
    builder.Add(end_edges[i], end_vertices[next].Oriented(TopAbs_REVERSED));
    builder.Range(end_edges[i], c->FirstParameter(), c->LastParameter());
  }

  // The faces are split into pieces along the screw's v every `piece_turns`
  // turns, on one grid for all of them (so that the faces whose turns meet
  // split the edge they share at the same points): every piece winds less
  // than half a turn about the axis, so that its intersections with the
  // bodies' faces about the axis are single arcs, which OCCT's booleans
  // find reliably. The pieces of a face share its surface, so that the
  // merge of faces after a boolean makes them one face again.
  const double step = kTwoPi * piece_turns;
  const auto grid_inside = [&](double a, double b) {
    std::vector<double> out;
    if (step <= 0.0) {
      return out;
    }
    for (long k = static_cast<long>(std::floor(a / step)) + 1; k * step < b - 1.0e-9; ++k) {
      if (k * step > a + 1.0e-9) {
        out.push_back(k * step);
      }
    }
    return out;
  };

  // The helix pieces at each corner. A corner of the bottom edge (Lo, Lo')
  // has its own helix up to one turn and, beyond it, the edges where the
  // turns meet; the corner a pitch above it (Hi, Hi', a corner of the top
  // edge) has those edges up to its last turn and its own helix beyond.
  std::vector<std::vector<HelixPiece>> pieces(n);
  const auto chain = [&](const gp_Pnt& p, double from, double to, const TopoDS_Vertex& a, const TopoDS_Vertex& b) {
    const occ::handle<Geom_BSplineCurve> curve = helices.curve(p);
    std::vector<double> at{from};
    for (const double v : grid_inside(from, to)) {
      at.push_back(v);
    }
    at.push_back(to);
    std::vector<HelixPiece> out;
    TopoDS_Vertex start = a;
    for (std::size_t k = 0; k + 1 < at.size(); ++k) {
      TopoDS_Vertex stop = b;
      if (k + 2 < at.size()) {
        builder.MakeVertex(stop, curve->Value(at[k + 1]), kEdgeTolerance);
      }
      TopoDS_Edge edge;
      // Its own piece of the helix (the same parameters).
      const occ::handle<Geom_BSplineCurve> own = occ::down_cast<Geom_BSplineCurve>(curve->Copy());
      own->Segment(at[k], at[k + 1]);
      builder.MakeEdge(edge, own, kEdgeTolerance);
      builder.Add(edge, start.Oriented(TopAbs_FORWARD));
      builder.Add(edge, stop.Oriented(TopAbs_REVERSED));
      builder.Range(edge, at[k], at[k + 1]);
      out.push_back({edge, at[k], at[k + 1], 0.0});
      start = stop;
    }
    return out;
  };
  const auto role_at = [&](std::size_t corner, Role role) {
    return edges[corner].role == role || edges[(corner + n - 1) % n].role == role;
  };
  // The corner whose point is `p`.
  const auto corner_at = [&](const gp_Pnt& p) {
    for (std::size_t i = 0; i < n; ++i) {
      if (corners[i].Distance(p) <= 1.0e-7) {
        return i;
      }
    }
    throw std::runtime_error("the turns' meeting corners do not match");
  };
  for (std::size_t i = 0; i < n; ++i) {
    if (role_at(i, Role::Bottom)) {
      const std::size_t above = corner_at(corners[i].Translated(up * pitch));
      // Its helix at kTwoPi is the start of the corner above.
      pieces[i] = chain(corners[i], 0.0, kTwoPi, start_vertices[i], start_vertices[above]);
      for (const HelixPiece& piece : chain(corners[i], kTwoPi, end, start_vertices[above], end_vertices[i])) {
        pieces[i].push_back(piece);
        pieces[above].push_back({piece.edge, piece.from - kTwoPi, piece.to - kTwoPi, kTwoPi});
      }
    } else if (!role_at(i, Role::Top)) {
      pieces[i] = chain(corners[i], 0.0, end, start_vertices[i], end_vertices[i]);
    }
  }
  for (std::size_t i = 0; i < n; ++i) {
    if (role_at(i, Role::Top)) {
      const std::size_t below = corner_at(corners[i].Translated(-up * pitch));
      if (pieces[i].empty()) {
        throw std::runtime_error("the turns' meeting corners do not match");
      }
      // Its helix from the last turn starts where the corner below ends.
      for (const HelixPiece& piece : chain(corners[i], end - kTwoPi, end, end_vertices[below], end_vertices[i])) {
        pieces[i].push_back(piece);
      }
    }
  }
  // The vertex of a corner's helix at v.
  const auto vertex_at = [&](std::size_t corner, double v) {
    for (const HelixPiece& piece : pieces[corner]) {
      if (std::abs(piece.from - v) <= 1.0e-9) {
        return TopExp::FirstVertex(piece.edge);
      }
      if (std::abs(piece.to - v) <= 1.0e-9) {
        return TopExp::LastVertex(piece.edge);
      }
    }
    throw std::runtime_error("the helix's pieces do not match");
  };

  // The faces.
  std::vector<std::pair<TopoDS_Face, NameList>> named;
  const auto make_face = [&](const occ::handle<Geom_Surface>& surface, std::vector<Use> wire) {
    if (uv_area(wire) < 0.0) {
      std::reverse(wire.begin(), wire.end());
      for (Use& use : wire) {
        use.reversed = !use.reversed;
      }
    }
    TopoDS_Face face;
    builder.MakeFace(face, surface, kEdgeTolerance);
    TopoDS_Wire w;
    builder.MakeWire(w);
    for (std::size_t k = 0; k < wire.size(); ++k) {
      const Use& use = wire[k];
      double a = 0.0;
      double b = 0.0;
      BRep_Tool::Range(use.edge, a, b);
      // An edge the wire runs along twice is a seam of the face: its curve
      // with the edge forward first.
      const Use* other = nullptr;
      for (std::size_t l = 0; l < wire.size(); ++l) {
        if (l != k && wire[l].edge.IsSame(use.edge)) {
          other = &wire[l];
        }
      }
      if (other == nullptr) {
        builder.UpdateEdge(use.edge, use.pcurve, face, kEdgeTolerance);
      } else if (!use.reversed) {
        builder.UpdateEdge(use.edge, use.pcurve, other->pcurve, face, kEdgeTolerance);
      }
      builder.Range(use.edge, face, a, b);
      builder.Add(w, use.edge.Oriented(use.reversed ? TopAbs_REVERSED : TopAbs_FORWARD));
    }
    w.Closed(true);
    builder.Add(face, w);
    return face;
  };

  for (std::size_t i = 0; i < n; ++i) {
    const ProfileEdge& e = edges[i];
    const std::size_t next = (i + 1) % n;
    const auto [from, to] = range(e);
    const double u0 = e.curve->FirstParameter();
    const double u1 = e.curve->LastParameter();
    occ::handle<Geom_Surface> surface;
    // The face's curve of an edge along the profile at v (the edge's own
    // curve's parameter running along it), and of a helix piece at a corner.
    std::function<occ::handle<Geom2d_Curve>(double, bool)> across;
    std::function<occ::handle<Geom2d_Curve>(std::size_t, const HelixPiece&)> along;
    // The curve of the edge between two pieces of the face at v.
    std::function<occ::handle<Geom_Curve>(double)> iso;
    if (e.along_axis) {
      // A cylinder about the axis: u the angle from the frame's x, v the
      // height along the axis.
      const gp_Pnt p0 = e.curve->StartPoint();
      const gp_Pnt p1 = e.curve->EndPoint();
      const double rho = gp_Lin(axis).Distance(p0);
      surface = new Geom_CylindricalSurface(frame, rho);
      const double alpha = std::atan2(screw.along_y(p0), screw.along_x(p0));
      const double h0 = screw.height(p0);
      const double h1 = screw.height(p1);
      across = [=](double v, bool) {
        const double u = alpha + screw.sign * v;
        const double rise = screw.rise(v);
        return line2d(gp_Pnt2d(u, h0 + rise), gp_Pnt2d(u, h1 + rise), u0, u1);
      };
      along = [=](std::size_t corner, const HelixPiece& piece) {
        const double h = screw.height(corners[corner]);
        if (screw.law) {
          return helix2d(screw, alpha, h, piece.from, piece.to);
        }
        const double a = piece.from + piece.shift;
        const double b = piece.to + piece.shift;
        return line2d(gp_Pnt2d(alpha + screw.sign * piece.from, h + pitch * piece.from / kTwoPi),
                      gp_Pnt2d(alpha + screw.sign * piece.to, h + pitch * piece.to / kTwoPi), a, b);
      };
      const occ::handle<Geom_BSplineCurve> c = e.curve;
      iso = [=](double v) -> occ::handle<Geom_Curve> {
        return occ::down_cast<Geom_Curve>(c->Transformed(screw.at(v)));
      };
    } else {
      // The edge's B-spline with each pole moved along its helix.
      const occ::handle<Geom_BSplineCurve>& c = e.curve;
      const int nu = c->NbPoles();
      const int nv = helices.poles();
      NCollection_Array2<gp_Pnt> poles(1, nu, 1, nv);
      NCollection_Array2<double> weights(1, nu, 1, nv);
      for (int k = 1; k <= nu; ++k) {
        const std::vector<gp_Pnt> helix = helices.of(c->Pole(k));
        for (int j = 1; j <= nv; ++j) {
          poles.SetValue(k, j, helix[static_cast<std::size_t>(j) - 1]);
          weights.SetValue(k, j, c->Weight(k));
        }
      }
      const occ::handle<Geom_BSplineCurve>& basis = helices.basis();
      occ::handle<Geom_BSplineSurface> spline;
      if (c->IsRational()) {
        spline = new Geom_BSplineSurface(poles, weights, c->Knots(), basis->Knots(), c->Multiplicities(),
                                         basis->Multiplicities(), c->Degree(), basis->Degree());
      } else {
        spline = new Geom_BSplineSurface(poles, c->Knots(), basis->Knots(), c->Multiplicities(),
                                         basis->Multiplicities(), c->Degree(), basis->Degree());
      }
      surface = spline;
      across = [=](double v, bool reversed) {
        // A cap edge of the edge itself runs with u; the start cap's edge of
        // the top edge, met at the bottom edge's far end (and the end cap's
        // edge of the bottom edge at the top edge's), runs against it.
        if (reversed) {
          return line2d(gp_Pnt2d(u1, v), gp_Pnt2d(u0, v), u0, u1);
        }
        return line2d(gp_Pnt2d(u0, v), gp_Pnt2d(u1, v), u0, u1);
      };
      along = [=](std::size_t corner, const HelixPiece& piece) {
        const double u = corner == i ? u0 : u1;
        return line2d(gp_Pnt2d(u, piece.from), gp_Pnt2d(u, piece.to), piece.from + piece.shift,
                      piece.to + piece.shift);
      };
      iso = [=](double v) -> occ::handle<Geom_Curve> { return spline->VIso(v); };
    }
    // Along the profile at the face's ends: the edge's own cap edges, or at
    // a ramp's far end the other ramp's cap edge.
    const auto cap_use = [&](double v) -> Use {
      if (v <= 0.0) {
        return {start_edges[i], false, across(0.0, false)};
      }
      if (v >= end) {
        return {end_edges[i], false, across(end, false)};
      }
      // S(2 pi) of the bottom edge is the top edge reversed (both are
      // segments of the same length).
      for (std::size_t k = 0; k < n; ++k) {
        if (e.role == Role::Bottom && edges[k].role == Role::Top) {
          return {start_edges[k], true, across(v, true)};
        }
        if (e.role == Role::Top && edges[k].role == Role::Bottom) {
          return {end_edges[k], true, across(v, true)};
        }
      }
      throw std::runtime_error("the turns' meeting edges do not match");
    };
    // Along the profile between two pieces.
    const auto between = [&](double v) -> Use {
      TopoDS_Edge edge;
      builder.MakeEdge(edge, iso(v), kEdgeTolerance);
      builder.Add(edge, vertex_at(i, v).Oriented(TopAbs_FORWARD));
      builder.Add(edge, vertex_at(next, v).Oriented(TopAbs_REVERSED));
      builder.Range(edge, u0, u1);
      return {edge, false, across(v, false)};
    };
    // The helix pieces of a corner within [a, b], rising.
    const auto rising = [&](std::size_t corner, double a, double b) {
      std::vector<HelixPiece> chosen;
      for (const HelixPiece& piece : pieces[corner]) {
        if (piece.from >= a - 1.0e-9 && piece.to <= b + 1.0e-9) {
          chosen.push_back(piece);
        }
      }
      std::sort(chosen.begin(), chosen.end(),
                [](const HelixPiece& p, const HelixPiece& q) { return p.from < q.from; });
      std::vector<Use> uses;
      for (const HelixPiece& piece : chosen) {
        uses.push_back({piece.edge, false, along(corner, piece)});
      }
      return uses;
    };
    std::vector<double> at{from};
    for (const double v : grid_inside(from, to)) {
      at.push_back(v);
    }
    at.push_back(to);
    Use lower = cap_use(from);
    for (std::size_t k = 0; k + 1 < at.size(); ++k) {
      Use upper = k + 2 < at.size() ? between(at[k + 1]) : cap_use(to);
      std::vector<Use> wire{lower};
      for (const Use& use : rising(next, at[k], at[k + 1])) {
        wire.push_back(use);
      }
      Use top = upper;
      top.reversed = !top.reversed;
      wire.push_back(top);
      std::vector<Use> down = rising(i, at[k], at[k + 1]);
      std::reverse(down.begin(), down.end());
      for (Use& use : down) {
        use.reversed = true;
        wire.push_back(use);
      }
      named.emplace_back(make_face(surface, wire), e.role == Role::Side ? e.names : meeting_names);
      lower = upper;
    }
  }

  // The caps: planes of the profile at the start and at the end.
  const auto cap = [&](const std::vector<TopoDS_Edge>& cap_edges, const gp_Trsf& place) {
    // The profile's plane: through the points of its edges spanning the
    // largest triangle with the first corner.
    std::vector<gp_Pnt> points;
    for (const ProfileEdge& e : edges) {
      for (int k = 0; k < 8; ++k) {
        const double t = e.curve->FirstParameter() + (e.curve->LastParameter() - e.curve->FirstParameter()) * k / 8.0;
        points.push_back(e.curve->Value(t));
      }
    }
    gp_Vec normal;
    for (std::size_t a = 1; a < points.size(); ++a) {
      for (std::size_t b = a + 1; b < points.size(); ++b) {
        const gp_Vec c = gp_Vec(points[0], points[a]).Crossed(gp_Vec(points[0], points[b]));
        if (c.Magnitude() > normal.Magnitude()) {
          normal = c;
        }
      }
    }
    if (normal.Magnitude() < 1.0e-12) {
      throw std::invalid_argument("the profile has no plane");
    }
    const gp_Pln plane = gp_Pln(points[0], gp_Dir(normal)).Transformed(place);
    TopoDS_Face face;
    builder.MakeFace(face, new Geom_Plane(plane), kEdgeTolerance);
    TopoDS_Wire w;
    builder.MakeWire(w);
    for (const TopoDS_Edge& edge : cap_edges) {
      builder.Add(w, edge.Oriented(TopAbs_FORWARD));
    }
    w.Closed(true);
    builder.Add(face, w);
    for (const TopoDS_Edge& edge : cap_edges) {
      BRepLib::BuildPCurveForEdgeOnPlane(edge, face);
    }
    return face;
  };
  const TopoDS_Face start_cap = cap(start_edges, gp_Trsf());
  const TopoDS_Face end_cap = cap(end_edges, at_end);

  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (const auto& [face, names] : named) {
    builder.Add(shell, face);
  }
  builder.Add(shell, start_cap);
  builder.Add(shell, end_cap);
  BRepLib::SameParameter(shell, 1.0e-5, true);
  BRepLib::UpdateTolerances(shell);
  ShapeFix_Shell fix(shell);
  fix.FixFaceOrientation(shell);
  if (fix.NbShells() != 1) {
    throw std::runtime_error("the helix's faces do not close into one shell");
  }
  TopoDS_Shell fixed = fix.Shell();
  fixed.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, fixed);
  BRepLib::OrientClosedSolid(solid);
  if (!is_valid(solid)) {
    throw std::runtime_error("the helix's B-rep is not valid");
  }
  // Names: the faces kept their identity through the orientation fix (the
  // fix may reverse them), so they are found by their surfaces' TShape.
  FaceNamer namer(solid);
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    for (const auto& [face, names] : named) {
      if (f.Current().IsSame(face)) {
        for (const std::string& name : names) {
          namer.add(f.Current(), name);
        }
      }
    }
    if (f.Current().IsSame(start_cap)) {
      for (const std::string& name : first) {
        namer.add(f.Current(), name);
      }
    }
    if (f.Current().IsSame(end_cap)) {
      for (const std::string& name : last) {
        namer.add(f.Current(), name);
      }
    }
  }
  return namer.shape();
}

std::vector<occ::handle<Geom_Surface>> screwed_surfaces(const NamedWire& loop, const gp_Ax1& axis, double pitch,
                                                        double revolutions, bool left_handed, double exact) {
  Screw screw;
  screw.axis = axis;
  const gp_Ax3 frame(axis.Location(), axis.Direction());
  screw.x = frame.XDirection();
  screw.y = frame.YDirection();
  screw.pitch = pitch;
  screw.sign = left_handed ? -1.0 : 1.0;
  const gp_Vec up(axis.Direction());
  // The profile's edges as screwed_brep takes them (no side whose turns
  // meet), each ending exactly where the next starts.
  std::vector<ProfileEdge> edges;
  for (BRepTools_WireExplorer w(loop.wire); w.More(); w.Next()) {
    const TopoDS_Edge& edge = w.Current();
    ProfileEdge e;
    e.curve = as_bspline(edge);
    const BRepAdaptor_Curve adaptor(edge);
    if (adaptor.GetType() == GeomAbs_Line) {
      const gp_Vec d(e.curve->StartPoint(), e.curve->EndPoint());
      e.along_axis = d.Magnitude() > Precision::Confusion() &&
                     std::abs(std::abs(d.Normalized().Dot(up)) - 1.0) < 1.0e-12 &&
                     gp_Lin(axis).Distance(e.curve->StartPoint()) > Precision::Confusion();
    }
    edges.push_back(e);
  }
  const std::size_t n = edges.size();
  if (n == 0) {
    throw std::invalid_argument("the profile has no edges");
  }
  for (std::size_t i = 0; i < n; ++i) {
    const std::size_t next = (i + 1) % n;
    const gp_Pnt start = edges[i].curve->StartPoint();
    const gp_Pnt to = edges[next].curve->StartPoint();
    if (edges[i].curve->EndPoint().Distance(to) > 1.0e-5) {
      throw std::invalid_argument("the profile's edges do not join");
    }
    edges[i].curve->SetPole(1, start);
    edges[i].curve->SetPole(edges[i].curve->NbPoles(), to);
  }
  double radius = 0.0;
  for (const ProfileEdge& e : edges) {
    for (int k = 1; k <= e.curve->NbPoles(); ++k) {
      radius = std::max(radius, gp_Lin(axis).Distance(e.curve->Pole(k)));
    }
  }
  const Helices helices(screw, revolutions, radius, exact, 7);
  std::vector<occ::handle<Geom_Surface>> surfaces;
  for (const ProfileEdge& e : edges) {
    if (e.along_axis) {
      surfaces.push_back(new Geom_CylindricalSurface(frame, gp_Lin(axis).Distance(e.curve->StartPoint())));
      continue;
    }
    // The edge's B-spline with each pole moved along its helix.
    const occ::handle<Geom_BSplineCurve>& c = e.curve;
    const int nu = c->NbPoles();
    const int nv = helices.poles();
    NCollection_Array2<gp_Pnt> poles(1, nu, 1, nv);
    NCollection_Array2<double> weights(1, nu, 1, nv);
    for (int k = 1; k <= nu; ++k) {
      const std::vector<gp_Pnt> helix = helices.of(c->Pole(k));
      for (int j = 1; j <= nv; ++j) {
        poles.SetValue(k, j, helix[static_cast<std::size_t>(j) - 1]);
        weights.SetValue(k, j, c->Weight(k));
      }
    }
    const occ::handle<Geom_BSplineCurve>& basis = helices.basis();
    if (c->IsRational()) {
      surfaces.push_back(new Geom_BSplineSurface(poles, weights, c->Knots(), basis->Knots(), c->Multiplicities(),
                                                 basis->Multiplicities(), c->Degree(), basis->Degree()));
    } else {
      surfaces.push_back(new Geom_BSplineSurface(poles, c->Knots(), basis->Knots(), c->Multiplicities(),
                                                 basis->Multiplicities(), c->Degree(), basis->Degree()));
    }
  }
  return surfaces;
}

bool is_screwed(const occ::handle<Geom_Surface>& surface) {
  // (Helices::from: the family starts two turns before the loop.)
  const auto spline = occ::down_cast<Geom_BSplineSurface>(surface);
  return !spline.IsNull() && spline->VDegree() == 3 && std::abs(spline->VKnot(1) + 2.0 * kTwoPi) <= 1.0e-9;
}

} // namespace mitcad::geometry::detail
