// SPDX-License-Identifier: MIT
#include "leaning_sheet.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <iomanip>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BSplCLib.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <GeomAPI_ExtremaCurveCurve.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomConvert.hxx>
#include <GeomConvert_ApproxCurve.hxx>
#include <GeomConvert_CompCurveToBSplineCurve.hxx>
#include <GeomFill_Generator.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Line.hxx>
#include <Geom_OffsetCurve.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>
#include <gp_XY.hxx>

#include "history.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "spine.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

// The messages are listed in core/model-base (KernelError::SHEET_TAPER_*)
// for the translations.
const char* const kFolds =
    "a leaning wall folds: its curve bends too tightly or is too short for the taper; make the angle or the distance "
    "smaller, or lean the wall the other way";
const char* const kCrosses =
    "the leaning walls cross each other before the end of the extrusion; make the angle or the distance smaller";
const char* const kNoSide =
    "a curve runs along the extrusion's direction, where a taper has no side to lean its wall to; choose another "
    "direction or set the taper to 0";
const char* const kTurnsBack =
    "the curves turn back on themselves at a corner, where leaning walls do not meet; set the taper to 0 or change "
    "the curves";
const char* const kOutOfLevel =
    "curves that rise or fall along the extrusion's direction meet at a corner, where their leaning walls end at "
    "different points; round the corner, or extrude each curve by itself";
const char* const kNotBuilt = "the leaning walls could not be built from the curves; make the angle smaller";

const double kPi = std::acos(-1.0);

// How far (mm) an edge may lie from its vertices and its faces.
constexpr double kGap = 1.0e-4;

[[noreturn]] void refuse(const char* said, const std::string& detail, const gp_Pnt& at) {
  throw std::invalid_argument(placed_error(said, std::string(said) + " (" + detail + ")", {point_place(at)}));
}

std::string number(double value) {
  std::ostringstream text;
  text << std::setprecision(4) << value;
  return text.str();
}

// The plane across the way up, seen against the view: a turn to the left is
// counter-clockwise in its coordinates.
struct Level {
  gp_Dir view;
  gp_Dir up;
  gp_Dir ex;
  gp_Dir ey;

  gp_XY flat(const gp_XYZ& v) const { return gp_XY(v.Dot(ex.XYZ()), v.Dot(ey.XYZ())); }
  gp_Vec space(const gp_XY& v) const { return gp_Vec(ex) * v.X() + gp_Vec(ey) * v.Y(); }
};

// The unit vector to the left of a direction in the plane.
std::optional<gp_XY> left_of(const gp_XY& along) {
  const double length = along.Modulus();
  if (!(length > 1.0e-9)) {
    return std::nullopt;
  }
  return gp_XY(-along.Y() / length, along.X() / length);
}

enum class Kind { Line, Arc, Free };

// A curve of the chain, running along it.
struct Wall {
  std::string name;
  Kind kind = Kind::Free;
  occ::handle<Geom_Curve> curve;
  double first = 0.0;
  double last = 0.0;
  gp_Pnt start;
  gp_Pnt end;
  gp_Vec start_tangent; // unit
  gp_Vec end_tangent;
  gp_XY start_left; // the unit vector to its left there
  gp_XY end_left;
  // An arc (its plane across the way up): its centre, and +1 where it runs
  // counter-clockwise against the view, so that its left lies inwards.
  gp_Pnt centre;
  double radius = 0.0;
  double sense = 1.0;
  bool full = false; // a whole circle
};

// How two neighbouring walls meet, or that a chain ends.
enum class Corner {
  End,    // an open chain's end
  Smooth, // tangent: the walls share a straight line
  Exact,  // lines and arcs at an angle: the walls' surfaces cross in a line or a conic
  Ruled,  // any other curve at an angle: as the solid's ruled taper meets there
};

struct Joint {
  int before = -1;
  int after = -1;
  Corner corner = Corner::End;
  gp_Pnt base;
};

// Where a joint lies with the curves moved to their left by some distance.
struct Place {
  gp_XY at;   // moved from the joint's base, in the plane
  gp_XY rate; // its change by the distance moved
  // Ruled corners: where the moved curves are cut off (they cross), or
  // whether they run on along their tangents to the corner (they part).
  std::optional<double> before_ends;
  std::optional<double> after_starts;
  bool mitre = false;
};

// The mitre of two unit vectors to the left: moved by it, both sides move by
// one to their left. None where the sides turn back on each other.
std::optional<gp_XY> mitre_of(const gp_XY& a, const gp_XY& b) {
  const double along = 1.0 + a.Dot(b);
  if (!(along > 1.0e-6)) {
    return std::nullopt;
  }
  return (a + b) / along;
}

// The line or circle of a wall moved to its left.
struct Track {
  bool circle = false;
  gp_XY point;
  gp_XY along;
  gp_XY centre;
  double radius = 0.0;
};

std::vector<gp_XY> line_circle(const Track& line, const Track& circle) {
  const gp_XY f = line.point - circle.centre;
  const double b = f.Dot(line.along);
  double square = b * b - (f.SquareModulus() - circle.radius * circle.radius);
  if (square < 0.0 && square > -1.0e-12 * std::max(1.0, circle.radius * circle.radius)) {
    square = 0.0;
  }
  if (square < 0.0) {
    return {};
  }
  const double root = std::sqrt(square);
  return {line.point + line.along * (-b - root), line.point + line.along * (-b + root)};
}

std::vector<gp_XY> crossings(const Track& a, const Track& b) {
  if (!a.circle && !b.circle) {
    const double turn = a.along.Crossed(b.along);
    if (std::abs(turn) < 1.0e-12) {
      return {};
    }
    return {a.point + a.along * ((b.point - a.point).Crossed(b.along) / turn)};
  }
  if (!a.circle) {
    return line_circle(a, b);
  }
  if (!b.circle) {
    return line_circle(b, a);
  }
  // Two circles cross on the line where their powers agree.
  const gp_XY between = b.centre - a.centre;
  const double d = between.Modulus();
  if (!(d > 1.0e-9)) {
    return {};
  }
  Track line;
  line.along = gp_XY(-between.Y() / d, between.X() / d);
  line.point = a.centre + between * ((a.radius * a.radius - b.radius * b.radius + d * d) / (2.0 * d * d));
  return line_circle(line, a);
}

