// SPDX-License-Identifier: MIT
#include "isocline_fit.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <optional>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom2d_Curve.hxx>
#include <NCollection_HArray1.hxx>
#include <Precision.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>

namespace mitcad::geometry::detail {
namespace {

constexpr double kTwoPi = 6.28318530717958647692;
// How far (mm) the curve may run from the contour between its points.
constexpr double kFit = 1.0e-7;
// How near each other (mm) the ends of a walked contour round an axis lie for
// it to be the whole circle.
constexpr double kEnds = 1.0e-5;
// A point is on the contour when the next step to it is shorter (mm).
constexpr double kSettled = 1.0e-9;
// Points nearer to each other (mm) are one.
constexpr double kNear = 1.0e-6;
// The spans the contour is first cut into, how often they are halved where
// the curve is off, and the most points a curve is given.
constexpr int kFirstSpans = 16;
constexpr int kHalvings = 12;
constexpr std::size_t kMostPoints = 4096;
// A point found farther from the walked curve than this share of its
// length, or where the contour runs more than 60 degrees off it, is on
// another part of the contour.
constexpr double kReach = 0.05;
constexpr double kSameWay = 0.5;
// The chords a walked contour's length and turn are measured along.
constexpr int kChords = 32;

// A point of the contour and the direction of the contour there (either
// way along it, any length).
struct Place {
  gp_Pnt point;
  gp_Vec along;
};

// Where a face's surface has its normal at one angle to a direction.
class Contour {
public:
  Contour(const TopoDS_Face& face, const gp_Dir& direction, double lean)
      : m_surface(face, false), m_direction(direction), m_lean(lean) {}

  // The point of the surface at (u, v) and the contour's direction there,
  // of the contour through that point.
  std::optional<Place> at(const gp_Pnt2d& uv) const {
    const std::optional<Local> local = local_at(uv);
    if (!local) {
      return std::nullopt;
    }
    return Place{local->point, local->du * -local->fv + local->dv * local->fu};
  }

  // The point of the contour reached from (u, v) by steps across it along
  // the surface, at most `reach` mm in all; none where the normal does not
  // turn or the steps do not settle.
  std::optional<Place> settled(gp_Pnt2d uv, double reach) const {
    constexpr int kSteps = 25;
    double moved = 0.0;
    for (int i = 0; i < kSteps; ++i) {
      const std::optional<Local> local = local_at(uv);
      if (!local) {
        return std::nullopt;
      }
      // The gradient of the lean along the surface, by its metric.
      const double e = local->du.Dot(local->du);
      const double f = local->du.Dot(local->dv);
      const double g = local->dv.Dot(local->dv);
      const double det = e * g - f * f;
      if (!(det > 0.0)) {
        return std::nullopt;
      }
      const double gu = (g * local->fu - f * local->fv) / det;
      const double gv = (e * local->fv - f * local->fu) / det;
      const double slope2 = local->fu * gu + local->fv * gv;
      if (!(slope2 > 1.0e-20)) {
        return std::nullopt;
      }
      const double step = std::abs(local->off) / std::sqrt(slope2);
      moved += step;
      if (moved > reach) {
        return std::nullopt;
      }
      const double share = -local->off / slope2;
      uv.SetCoord(uv.X() + share * gu, uv.Y() + share * gv);
      if (step <= kSettled) {
        return at(uv);
      }
    }
    return std::nullopt;
  }

private:
  // The surface at a place: how far its normal's lean is from the contour's
  // (`off`) and how that changes along u and v.
  struct Local {
    gp_Pnt point;
    gp_Vec du;
    gp_Vec dv;
    double off = 0.0;
    double fu = 0.0;
    double fv = 0.0;
  };

  std::optional<Local> local_at(const gp_Pnt2d& uv) const {
    Local local;
    gp_Vec duu;
    gp_Vec dvv;
    gp_Vec duv;
    m_surface.D2(uv.X(), uv.Y(), local.point, local.du, local.dv, duu, dvv, duv);
    const gp_Vec normal = local.du.Crossed(local.dv);
    const double size = normal.Magnitude();
    if (!(size > 1.0e-10 * local.du.Magnitude() * local.dv.Magnitude()) || !(size > 0.0)) {
      return std::nullopt;
    }
    const gp_Vec unit = normal / size;
    const gp_Vec view(m_direction);
    const double lean = unit.Dot(view);
    const gp_Vec along_u = duu.Crossed(local.dv) + local.du.Crossed(duv);
    const gp_Vec along_v = duv.Crossed(local.dv) + local.du.Crossed(dvv);
    local.off = lean - m_lean;
    local.fu = (along_u.Dot(view) - lean * along_u.Dot(unit)) / size;
    local.fv = (along_v.Dot(view) - lean * along_v.Dot(unit)) / size;
    return local;
  }

