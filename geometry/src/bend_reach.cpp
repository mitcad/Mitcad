// SPDX-License-Identifier: MIT
#include "bend_reach.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <functional>
#include <limits>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Precision.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Dir.hxx>
#include <gp_XYZ.hxx>

#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "sweep.hpp"

namespace mitcad::geometry::detail {
namespace {

// Points looked at along a curve before the best are refined.
constexpr int kSamples = 32;

// (mitcad#7561) The points looked at along each span of a path's spline, and
// along another curve; how far (radians) its tangent may turn from one to
// the next for the points to tell its bends, and where two curves meet.
constexpr int kSpanSteps = 16;
constexpr int kCurveSteps = 64;
constexpr double kMostTurn = 0.35;
constexpr double kSmoothTurn = 1.0e-4;

// (mitcad#7561) The least a path's unit tangent runs along the normal of the
// profile's plane for it to run one way: more than the tangent can turn
// between two of the points and back.
constexpr double kOneWay = 0.2;

// (mitcad#7561) The parameters between which the curve is one polynomial (or
// one conic): a B-spline's knots inside its range, read from the B-spline
// itself (OCCT's NbIntervals(GeomAbs_CN) can count a whole one as one, see
// geometry/analysis's add_knots). Empty for a curve whose spans are not known.
std::vector<double> span_ends(const GeomAdaptor_Curve& curve) {
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  std::vector<double> ends{first};
  switch (curve.GetType()) {
  case GeomAbs_Line:
  case GeomAbs_Circle:
  case GeomAbs_Ellipse:
  case GeomAbs_BezierCurve:
    break;
  case GeomAbs_BSplineCurve: {
    const occ::handle<Geom_BSplineCurve> spline = curve.BSpline();
    const double slack = Precision::PConfusion();
    if (first < spline->Knot(1) - slack || last > spline->Knot(spline->NbKnots()) + slack) {
      return {}; // (A periodic one past its period.)
    }
    for (int i = 1; i <= spline->NbKnots(); ++i) {
      if (spline->Knot(i) > ends.back() + slack && spline->Knot(i) < last - slack) {
        ends.push_back(spline->Knot(i));
      }
    }
    break;
  }
  default:
    return {};
  }
  ends.push_back(last);
  return ends;
}

// (mitcad#7561) Whether `holds` is true of the unit tangent (along the wire)
// and the curvature at points along every curve of the spine, close enough
// together to tell of the curve between them; false where they are not.
bool holds_along(const Spine& spine, const std::function<bool(const gp_Vec&, double)>& holds) {
  for (int i = 0; i < spine.edge_count(); ++i) {
    const Spine::EdgeCurve edge = spine.edge_curve(i);
    const GeomAdaptor_Curve curve(edge.curve, edge.first, edge.last);
    const std::vector<double> ends = span_ends(curve);
    if (ends.empty()) {
      return false;
    }
    const bool spline = curve.GetType() == GeomAbs_BSplineCurve || curve.GetType() == GeomAbs_BezierCurve;
    const int steps = spline ? std::max(kSpanSteps, 4 * curve.Degree()) : kCurveSteps;
    std::optional<gp_Vec> before;
    for (std::size_t span = 0; span + 1 < ends.size(); ++span) {
      for (int k = 0; k <= steps; ++k) {
        gp_Pnt point;
        gp_Vec d1;
        gp_Vec d2;
        curve.D2(k == steps ? ends[span + 1] : ends[span] + (ends[span + 1] - ends[span]) * k / steps, point, d1, d2);
        const double speed = d1.Magnitude();
        if (speed <= Precision::Confusion()) {
          return false;
        }
        const gp_Vec tangent = d1 / (edge.forward ? speed : -speed);
        if ((before && before->Angle(tangent) > kMostTurn) ||
            !holds(tangent, d1.Crossed(d2).Magnitude() / (speed * speed * speed))) {
          return false;
        }
        before = tangent;
      }
    }
  }
  return spine.edge_count() > 0;
}

// How far the profile reaches in the bend, in words.
std::string reaching(const std::string& profile, const BendReach& bend) {
  return profile + " reaches " + overhang_text(bend.reach) +
         " towards the center of a bend of the path with radius " + overhang_text(bend.radius);
}

// That a sweep without such a bend passes through itself, in words.
std::string crossing(const std::string& what) {
  return what + " passes through itself along its path and could not be built in pieces there";
}

} // namespace

Farthest farthest_on(const TopoDS_Edge& edge, const gp_Pnt& from, const gp_Vec& direction) {
  const BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  const auto height = [&](double t) { return gp_Vec(from, curve.Value(t)).Dot(direction); };
  if (curve.GetType() == GeomAbs_Line) {
    const double a = height(first);
    const double b = height(last);
    return a >= b ? Farthest{first, a} : Farthest{last, b};
  }
  std::vector<double> heights;
  heights.reserve(kSamples + 1);
  double low = std::numeric_limits<double>::infinity();
  Farthest best{first, -std::numeric_limits<double>::infinity()};
  const auto parameter = [&](int k) { return k == kSamples ? last : first + (last - first) * k / kSamples; };
  for (int k = 0; k <= kSamples; ++k) {
    heights.push_back(height(parameter(k)));
    low = std::min(low, heights.back());
    if (heights.back() > best.height) {
      best = {parameter(k), heights.back()};
    }
  }
  // Each of the points no lower than its neighbors and near the best: the
  // farthest point lies between its neighbors (golden section).
  const double worth = best.height - 0.1 * (best.height - low);
  const double ratio = (std::sqrt(5.0) - 1.0) / 2.0;
  for (int k = 0; k <= kSamples; ++k) {
    const double here = heights[static_cast<std::size_t>(k)];
    if (here < worth || (k > 0 && heights[static_cast<std::size_t>(k - 1)] > here) ||
        (k < kSamples && heights[static_cast<std::size_t>(k + 1)] > here)) {
      continue;
    }
    double a = parameter(std::max(0, k - 1));
    double b = parameter(std::min(kSamples, k + 1));
    for (int step = 0; step < 60; ++step) {
      const double c = b - ratio * (b - a);
      const double d = a + ratio * (b - a);
      if (height(c) > height(d)) {
        b = d;
      } else {
        a = c;
      }
    }
    const double t = (a + b) / 2.0;
    const double refined = height(t);
    if (refined > best.height) {
      best = {t, refined};
    }
  }
  return best;
}

double farthest_along(const std::vector<TopoDS_Edge>& edges, const gp_Pnt& from, const gp_Vec& direction) {
  double most = -std::numeric_limits<double>::infinity();
  for (const TopoDS_Edge& edge : edges) {
    most = std::max(most, farthest_on(edge, from, direction).height);
  }
  return most;
}

bool square_to(const std::vector<TopoDS_Edge>& edges, const gp_Dir& along) {
  if (edges.empty()) {
    return false;
  }
  const BRepAdaptor_Curve first(edges.front());
  const gp_Pnt from = first.Value(first.FirstParameter());
  const auto wide = [&](const gp_Dir& way) {
    return farthest_along(edges, from, gp_Vec(way)) + farthest_along(edges, from, gp_Vec(way.Reversed()));
  };
  const gp_Dir x = any_normal(along);
  return wide(along) <= 1.0e-6 * std::max(wide(x), wide(along.Crossed(x)));
}

double reach_within(const std::vector<TopoDS_Edge>& edges, const gp_Pnt& from) {
  Bnd_Box box;
  for (const TopoDS_Edge& edge : edges) {
    BRepBndLib::Add(edge, box);
  }
  if (box.IsVoid()) {
    return 0.0;
  }
  const gp_XYZ low = box.CornerMin().XYZ() - from.XYZ();
  const gp_XYZ high = box.CornerMax().XYZ() - from.XYZ();
  return gp_Vec(std::max(std::abs(low.X()), std::abs(high.X())), std::max(std::abs(low.Y()), std::abs(high.Y())),
                std::max(std::abs(low.Z()), std::abs(high.Z())))
      .Magnitude();
}

bool bends_wider_than(const Spine& spine, double radius) {
  // (The points first: they find a curve without a direction at its end.)
  const double most = 1.0 / radius;
  if (!holds_along(spine, [&](const gp_Vec&, double curvature) { return curvature <= most; })) {
    return false;
  }
  const int edges = spine.edge_count();
  for (int i = 0; i < (spine.closed() ? edges : edges - 1); ++i) {
    const gp_Dir out = spine.edge_tangent(i, spine.edge_length(i));
    if (out.Angle(spine.edge_tangent((i + 1) % edges, 0.0)) > kSmoothTurn) {
      return false;
    }
  }
  return true;
}

bool runs_one_way(const Spine& spine, const gp_Dir& normal) {
  std::optional<bool> onwards;
  return holds_along(spine, [&](const gp_Vec& tangent, double) {
    const double along = tangent.Dot(gp_Vec(normal));
    if (!onwards) {
      onwards = along > 0.0;
    }
    return (*onwards ? along : -along) >= kOneWay;
  });
}

std::vector<TopoDS_Edge> loop_edges(const std::vector<NamedWire>& loops) {
  std::vector<TopoDS_Edge> edges;
  for (const NamedWire& loop : loops) {
    for (TopExp_Explorer e(loop.wire, TopAbs_EDGE); e.More(); e.Next()) {
      edges.push_back(TopoDS::Edge(e.Current()));
    }
  }
  return edges;
}

std::optional<BendReach> worse(const std::optional<BendReach>& a, const std::optional<BendReach>& b) {
  if (!a || !b) {
    return a ? a : b;
  }
  return b->reach * a->radius > a->reach * b->radius ? b : a;
}

void add_section(std::vector<SectionInBend>& sections, const Spine& spine, double s,
                 const std::vector<NamedWire>& loops) {
  add_copy(sections, spine, s, loop_edges(loops), std::numeric_limits<double>::infinity());
}

void add_copy(std::vector<SectionInBend>& sections, const Spine& spine, double s,
              const std::vector<TopoDS_Edge>& edges, double within) {
  if (edges.empty()) {
    return;
  }
  const double slack = 1.0e-9 * std::max(1.0, spine.length());
  for (int i = 0; i < spine.edge_count(); ++i) {
    const double local = s - spine.edge_start(i);
    if (local < -slack || local > spine.edge_length(i) + slack || spine.edge_straight(i)) {
      continue;
    }
    const std::optional<std::pair<double, gp_Dir>> bend = spine.edge_bend(i, local);
    if (!bend || within < 1.0 / bend->first - kAxisTouch) {
      continue;
    }
    SectionInBend section;
    section.at = spine.edge_point(i, std::clamp(local, 0.0, spine.edge_length(i)));
    section.inward = gp_Vec(bend->second);
    section.radius = 1.0 / bend->first;
    section.curve = i;
    section.edges = edges;
    sections.push_back(std::move(section));
  }
}

std::optional<BendReach> reached_bend(const std::vector<SectionInBend>& sections) {
  std::optional<BendReach> worst;
  for (const SectionInBend& section : sections) {
    const double reach = farthest_along(section.edges, section.at, section.inward);
    if (reach >= section.radius - kAxisTouch) {
      worst = worse(worst, BendReach{section.radius, reach, section.at, section.curve});
    }
  }
  return worst;
}

std::string bend_refusal(const std::string& what, const std::string& profile, const BendReach& bend,
                         const std::string& why) {
  char numbers[256];
  std::snprintf(numbers, sizeof numbers,
                "; curve %d of the swept path bends with radius %.9g mm at (%.6g, %.6g, %.6g), reached %.9g mm",
                bend.curve + 1, bend.radius, bend.at.X(), bend.at.Y(), bend.at.Z(), bend.reach);
  const std::string said = what + " could not be built: " + reaching(profile, bend);
  // (The detail's own text in front, what failed; then the sentence.)
  return placed_error(said, (why.empty() ? std::string() : why + ": ") + said + numbers, {point_place(bend.at)});
}

std::string crossing_refusal(const std::string& what, const std::string& why, const gp_Pnt& where) {
  return placed_error(crossing(what), what + " passes through itself; in pieces: " + why, {point_place(where)});
}

void note_fold(std::optional<BendFold>& known, const BendFold& found) {
  if (!known || (found.bend && !known->bend)) {
    known = found;
  } else if (found.bend && found.bend->reach * known->bend->radius > known->bend->reach * found.bend->radius) {
    known = found;
  }
}

std::string fold_refusal(const std::string& what, const std::string& profile, const BendFold& fold,
                         const std::string& why) {
  return fold.bend ? bend_refusal(what, profile, *fold.bend, why) : crossing_refusal(what, why, fold.at);
}

void keep_folded(Shape& made, const std::string& what, const std::string& profile, const BendFold& fold) {
  if (!(volume(made) > 0.0)) {
    throw std::runtime_error(fold_refusal(what, profile, fold, "the solid is turned inside out"));
  }
  note_folded(made, what, profile, fold);
}

void note_folded(Shape& made, const std::string& what, const std::string& profile, const BendFold& fold) {
  const gp_Pnt& at = fold.bend ? fold.bend->at : fold.at;
  made.add_note(fold.bend ? what + " passes through itself: " + reaching(profile, *fold.bend) : crossing(what),
                {Shape::NotePlace::at(at.X(), at.Y(), at.Z())});
}

std::string loft_crossing_refusal(const std::string& why, const gp_Pnt& where) {
  const std::string said = "the loft passes through itself along its center line";
  return placed_error(said, said + ": " + why, {point_place(where)});
}

} // namespace mitcad::geometry::detail