// The curve as a polynomial B-spline over the same parameters: exactly for
// one, any other approximated within 1e-7 mm; null when that does not reach
// 1e-6 mm. (Polynomial, so that the ruled surface runs
// evenly from one curve to the other.)
occ::handle<Geom_BSplineCurve> spline_over(const occ::handle<Geom_Curve>& curve, double from, double to) {
  const occ::handle<Geom_Curve> trimmed = new Geom_TrimmedCurve(curve, from, to);
  const GeomAdaptor_Curve kind(curve);
  occ::handle<Geom_BSplineCurve> result;
  if ((kind.GetType() == GeomAbs_BSplineCurve || kind.GetType() == GeomAbs_BezierCurve) && !kind.IsRational()) {
    result = GeomConvert::CurveToBSplineCurve(trimmed);
  } else {
    GeomConvert_ApproxCurve approximation(trimmed, Precision::Confusion(), GeomAbs_C1, 1000, 14);
    if (approximation.HasResult() && approximation.MaxError() <= 1.0e-6) {
      result = approximation.Curve();
    }
  }
  if (!result.IsNull() && result->IsPeriodic()) {
    result->SetNotPeriodic();
  }
  return result;
}

occ::handle<Geom_BSplineCurve> straight_piece(const gp_Pnt& from, const gp_Pnt& to, double span) {
  NCollection_Array1<gp_Pnt> poles(1, 2);
  poles.SetValue(1, from);
  poles.SetValue(2, to);
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, span);
  NCollection_Array1<int> ends(1, 2);
  ends.SetValue(1, 2);
  ends.SetValue(2, 2);
  return new Geom_BSplineCurve(poles, knots, ends, 1);
}

// The straight curve on a surface from `a` at `first` to `b` at `last`.
occ::handle<Geom2d_Curve> straight_on(const gp_Pnt2d& a, const gp_Pnt2d& b, double first, double last) {
  const gp_Vec2d along(a, b);
  const double range = last - first;
  if (std::abs(along.Magnitude() - range) <= 1.0e-12 * std::max(1.0, range)) {
    const gp_Dir2d direction(along);
    return new Geom2d_Line(a.Translated(gp_Vec2d(direction) * -first), direction);
  }
  NCollection_Array1<gp_Pnt2d> poles(1, 2);
  poles.SetValue(1, a);
  poles.SetValue(2, b);
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, first);
  knots.SetValue(2, last);
  NCollection_Array1<int> ends(1, 2);
  ends.SetValue(1, 2);
  ends.SetValue(2, 2);
  return new Geom2d_BSplineCurve(poles, knots, ends, 1);
}

// An edge's curve over its range.
struct Run {
  occ::handle<Geom_Curve> curve;
  double first = 0.0;
  double last = 0.0;

  gp_Pnt start() const { return curve->Value(first); }
  gp_Pnt end() const { return curve->Value(last); }
};

Run straight_run(const gp_Pnt& from, const gp_Pnt& to) {
  const gp_Vec along(from, to);
  return {new Geom_Line(from, gp_Dir(along)), 0.0, along.Magnitude()};
}

// The chain at one height.
struct Section {
  double height = 0.0;
  double moved = 0.0; // to the left
  std::vector<Place> places;
  std::vector<gp_Pnt> points;
  std::vector<Run> runs;
  std::vector<std::array<double, 2>> angles; // of an arc's ends on its circle
};

class Leaning {
public:
  Leaning(const Path& chain, const gp_Vec& shift, const gp_Dir& view, bool against,
          const std::vector<LeaningSpan>& spans)
      : m_spans(spans) {
    if (chain.empty() || spans.empty()) {
      throw std::invalid_argument("a chain has no curves");
    }
    const gp_Dir across = any_normal(view);
    m_level = {view, against ? view.Reversed() : view, across, view.Crossed(across)};
    for (const PathCurve& piece : chain) {
      add(piece, shift);
    }
    join();
    // One angle through the curves' own plane: walls straight through it,
    // unless a corner is ruled, whose walls bend there.
    const bool ruled = std::any_of(m_joints.begin(), m_joints.end(),
                                   [](const Joint& joint) { return joint.corner == Corner::Ruled; });
    if (m_spans.size() == 2 && !ruled && std::abs(m_spans[0].slope - m_spans[1].slope) < 1.0e-12) {
      LeaningSpan whole = m_spans[0];
      whole.to = m_spans[1].to;
      m_spans.assign(1, whole);
    }
  }

  ShapePtr build(const std::string& feature);

private:
  void add(const PathCurve& piece, const gp_Vec& shift);
  void join();
  const Wall& wall(int i) const { return m_walls[static_cast<std::size_t>(i)]; }
  std::size_t next(std::size_t i) const { return (i + 1) % m_joints.size(); }
  gp_Pnt placed(const Joint& joint, const gp_XY& at, double height) const {
    return joint.base.Translated(m_level.space(at) + gp_Vec(m_level.up) * height);
  }
  std::string names(const Joint& joint) const;

  Track track(const Wall& w, const Joint& joint, double moved) const;
  gp_XY left_at(const Wall& w, const Joint& joint, const gp_XY& at, bool end) const;
  Place exact_corner(const Joint& joint, double moved) const;
  Place ruled_corner(const Joint& joint, double moved) const;
  Place place(const Joint& joint, double moved) const;

  occ::handle<Geom_Curve> moved_curve(const Wall& w, double moved) const;
  void require_unfolded(const Wall& w, double from, double to, double moved) const;
  gp_Dir arc_x(const Wall& w) const;
  double arc_angle(const Wall& w, const gp_Pnt& point, bool end) const;
  Section section(double height, double moved) const;
  void require_apart(const Section& moved, const Section& base) const;
  Run side(std::size_t joint, const Section& low, const Section& high, double slope) const;
  bool looks_against() const;