  BRepAdaptor_Surface m_surface;
  gp_Dir m_direction;
  double m_lean;
};

// A point the curve runs through, at the parameter `t` of the walked edge.
struct Station {
  double t = 0.0;
  gp_Pnt point;
};

// The curve through the stations and its parameter at each.
struct Fit {
  occ::handle<Geom_BSplineCurve> curve;
  std::vector<double> at;
};

// The contour's direction at one end of the stations, a unit vector the way
// the curve runs there (`chord`); none where it is not known or runs across
// the chord.
std::optional<gp_Vec> end_tangent(const std::optional<Place>& end, const gp_Vec& chord) {
  if (!end || !(end->along.Magnitude() > 1.0e-15) || !(chord.Magnitude() > 0.0)) {
    return std::nullopt;
  }
  const gp_Vec along = end->along.Normalized();
  const double same = along.Dot(chord.Normalized());
  if (std::abs(same) < kSameWay) {
    return std::nullopt;
  }
  return same < 0.0 ? along.Reversed() : along;
}

Fit through(const std::vector<Station>& stations, const std::optional<Place>& start,
            const std::optional<Place>& finish) {
  Fit fit;
  const int count = static_cast<int>(stations.size());
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, count);
  occ::handle<NCollection_HArray1<double>> params = new NCollection_HArray1<double>(1, count);
  double run = 0.0;
  for (std::size_t i = 0; i < stations.size(); ++i) {
    if (i > 0) {
      run += stations[i].point.Distance(stations[i - 1].point);
    }
    fit.at.push_back(run);
    points->SetValue(static_cast<int>(i) + 1, stations[i].point);
    params->SetValue(static_cast<int>(i) + 1, run);
  }
  GeomAPI_Interpolate interpolate(points, params, false, 0.1 * kNear);
  const std::size_t last = stations.size() - 1;
  const std::optional<gp_Vec> first_way = end_tangent(start, gp_Vec(stations[0].point, stations[1].point));
  const std::optional<gp_Vec> last_way =
      end_tangent(finish, gp_Vec(stations[last - 1].point, stations[last].point));
  if (first_way && last_way) {
    interpolate.Load(*first_way, *last_way, false);
  }
  interpolate.Perform();
  if (interpolate.IsDone()) {
    fit.curve = interpolate.Curve();
  }
  return fit;
}

// How far `point` is from the curve between the parameters `from` and `to`.
double off_curve(const Geom_BSplineCurve& curve, double from, double to, const gp_Pnt& point) {
  double t = 0.5 * (from + to);
  for (int i = 0; i < 8; ++i) {
    gp_Pnt on;
    gp_Vec speed;
    curve.D1(t, on, speed);
    const double square = speed.SquareMagnitude();
    if (!(square > 0.0)) {
      break;
    }
    t = std::clamp(t + gp_Vec(on, point).Dot(speed) / square, from, to);
  }
  return curve.Value(t).Distance(point);
}

// The length of the curve between two parameters, along chords.
double chord_length(const BRepAdaptor_Curve& curve, double first, double last) {
  double length = 0.0;
  for (int i = 1; i <= kChords; ++i) {
    const double from = first + (last - first) * (i - 1) / kChords;
    const double to = first + (last - first) * i / kChords;
    length += curve.Value(from).Distance(curve.Value(to));
  }
  return length;
}

// The axis a torus or another surface of revolution turns about.
std::optional<gp_Ax1> axis_of(const BRepAdaptor_Surface& surface) {
  switch (surface.GetType()) {
  case GeomAbs_Torus:
    return surface.Torus().Axis();
  case GeomAbs_SurfaceOfRevolution:
    return surface.AxeOfRevolution();
  default:
    return std::nullopt;
  }
}

} // namespace