  Level m_level;
  std::vector<LeaningSpan> m_spans;
  std::vector<Wall> m_walls;
  std::vector<Joint> m_joints;
  bool m_closed = false;
  double m_scale = 1.0;
};

void Leaning::add(const PathCurve& piece, const gp_Vec& shift) {
  Wall w;
  w.name = piece.name;
  const TopoDS_Edge edge = model_edge(piece.curve);
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, w.first, w.last);
  if (curve.IsNull()) {
    throw std::runtime_error(kNotBuilt);
  }
  w.curve = occ::down_cast<Geom_Curve>(curve->Translated(shift));
  gp_Vec a;
  gp_Vec b;
  w.curve->D1(w.first, w.start, a);
  w.curve->D1(w.last, w.end, b);
  if (a.Magnitude() <= gp::Resolution() || b.Magnitude() <= gp::Resolution()) {
    refuse(kNotBuilt, "the curve " + w.name + " has no direction at an end", w.start);
  }
  w.start_tangent = a.Normalized();
  w.end_tangent = b.Normalized();
  const std::optional<gp_XY> start_left = left_of(m_level.flat(w.start_tangent.XYZ()));
  const std::optional<gp_XY> end_left = left_of(m_level.flat(w.end_tangent.XYZ()));
  if (!start_left || !end_left) {
    refuse(kNoSide, "the curve " + w.name + " runs along the direction at an end", start_left ? w.end : w.start);
  }
  w.start_left = *start_left;
  w.end_left = *end_left;
  const GeomAdaptor_Curve kind(w.curve, w.first, w.last);
  if (kind.GetType() == GeomAbs_Line) {
    w.kind = Kind::Line;
  } else if (kind.GetType() == GeomAbs_Circle && kind.Circle().Axis().Direction().IsParallel(m_level.view, 1.0e-9)) {
    const gp_Circ circle = kind.Circle();
    w.kind = Kind::Arc;
    w.centre = circle.Location();
    w.radius = circle.Radius();
    w.sense = circle.Axis().Direction().Dot(m_level.view) > 0.0 ? 1.0 : -1.0;
    w.full = w.last - w.first > 2.0 * kPi - 1.0e-9;
  }
  m_walls.push_back(w);
}

void Leaning::join() {
  for (const Wall& w : m_walls) {
    m_scale = std::max({m_scale, w.start.Distance(m_walls.front().start), w.end.Distance(m_walls.front().start),
                        w.curve->Value(0.5 * (w.first + w.last)).Distance(m_walls.front().start)});
  }
  const double near = 1.0e-6 * m_scale;
  const std::size_t count = m_walls.size();
  m_closed = m_walls.back().end.Distance(m_walls.front().start) <= near;
  for (std::size_t i = 0; i <= count; ++i) {
    if (i == count && m_closed) {
      break;
    }
    Joint joint;
    joint.after = i < count ? static_cast<int>(i) : -1;
    joint.before = i > 0 ? static_cast<int>(i) - 1 : m_closed ? static_cast<int>(count) - 1 : -1;
    if (joint.before < 0 || joint.after < 0) {
      joint.base = joint.after >= 0 ? wall(joint.after).start : wall(joint.before).end;
      m_joints.push_back(joint);
      continue;
    }
    const Wall& before = wall(joint.before);
    const Wall& after = wall(joint.after);
    if (before.end.Distance(after.start) > near) {
      throw std::invalid_argument(placed_error("a curve does not join the curve before it",
                                               "curve " + after.name + " does not join the curve before it",
                                               {point_place(after.start)}));
    }
    joint.base = gp_Pnt((before.end.XYZ() + after.start.XYZ()) / 2.0);
    m_joints.push_back(joint);
  }
  double most = 1.0;
  for (const LeaningSpan& span : m_spans) {
    most = std::max({most, std::abs(span.from * span.slope), std::abs(span.to * span.slope)});
  }
  for (Joint& joint : m_joints) {
    if (joint.before < 0 || joint.after < 0) {
      continue;
    }
    const Wall& before = wall(joint.before);
    const Wall& after = wall(joint.after);
    if ((before.end_left - after.start_left).Modulus() * most < 1.0e-7) {
      joint.corner = Corner::Smooth;
      continue;
    }
    if (std::abs(before.end_tangent.Dot(gp_Vec(m_level.view))) > 1.0e-7 ||
        std::abs(after.start_tangent.Dot(gp_Vec(m_level.view))) > 1.0e-7) {
      refuse(kOutOfLevel, names(joint), joint.base);
    }
    if (!mitre_of(before.end_left, after.start_left)) {
      refuse(kTurnsBack, names(joint), joint.base);
    }
    joint.corner = Corner::Exact;
  }
  // A corner with a curve that is neither a line nor an arc is ruled as the
  // solid's taper rules it, an arc beside it with it.
  for (bool changed = true; changed;) {
    changed = false;
    for (Joint& joint : m_joints) {
      if (joint.corner != Corner::Exact && joint.corner != Corner::Ruled) {
        continue;
      }
      Wall& before = m_walls[static_cast<std::size_t>(joint.before)];
      Wall& after = m_walls[static_cast<std::size_t>(joint.after)];
      if (before.kind != Kind::Free && after.kind != Kind::Free) {
        continue;
      }
      joint.corner = Corner::Ruled;
      for (Wall* w : {&before, &after}) {
        if (w->kind == Kind::Arc) {
          w->kind = Kind::Free;
          changed = true;
        }
      }
    }
  }
}

std::string Leaning::names(const Joint& joint) const {
  if (joint.before < 0) {
    return "the curve " + wall(joint.after).name;
  }
  if (joint.after < 0) {
    return "the curve " + wall(joint.before).name;
  }
  return "the curves " + wall(joint.before).name + " and " + wall(joint.after).name;
}

// (In the plane's coordinates from the joint's base.)
Track Leaning::track(const Wall& w, const Joint& joint, double moved) const {
  Track result;
  if (w.kind == Kind::Arc) {
    result.circle = true;
    result.centre = m_level.flat(w.centre.XYZ() - joint.base.XYZ());
    result.radius = w.radius - w.sense * moved;
    if (!(result.radius > 1.0e-6)) {
      refuse(kFolds, "the arc " + w.name + " of radius " + number(w.radius) + " mm moves " + number(std::abs(moved)) +
                         " mm towards its centre",
             w.curve->Value(0.5 * (w.first + w.last)));
    }
    return result;
  }
  result.along = m_level.flat(w.start_tangent.XYZ());
  result.along.Normalize();
  result.point = w.start_left * moved;
  return result;
}

gp_XY Leaning::left_at(const Wall& w, const Joint& joint, const gp_XY& at, bool end) const {
  if (w.kind != Kind::Arc) {
    return end ? w.end_left : w.start_left;
  }
  const gp_XY inwards = m_level.flat(w.centre.XYZ() - joint.base.XYZ()) - at;
  const double length = inwards.Modulus();
  if (!(length > 1.0e-9)) {
    refuse(kFolds, "the arc " + w.name + " closes up", joint.base);
  }
  return inwards * (w.sense / length);
}

// Where the moved lines and circles of two walls meet, followed from the
// corner as they move: a line and a circle meet twice.
Place Leaning::exact_corner(const Joint& joint, double moved) const {
  const Wall& before = wall(joint.before);
  const Wall& after = wall(joint.after);
  const auto rate = [&](const gp_XY& at) {
    const std::optional<gp_XY> mitre = mitre_of(left_at(before, joint, at, true), left_at(after, joint, at, false));
    if (!mitre) {
      refuse(kFolds, names(joint) + " no longer meet", joint.base);
    }
    return *mitre;
  };
  Place result;
  result.at = gp_XY(0.0, 0.0);
  result.rate = rate(result.at);
  constexpr int kSteps = 32;
  for (int k = 1; k <= kSteps && moved != 0.0; ++k) {
    const double by = moved * k / kSteps;
    const gp_XY expected = result.at + result.rate * (moved / kSteps);
    const std::vector<gp_XY> found = crossings(track(before, joint, by), track(after, joint, by));
    if (found.empty()) {
      refuse(kFolds, names(joint) + " no longer meet moved by " + number(std::abs(by)) + " mm", joint.base);
    }
    result.at = *std::min_element(found.begin(), found.end(), [&expected](const gp_XY& a, const gp_XY& b) {
      return (a - expected).SquareModulus() < (b - expected).SquareModulus();
    });
    result.rate = rate(result.at);
  }
  return result;
}

// As the solid's taper of such curves (sweep.cpp, ruled_taper): where the
// moved curves part, each runs on along its end tangent to the mitre, and
// where they cross both end there.
Place Leaning::ruled_corner(const Joint& joint, double moved) const {
  const Wall& before = wall(joint.before);
  const Wall& after = wall(joint.after);
  Place result;
  result.rate = *mitre_of(before.end_left, after.start_left);
  result.at = result.rate * moved;
  if (moved == 0.0) {
    return result;
  }
  const double turn = before.end_left.Crossed(after.start_left);
  if (turn * moved < 0.0) {
    result.mitre = true;
    return result;
  }
  GeomAPI_ExtremaCurveCurve crossing(moved_curve(before, moved), moved_curve(after, moved),
                                     0.5 * (before.first + before.last), before.last, after.first,
                                     0.5 * (after.first + after.last));
  if (crossing.NbExtrema() == 0 || crossing.LowerDistance() > 1.0e-6 * m_scale) {
    refuse(kFolds, names(joint) + " no longer meet moved by " + number(std::abs(moved)) + " mm", joint.base);
  }
  double u = 0.0;
  double v = 0.0;
  crossing.LowerDistanceParameters(u, v);
  gp_Pnt p;
  gp_Pnt q;
  crossing.NearestPoints(p, q);
  result.at = m_level.flat((p.XYZ() + q.XYZ()) / 2.0 - joint.base.XYZ());
  result.before_ends = u;
  result.after_starts = v;
  return result;
}

Place Leaning::place(const Joint& joint, double moved) const {
  switch (joint.corner) {
  case Corner::Exact:
    return exact_corner(joint, moved);
  case Corner::Ruled:
    return ruled_corner(joint, moved);
  case Corner::End:
  case Corner::Smooth:
    break;
  }
  Place result;
  result.rate = joint.before >= 0 ? wall(joint.before).end_left : wall(joint.after).start_left;
  result.at = result.rate * moved;
  return result;
}

// The curve moved to its left at its own parameters (OCCT's offset curve,
// which moves to the right for a positive offset).
occ::handle<Geom_Curve> Leaning::moved_curve(const Wall& w, double moved) const {
  if (moved == 0.0) {
    return w.curve;
  }
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<Geom_Curve> trimmed = new Geom_TrimmedCurve(w.curve, w.first, w.last);
    return new Geom_OffsetCurve(trimmed, -moved, m_level.view);
  } catch (const Standard_Failure&) {
    refuse(kNotBuilt, "the curve " + w.name + " has a kink and cannot be offset", w.start);
  }
}

// Throws where the curve, seen along the way up, bends to the side it moves
// to more tightly than it moves: the wall would fold there.
void Leaning::require_unfolded(const Wall& w, double from, double to, double moved) const {
  if (w.kind != Kind::Free) {
    return;
  }
  const occ::handle<Geom_BSplineCurve> spline = occ::down_cast<Geom_BSplineCurve>(w.curve);
  const int samples = std::max(512, spline.IsNull() ? 0 : 32 * spline->NbKnots());
  double tightest = 0.0; // the most the moved curve shortens, of itself
  double radius = 0.0;
  gp_Pnt where = w.start;
  for (int i = 0; i <= samples; ++i) {
    const double u = from + (to - from) * i / samples;
    gp_Pnt at;
    gp_Vec d1;
    gp_Vec d2;
    w.curve->D2(u, at, d1, d2);
    const double speed = d1.Magnitude();
    if (!(speed > gp::Resolution())) {
      continue;
    }
    const gp_XY f1 = m_level.flat(d1.XYZ());
    const double level_speed = f1.Modulus();
    if (!(level_speed > 1.0e-6 * speed)) {
      refuse(kNoSide, "the curve " + w.name + " runs along the direction", at);
    }
    const double bend = f1.Crossed(m_level.flat(d2.XYZ())) / (level_speed * level_speed * level_speed);
    if (moved * bend > tightest) {
      tightest = moved * bend;
      radius = 1.0 / std::abs(bend);
      where = at;
    }
  }
  if (!(tightest < 1.0 - 1.0e-6)) {
    refuse(kFolds, "the curve " + w.name + " bends with a radius of " + number(radius) + " mm and moves " +
                       number(std::abs(moved)) + " mm to that side",
           where);
  }
}