occ::handle<Geom_BSplineCurve> fitted_isocline(const TopoDS_Face& face, const TopoDS_Edge& walked,
                                               const gp_Dir& direction, double lean) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> on_face = BRep_Tool::CurveOnSurface(walked, face, first, last);
  if (on_face.IsNull() || !(last > first)) {
    return {};
  }
  const BRepAdaptor_Curve curve(walked);
  const double length = chord_length(curve, first, last);
  if (!(length > 100.0 * kNear)) {
    return {};
  }
  const Contour contour(face, direction, lean);
  // The contour's point beside the walked curve's at t.
  const auto beside = [&](double t) -> std::optional<gp_Pnt> {
    const std::optional<Place> place = contour.settled(on_face->Value(t), kReach * length);
    if (!place) {
      return std::nullopt;
    }
    gp_Pnt at;
    gp_Vec way;
    curve.D1(t, at, way);
    const double sizes = way.Magnitude() * place->along.Magnitude();
    if (!(sizes > 0.0) || std::abs(way.Dot(place->along)) < kSameWay * sizes) {
      return std::nullopt;
    }
    return place->point;
  };

  std::vector<Station> stations{{first, curve.Value(first)}};
  const gp_Pnt end = curve.Value(last);
  for (int i = 1; i < kFirstSpans; ++i) {
    const double t = first + (last - first) * i / kFirstSpans;
    const std::optional<gp_Pnt> point = beside(t);
    if (point && point->Distance(stations.back().point) > kNear && point->Distance(end) > kNear) {
      stations.push_back({t, *point});
    }
  }
  if (stations.size() < 3) {
    return {};
  }
  stations.push_back({last, end});

  const std::optional<Place> start = contour.at(on_face->Value(first));
  const std::optional<Place> finish = contour.at(on_face->Value(last));
  Fit fit = through(stations, start, finish);
  for (int pass = 0; pass < kHalvings && !fit.curve.IsNull() && stations.size() < kMostPoints; ++pass) {
    std::vector<Station> closer;
    for (std::size_t i = 0; i + 1 < stations.size(); ++i) {
      closer.push_back(stations[i]);
      const double t = 0.5 * (stations[i].t + stations[i + 1].t);
      const std::optional<gp_Pnt> point = beside(t);
      if (point && point->Distance(stations[i].point) > kNear && point->Distance(stations[i + 1].point) > kNear &&
          off_curve(*fit.curve, fit.at[i], fit.at[i + 1], *point) > kFit) {
        closer.push_back({t, *point});
      }
    }
    closer.push_back(stations.back());
    if (closer.size() == stations.size()) {
      break;
    }
    stations = std::move(closer);
    fit = through(stations, start, finish);
  }
  return fit.curve;
}

TopoDS_Edge round_isocline(const TopoDS_Face& face, const TopoDS_Edge& walked, const gp_Dir& direction,
                           double lean) {
  const std::optional<gp_Ax1> axis = axis_of(BRepAdaptor_Surface(face, false));
  if (!axis || !axis->Direction().IsParallel(direction, Precision::Angular())) {
    return {};
  }
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> on_face = BRep_Tool::CurveOnSurface(walked, face, first, last);
  if (on_face.IsNull() || !(last > first)) {
    return {};
  }
  const BRepAdaptor_Curve curve(walked);
  const double length = chord_length(curve, first, last);
  if (!(length > 100.0 * kNear)) {
    return {};
  }
  // The normal turns with the surface about the axis, so the whole circle
  // through one point of the contour is on it.
  const std::optional<Place> middle =
      Contour(face, direction, lean).settled(on_face->Value(0.5 * (first + last)), kReach * length);
  if (!middle) {
    return {};
  }
  const gp_Vec up(axis->Direction());
  const gp_Pnt centre = axis->Location().Translated(up * gp_Vec(axis->Location(), middle->point).Dot(up));
  const double radius = centre.Distance(middle->point);
  if (!(radius > kNear)) {
    return {};
  }
  const auto off_circle = [&](const gp_Pnt& p) {
    const gp_Vec out(centre, p);
    const double height = out.Dot(up);
    return std::hypot(height, (out - up * height).Magnitude() - radius);
  };
  const gp_Pnt start = curve.Value(first);
  if (off_circle(start) > kReach * length) {
    return {};
  }
  // How far round the axis the walked curve runs, all along this circle.
  double turn = 0.0;
  gp_Vec before(centre, start);
  for (int i = 1; i <= kChords; ++i) {
    const gp_Pnt at = curve.Value(first + (last - first) * i / kChords);
    if (off_circle(at) > kReach * length) {
      return {};
    }
    const gp_Vec now(centre, at);
    turn += std::atan2(before.Crossed(now).Dot(up), before.Dot(now));
    before = now;
  }
  const double turned = std::abs(turn);
  if (!(turned * radius > 100.0 * kNear)) {
    return {};
  }
  const gp_Dir normal = turn > 0.0 ? axis->Direction() : axis->Direction().Reversed();
  const gp_Circ circle(gp_Ax2(centre, normal, gp_Dir(gp_Vec(centre, start))), radius);
  const bool whole = (kTwoPi - turned) * radius <= kEnds;
  BRepBuilderAPI_MakeEdge edge(circle, 0.0, whole ? kTwoPi : turned);
  return edge.IsDone() ? edge.Edge() : TopoDS_Edge();
}

} // namespace mitcad::geometry::detail