// Where an arc's angles start: against its middle, so that no end of its
// walls lies at the seam of their cone, and at its start for a whole circle.
gp_Dir Leaning::arc_x(const Wall& w) const {
  return w.full ? gp_Dir(gp_Vec(w.centre, w.start))
                : gp_Dir(gp_Vec(w.curve->Value(0.5 * (w.first + w.last)), w.centre));
}

// The angle of a point by the start or the end of the arc's wall, the way
// the arc runs, within half a turn of the arc's own.
double Leaning::arc_angle(const Wall& w, const gp_Pnt& point, bool end) const {
  const double span = w.last - w.first;
  const double own = w.full ? (end ? 2.0 * kPi : 0.0) : kPi + (end ? 0.5 : -0.5) * span;
  if (w.full) {
    return own;
  }
  const gp_XY from = m_level.flat((end ? w.end : w.start).XYZ() - w.centre.XYZ());
  const gp_XY to = m_level.flat(point.XYZ() - w.centre.XYZ());
  return own + w.sense * std::atan2(from.Crossed(to), from.Dot(to));
}

Section Leaning::section(double height, double moved) const {
  Section result;
  result.height = height;
  result.moved = moved;
  for (const Joint& joint : m_joints) {
    result.places.push_back(place(joint, moved));
    result.points.push_back(placed(joint, result.places.back().at, height));
  }
  const gp_Vec rise = gp_Vec(m_level.up) * height;
  for (std::size_t i = 0; i < m_walls.size(); ++i) {
    const Wall& w = m_walls[i];
    const std::size_t j = next(i);
    const gp_Pnt& from = result.points[i];
    const gp_Pnt& to = result.points[j];
    std::array<double, 2> angles{0.0, 0.0};
    Run run;
    switch (w.kind) {
    case Kind::Line: {
      if (!(gp_Vec(from, to).Dot(w.start_tangent) > 1.0e-6)) {
        refuse(kFolds, "the line " + w.name + " shrinks to nothing moved by " + number(std::abs(moved)) + " mm",
               w.curve->Value(0.5 * (w.first + w.last)));
      }
      run = straight_run(from, to);
      break;
    }
    case Kind::Arc: {
      const double radius = track(w, m_joints[i], moved).radius;
      angles = {arc_angle(w, from, false), arc_angle(w, to, true)};
      const double sweep = angles[1] - angles[0];
      if (!(sweep * radius > 1.0e-6) || (!w.full && sweep > 2.0 * kPi - 1.0e-6)) {
        refuse(kFolds, "the arc " + w.name + " has no wall left moved by " + number(std::abs(moved)) + " mm",
               w.curve->Value(0.5 * (w.first + w.last)));
      }
      const gp_Dir axis = w.sense > 0.0 ? m_level.view : m_level.view.Reversed();
      run = {new Geom_Circle(gp_Ax2(w.centre.Translated(rise), axis, arc_x(w)), radius), angles[0], angles[1]};
      break;
    }
    case Kind::Free: {
      const double first = result.places[i].after_starts.value_or(w.first);
      const double last = result.places[j].before_ends.value_or(w.last);
      if (!(last - first > 1.0e-9 * (w.last - w.first))) {
        refuse(kFolds, "the curve " + w.name + " shrinks to nothing moved by " + number(std::abs(moved)) + " mm",
               w.start);
      }
      require_unfolded(w, first, last, moved);
      occ::handle<Geom_BSplineCurve> spline = spline_over(moved_curve(w, moved), first, last);
      if (spline.IsNull()) {
        refuse(kNotBuilt, "the curve " + w.name + " could not be offset", w.start);
      }
      // On along its end tangents to the mitres (still in the curve's own
      // height), taking a small part of the parameter.
      const double span = 0.01 * (last - first);
      const gp_Pnt start = spline->StartPoint();
      const gp_Pnt end = spline->EndPoint();
      GeomConvert_CompCurveToBSplineCurve joined(spline);
      const gp_Pnt start_mitre = placed(m_joints[i], result.places[i].at, 0.0);
      const gp_Pnt end_mitre = placed(m_joints[j], result.places[j].at, 0.0);
      bool made = true;
      if (result.places[i].mitre && start_mitre.Distance(start) > Precision::Confusion()) {
        made = joined.Add(straight_piece(start_mitre, start, span), 1.0e-6 * m_scale, false, false);
      }
      if (made && result.places[j].mitre && end_mitre.Distance(end) > Precision::Confusion()) {
        made = joined.Add(straight_piece(end, end_mitre, span), 1.0e-6 * m_scale, true, false);
      }
      if (!made) {
        refuse(kNotBuilt, "the curve " + w.name + " could not be run on to its corner", w.start);
      }
      spline = occ::down_cast<Geom_BSplineCurve>(joined.BSplineCurve()->Translated(rise));
      NCollection_Array1<double> knots(spline->Knots());
      BSplCLib::Reparametrize(0.0, 1.0, knots);
      spline->SetKnots(knots);
      run = {spline, 0.0, 1.0};
      break;
    }
    }
    result.runs.push_back(run);
    result.angles.push_back(angles);
  }
  return result;
}

// Throws where the moved curves cross each other though the curves
// themselves do not. (Curves that leave one level are not compared.)
void Leaning::require_apart(const Section& moved, const Section& base) const {
  struct Piece {
    gp_XY a;
    gp_XY b;
    std::size_t index;
    std::size_t wall;
    double low() const { return std::min(a.X(), b.X()); }
    double high() const { return std::max(a.X(), b.X()); }
  };
  std::size_t count = 0;
  const auto crossing = [&](const Section& section) -> std::optional<std::pair<Piece, Piece>> {
    std::vector<Piece> pieces;
    for (std::size_t i = 0; i < section.runs.size(); ++i) {
      const Run& run = section.runs[i];
      const Kind kind = m_walls[i].kind;
      const int steps = kind == Kind::Line ? 1 : kind == Kind::Arc ? 48 : 128;
      gp_Pnt previous = run.start();
      for (int k = 1; k <= steps; ++k) {
        const gp_Pnt point = run.curve->Value(run.first + (run.last - run.first) * k / steps);
        if (std::abs(gp_Vec(previous, point).Dot(gp_Vec(m_level.view))) > 1.0e-7 * m_scale) {
          return std::nullopt;
        }
        pieces.push_back({m_level.flat(previous.XYZ()), m_level.flat(point.XYZ()), pieces.size(), i});
        previous = point;
      }
    }
    count = pieces.size();
    std::sort(pieces.begin(), pieces.end(), [](const Piece& p, const Piece& q) {
      return p.low() != q.low() ? p.low() < q.low() : p.index < q.index;
    });
    const double least = 1.0e-10 * m_scale * m_scale;
    const auto parted = [least](const gp_XY& a, const gp_XY& b, const gp_XY& p, const gp_XY& q) {
      const double one = (b - a).Crossed(p - a);
      const double two = (b - a).Crossed(q - a);
      return (one > least && two < -least) || (one < -least && two > least);
    };
    for (std::size_t i = 0; i < pieces.size(); ++i) {
      for (std::size_t j = i + 1; j < pieces.size() && pieces[j].low() <= pieces[i].high(); ++j) {
        const Piece& p = pieces[i];
        const Piece& q = pieces[j];
        const std::size_t apart = p.index > q.index ? p.index - q.index : q.index - p.index;
        if (apart <= 1 || (m_closed && apart + 1 == count)) {
          continue;
        }
        if (parted(p.a, p.b, q.a, q.b) && parted(q.a, q.b, p.a, p.b)) {
          return std::make_pair(p, q);
        }
      }
    }
    return std::nullopt;
  };
  const std::optional<std::pair<Piece, Piece>> found = crossing(moved);
  if (found && !crossing(base)) {
    const Wall& w = m_walls[found->first.wall];
    refuse(kCrosses, "the walls of " + w.name + " and " + m_walls[found->second.wall].name,
           w.curve->Value(0.5 * (w.first + w.last)));
  }
}

// The edge between two walls from one height to the next. Lines' and arcs'
// surfaces that lean alike cross in a conic (their equations' squares of the
// distance moved cancel out): the rational quadratic through its ends, its
// tangents there (the way the corner moves) and its point at half the
// height.
Run Leaning::side(std::size_t index, const Section& low, const Section& high, double slope) const {
  const Joint& joint = m_joints[index];
  const gp_Pnt& from = low.points[index];
  const gp_Pnt& to = high.points[index];
  if (joint.corner != Corner::Exact || slope == 0.0) {
    return straight_run(from, to);
  }
  const Place half = place(joint, 0.5 * (low.moved + high.moved));
  const gp_Pnt middle = placed(joint, half.at, 0.5 * (low.height + high.height));
  if (middle.Distance(gp_Pnt((from.XYZ() + to.XYZ()) / 2.0)) < 1.0e-8) {
    return straight_run(from, to);
  }
  const gp_Vec a = gp_Vec(m_level.up) + m_level.space(low.places[index].rate) * slope;
  const gp_Vec b = gp_Vec(m_level.up) + m_level.space(high.places[index].rate) * slope;
  const gp_Vec across = a.Crossed(b);
  const double square = across.SquareMagnitude();
  if (square > 0.0) {
    const gp_Pnt pole = from.Translated(a * (gp_Vec(from, to).Crossed(b).Dot(across) / square));
    // The middle point as a mean of the three poles.
    const gp_Vec e0(pole, from);
    const gp_Vec e1(pole, to);
    const gp_Vec r(pole, middle);
    const double aa = e0.Dot(e0);
    const double ab = e0.Dot(e1);
    const double bb = e1.Dot(e1);
    const double area = aa * bb - ab * ab;
    if (area > 0.0) {
      const double alpha = (r.Dot(e0) * bb - r.Dot(e1) * ab) / area;
      const double gamma = (r.Dot(e1) * aa - r.Dot(e0) * ab) / area;
      const double beta = 1.0 - alpha - gamma;
      if (alpha > 0.0 && gamma > 0.0 && beta > 0.0) {
        NCollection_Array1<gp_Pnt> poles(1, 3);
        poles.SetValue(1, from);
        poles.SetValue(2, pole);
        poles.SetValue(3, to);
        NCollection_Array1<double> weights(1, 3);
        weights.SetValue(1, 1.0);
        weights.SetValue(2, beta / (2.0 * std::sqrt(alpha * gamma)));
        weights.SetValue(3, 1.0);
        return {new Geom_BezierCurve(poles, weights), 0.0, 1.0};
      }
    }
  }
  refuse(kNotBuilt, names(joint) + ": the edge between their walls", joint.base);
}

// Whether the faces of an untapered extrusion look against the curve's
// tangent crossed with the way up, asked of the extrusion of a line.
bool Leaning::looks_against() const {
  const Wall& w = m_walls.front();
  BRepPrimAPI_MakePrism prism(BRepBuilderAPI_MakeEdge(w.start, w.start.Translated(w.start_tangent)).Edge(),
                              gp_Vec(m_level.up));
  const TopExp_Explorer faces(prism.Shape(), TopAbs_FACE);
  if (!faces.More()) {
    throw std::runtime_error(kNotBuilt);
  }
  const TopoDS_Face face = TopoDS::Face(faces.Current());
  const BRepAdaptor_Surface surface(face);
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(0.5 * (surface.FirstUParameter() + surface.LastUParameter()),
             0.5 * (surface.FirstVParameter() + surface.LastVParameter()), at, du, dv);
  const double along = du.Crossed(dv).Dot(w.start_tangent.Crossed(gp_Vec(m_level.up)));
  return (along < 0.0) != (face.Orientation() == TopAbs_REVERSED);
}

// An edge with the vertices at its ends and the most it lies off its places.
struct SharedEdge {
  TopoDS_Edge edge;
  Run run;
  std::array<std::size_t, 2> vertices{0, 0};
  double off = 0.0;
};

// How far the edge lies from its curve on the surface.
double off_surface(const Run& run, const occ::handle<Geom2d_Curve>& on, const occ::handle<Geom_Surface>& surface) {
  constexpr int kSteps = 48;
  double worst = 0.0;
  for (int i = 0; i <= kSteps; ++i) {
    const double t = run.first + (run.last - run.first) * i / kSteps;
    const gp_Pnt2d uv = on->Value(t);
    worst = std::max(worst, run.curve->Value(t).Distance(surface->Value(uv.X(), uv.Y())));
  }
  return worst;
}

ShapePtr Leaning::build(const std::string& feature) {
  // The heights the walls start, bend and end at.
  std::vector<Section> sections;
  for (std::size_t s = 0; s < m_spans.size(); ++s) {
    const LeaningSpan& span = m_spans[s];
    if (s == 0) {
      sections.push_back(section(span.from, span.from * span.slope));
    }
    sections.push_back(section(span.to, span.to * span.slope));
  }
  const Section base = section(0.0, 0.0);
  for (const Section& one : sections) {
    if (one.moved != 0.0) {
      require_apart(one, base);
    }
  }

  BRep_Builder builder;
  const std::size_t joints = m_joints.size();
  const std::size_t count = m_walls.size();
  std::vector<gp_Pnt> points;
  std::vector<SharedEdge> edges;
  const auto vertex_at = [joints](std::size_t section, std::size_t joint) { return section * joints + joint; };
  for (const Section& one : sections) {
    points.insert(points.end(), one.points.begin(), one.points.end());
  }
  // First the curves at each height, then the sides of each span.
  const auto along_at = [count](std::size_t section, std::size_t wall) { return section * count + wall; };
  for (std::size_t s = 0; s < sections.size(); ++s) {
    for (std::size_t i = 0; i < count; ++i) {
      edges.push_back({TopoDS_Edge(), sections[s].runs[i], {vertex_at(s, i), vertex_at(s, next(i))}, 0.0});
    }
  }
  const std::size_t sides = edges.size();
  const auto side_at = [sides, joints](std::size_t span, std::size_t joint) { return sides + span * joints + joint; };
  for (std::size_t s = 0; s < m_spans.size(); ++s) {
    for (std::size_t j = 0; j < joints; ++j) {
      edges.push_back({TopoDS_Edge(), side(j, sections[s], sections[s + 1], m_spans[s].slope),
                       {vertex_at(s, j), vertex_at(s + 1, j)}, 0.0});
    }
  }
  std::vector<double> vertex_off(points.size(), 0.0);
  for (SharedEdge& edge : edges) {
    const double start = edge.run.start().Distance(points[edge.vertices[0]]);
    const double end = edge.run.end().Distance(points[edge.vertices[1]]);
    if (!(std::max(start, end) < kGap)) {
      refuse(kNotBuilt, "an edge ends " + number(std::max(start, end)) + " mm off its corner", points[edge.vertices[0]]);
    }
    vertex_off[edge.vertices[0]] = std::max(vertex_off[edge.vertices[0]], start);
    vertex_off[edge.vertices[1]] = std::max(vertex_off[edge.vertices[1]], end);
  }
  std::vector<TopoDS_Vertex> vertices(points.size());
  for (std::size_t v = 0; v < points.size(); ++v) {
    builder.MakeVertex(vertices[v], points[v], Precision::Confusion() + 1.05 * vertex_off[v]);
  }
  for (SharedEdge& edge : edges) {
    builder.MakeEdge(edge.edge, edge.run.curve, Precision::Confusion());
    builder.Add(edge.edge, vertices[edge.vertices[0]].Oriented(TopAbs_FORWARD));
    builder.Add(edge.edge, vertices[edge.vertices[1]].Oriented(TopAbs_REVERSED));
    builder.Range(edge.edge, edge.run.first, edge.run.last);
  }

  const bool against = looks_against();
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  std::vector<std::pair<TopoDS_Face, std::string>> named;
  for (std::size_t s = 0; s < m_spans.size(); ++s) {
    const Section& low = sections[s];
    const Section& high = sections[s + 1];
    const double rise = high.height - low.height;
    for (std::size_t i = 0; i < count; ++i) {
      const Wall& w = m_walls[i];
      const std::size_t j = next(i);
      // The wall's boundary: along the lower curve, up at its end, back
      // along the upper curve and down at its start.
      const std::array<std::size_t, 4> loop{along_at(s, i), side_at(s, j), along_at(s + 1, i), side_at(s, i)};
      std::array<occ::handle<Geom2d_Curve>, 4> on;
      occ::handle<Geom_Surface> surface;
      // Whether the surface looks against the curve's tangent crossed with
      // the way up: its loop then runs the other way round.
      bool turned = false;
      const auto straight = [&](std::size_t k, const gp_Pnt2d& a, const gp_Pnt2d& b) {
        const Run& run = edges[loop[k]].run;
        on[k] = straight_on(a, b, run.first, run.last);
      };
      switch (w.kind) {
      case Kind::Line: {
        const gp_Vec along(low.points[i], low.points[j]);
        const gp_Vec lean = gp_Vec(m_level.up) + m_level.space(w.start_left) * m_spans[s].slope;
        surface = new Geom_Plane(gp_Ax3(low.points[i], gp_Dir(along.Crossed(lean)), gp_Dir(along)));
        break; // (OCCT works out an edge's curve on a plane.)
      }
      case Kind::Arc: {
        const gp_Dir axis = w.sense > 0.0 ? m_level.view : m_level.view.Reversed();
        const double up = axis.Dot(m_level.up) > 0.0 ? 1.0 : -1.0;
        turned = up < 0.0;
        const gp_Ax3 place(w.centre.Translated(gp_Vec(m_level.up) * low.height), axis, arc_x(w));
        const double radius = w.radius - w.sense * low.moved;
        const double angle = std::atan(-up * w.sense * m_spans[s].slope);
        if (std::abs(angle) < 1.0e-12) {
          surface = new Geom_CylindricalSurface(place, radius);
        } else {
          surface = new Geom_ConicalSurface(place, angle, radius);
        }
        const double length = 1.0 / std::cos(angle); // along the wall for a height of one
        const double top = up * rise * length;
        straight(0, gp_Pnt2d(low.angles[i][0], 0.0), gp_Pnt2d(low.angles[i][1], 0.0));
        straight(2, gp_Pnt2d(high.angles[i][0], top), gp_Pnt2d(high.angles[i][1], top));
        for (const std::size_t k : {std::size_t{1}, std::size_t{3}}) {
          const Run& run = edges[loop[k]].run;
          const std::size_t end = k == 1 ? 1 : 0;
          if (occ::down_cast<Geom_BezierCurve>(run.curve).IsNull()) {
            straight(k, gp_Pnt2d(low.angles[i][end], 0.0), gp_Pnt2d(high.angles[i][end], top));
            continue;
          }
          // A conic: its points' angles and heights, fitted ever closer.
          for (int steps = 32; steps <= 512; steps *= 2) {
            occ::handle<NCollection_HArray1<gp_Pnt2d>> uv = new NCollection_HArray1<gp_Pnt2d>(1, steps + 1);
            occ::handle<NCollection_HArray1<double>> params = new NCollection_HArray1<double>(1, steps + 1);
            for (int n = 0; n <= steps; ++n) {
              const double t = static_cast<double>(n) / steps;
              const gp_Pnt point = run.curve->Value(t);
              const double height = gp_Vec(low.points[i], point).Dot(gp_Vec(m_level.up));
              uv->SetValue(n + 1, gp_Pnt2d(arc_angle(w, point, k == 1), up * height * length));
              params->SetValue(n + 1, t);
            }
            Geom2dAPI_Interpolate fit(uv, params, false, 1.0e-12);
            fit.Perform();
            if (!fit.IsDone()) {
              refuse(kNotBuilt, "the edge beside " + w.name + " on its wall", low.points[i]);
            }
            on[k] = fit.Curve();
            if (off_surface(run, on[k], surface) < 1.0e-8) {
              break;
            }
          }
        }
        break;
      }
      case Kind::Free: {
        GeomFill_Generator ruled;
        ruled.AddCurve(low.runs[i].curve);
        ruled.AddCurve(high.runs[i].curve);
        ruled.Perform(Precision::PConfusion());
        surface = ruled.Surface();
        straight(0, gp_Pnt2d(0.0, 0.0), gp_Pnt2d(1.0, 0.0));
        straight(1, gp_Pnt2d(1.0, 0.0), gp_Pnt2d(1.0, 1.0));
        straight(2, gp_Pnt2d(0.0, 1.0), gp_Pnt2d(1.0, 1.0));
        straight(3, gp_Pnt2d(0.0, 0.0), gp_Pnt2d(0.0, 1.0));
        break;
      }
      }
      TopoDS_Face face;
      builder.MakeFace(face, surface, Precision::Confusion());
      TopoDS_Wire wire;
      builder.MakeWire(wire);
      const bool seam = loop[1] == loop[3];
      for (std::size_t k = 0; k < 4; ++k) {
        SharedEdge& edge = edges[loop[k]];
        if (!on[k].IsNull()) {
          const double off = off_surface(edge.run, on[k], surface);
          if (!(off < kGap)) {
            refuse(kNotBuilt, "an edge of the wall of " + w.name + " lies " + number(off) + " mm off it",
                   edge.run.start());
          }
          edge.off = std::max(edge.off, off);
          if (!seam || k % 2 == 0) {
            builder.UpdateEdge(edge.edge, on[k], face, Precision::Confusion());
            builder.Range(edge.edge, face, edge.run.first, edge.run.last);
          } else if (k == 1) {
            // The seam's curve where the loop runs it forward first.
            builder.UpdateEdge(edge.edge, turned ? on[3] : on[1], turned ? on[1] : on[3], face,
                               Precision::Confusion());
            builder.Range(edge.edge, face, edge.run.first, edge.run.last);
          }
        }
        const bool forward = (k < 2) != turned;
        builder.Add(wire, edge.edge.Oriented(forward ? TopAbs_FORWARD : TopAbs_REVERSED));
      }
      wire.Closed(true);
      builder.Add(face, wire);
      if (turned != against) {
        face.Reverse();
      }
      builder.Add(shell, face);
      named.emplace_back(face, face_name(feature, "side", w.name));
    }
  }
  for (SharedEdge& edge : edges) {
    if (edge.off > 0.5 * Precision::Confusion()) {
      const double tolerance = Precision::Confusion() + 1.05 * edge.off;
      builder.UpdateEdge(edge.edge, tolerance);
      for (const std::size_t v : edge.vertices) {
        builder.UpdateVertex(vertices[v], tolerance);
      }
    }
    builder.SameRange(edge.edge, true);
    builder.SameParameter(edge.edge, true);
  }
  BRepLib::EncodeRegularity(shell, 1.0e-6);
  require_valid(shell, "surface extrusion");
  FaceNamer namer(shell);
  for (const auto& [face, name] : named) {
    namer.add(face, name);
  }
  namer.finish();
  return namer.shape();
}

} // namespace

ShapePtr leaning_walls(const std::string& feature, const Path& chain, const gp_Vec& shift, const gp_Dir& view,
                       bool against, const std::vector<LeaningSpan>& spans) {
  return Leaning(chain, shift, view, against, spans).build(feature);
}

} // namespace mitcad::geometry::detail
