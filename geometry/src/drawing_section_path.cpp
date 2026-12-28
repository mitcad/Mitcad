// SPDX-License-Identifier: MIT
#include "drawing_section_path.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <optional>
#include <stdexcept>
#include <utility>
#include <vector>

#include <BRep_Builder.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

namespace mitcad::geometry::section_path {
namespace {

// How far past a shape an open leg's stretch runs, mm.
constexpr double kBeyond = 1.0;

// How near a line must lie to a transition's line in the view to be its,
// and how far to each side of its middle the cut faces are looked for, mm.
constexpr double kOnTransition = 1e-3;
constexpr double kBeside = 1e-2;

analysis::Vec3 vec(const gp_XYZ& v) { return {v.X(), v.Y(), v.Z()}; }

analysis::Plane plane(const gp_Pnt& origin, const gp_Dir& normal) {
  analysis::Plane p;
  p.origin = vec(origin.XYZ());
  p.normal = vec(normal.XYZ());
  return p;
}

bool has_faces(const TopoDS_Shape& shape) { return !shape.IsNull() && TopExp_Explorer(shape, TopAbs_FACE).More(); }

// The least and the greatest distance of the shape's box from `origin`
// along `along`.
std::pair<double, double> reach(const TopoDS_Shape& shape, const gp_Pnt& origin, const gp_Dir& along) {
  const analysis::PlaneReach r = analysis::plane_reach(analysis::bounds(shape), plane(origin, along));
  return {r.min, r.max};
}

// The plane `depth` behind `p`, its normal the other way: clipping by it
// takes what lies beyond a section's depth (mitcad#6983).
analysis::Plane behind(const analysis::Plane& p, double depth) {
  analysis::Plane far;
  far.origin = {p.origin.x - p.normal.x * depth, p.origin.y - p.normal.y * depth, p.origin.z - p.normal.z * depth};
  far.normal = {-p.normal.x, -p.normal.y, -p.normal.z};
  return far;
}

analysis::Strip strip_of(const gp_Dir& along, double from, double to) {
  analysis::Strip strip;
  strip.along = vec(along.XYZ());
  strip.from = from;
  strip.to = to;
  return strip;
}

// What a leg of plane `p` leaves of `shape`, within `from` to `to` along
// `along` (measured from the plane's origin) when `limited`, else of the
// whole plane, and no more than `depth` behind it with one; its cut faces
// into `cut` with `faces`. Without `keep` only the cut faces: a null shape.
TopoDS_Shape leg_cut(const TopoDS_Shape& shape, const analysis::Plane& p, const gp_Dir& along, double from, double to,
                     bool limited, const std::optional<double>& depth, bool faces, bool keep, analysis::Section* cut) {
  if (limited && !(to > from)) {
    return keep ? shape : TopoDS_Shape();
  }
  const analysis::Strip strip = strip_of(along, from, to);
  if (faces) {
    *cut = limited ? analysis::section_within(shape, p, strip) : analysis::section(shape, p);
  }
  if (!keep) {
    return TopoDS_Shape();
  }
  TopoDS_Shape left = limited ? analysis::clip_within(shape, p, strip) : analysis::clip(shape, p);
  if (depth && has_faces(left)) {
    const analysis::Plane far = behind(p, *depth);
    left = limited ? analysis::clip_within(left, far, strip) : analysis::clip(left, far);
  }
  return left;
}

// A leg's stretch across a shape that reaches from `low` to `high` along
// the line: an open end runs on across the shape. None when the leg does
// not reach it.
std::optional<std::pair<double, double>> stretch(const DrawingSectionPath::Leg& leg, double low, double high) {
  const double from = std::isfinite(leg.from) ? leg.from : std::min(low, leg.to) - kBeyond;
  const double to = std::isfinite(leg.to) ? leg.to : std::max(high, leg.from) + kBeyond;
  if (!(to > from) || to <= low || from >= high) {
    return std::nullopt;
  }
  return std::pair{from, to};
}

// The plane of an offset section's leg.
analysis::Plane leg_plane(const DrawingSection& section, const DrawingSectionPath::Leg& leg) {
  return plane(section.origin.Translated(gp_Vec(section.normal) * leg.depth), section.normal);
}

PathCut offset_cut(const TopoDS_Shape& shape, const DrawingSection& section, const DrawingSectionPath& path,
                   const std::optional<double>& depth, bool faces, bool keep) {
  PathCut out;
  out.kept = shape;
  if (!has_faces(shape)) {
    return out;
  }
  const auto [low, high] = reach(shape, section.origin, path.along);
  for (const DrawingSectionPath::Leg& leg : path.legs) {
    const auto run = stretch(leg, low, high);
    if (!run) {
      continue; // the leg does not reach the shape
    }
    const auto [from, to] = *run;
    const analysis::Plane at = leg_plane(section, leg);
    // The legs' stretches follow one another: each takes what lies in
    // front of its own plane within its own stretch, its cut faces those
    // of the shape as it was.
    if (keep) {
      out.kept = leg_cut(out.kept, at, path.along, from, to, true, depth, false, true, nullptr);
    }
    if (faces) {
      out.cuts.push_back(analysis::section_within(shape, at, strip_of(path.along, from, to)));
    }
    if (keep && !has_faces(out.kept)) {
      break; // nothing left to cut
    }
  }
  return out;
}

// An aligned section's legs in the plane they are drawn in (mitcad#6983),
// u along the first leg and v square to it (axis x u), from the first
// leg's start: which leg shows what is told there.
using Polygon = std::vector<std::array<double, 2>>;

// The points where a u + b v + c is not negative.
struct Side {
  double a = 0.0;
  double b = 0.0;
  double c = 0.0;

  double at(const std::array<double, 2>& p) const { return a * p[0] + b * p[1] + c; }
  Side flipped() const { return {-a, -b, -c}; }
  Side plus(const Side& o) const { return {a + o.a, b + o.b, c + o.c}; }
};

// Smaller areas are no part of a shape, mm^2.
constexpr double kNoArea = 1e-6;

double area(const Polygon& polygon) {
  double twice = 0.0;
  for (std::size_t i = 0; i < polygon.size(); ++i) {
    const auto& p = polygon[i];
    const auto& q = polygon[(i + 1) % polygon.size()];
    twice += p[0] * q[1] - q[0] * p[1];
  }
  return std::abs(twice) / 2.0;
}

// A convex polygon's part on a side; empty when it has no area there.
Polygon part_on(const Polygon& polygon, const Side& side) {
  Polygon out;
  const std::size_t n = polygon.size();
  for (std::size_t i = 0; i < n; ++i) {
    const auto& p = polygon[i];
    const auto& q = polygon[(i + 1) % n];
    const double at_p = side.at(p);
    const double at_q = side.at(q);
    if (at_p >= 0.0) {
      out.push_back(p);
    }
    if ((at_p > 0.0 && at_q < 0.0) || (at_p < 0.0 && at_q > 0.0)) {
      const double t = at_p / (at_p - at_q);
      out.push_back({p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t});
    }
  }
  // Corners told twice (a side through a corner) are one.
  Polygon distinct;
  for (const auto& p : out) {
    if (distinct.empty() || std::hypot(p[0] - distinct.back()[0], p[1] - distinct.back()[1]) > 1e-9) {
      distinct.push_back(p);
    }
  }
  while (distinct.size() > 1 &&
         std::hypot(distinct.front()[0] - distinct.back()[0], distinct.front()[1] - distinct.back()[1]) <= 1e-9) {
    distinct.pop_back();
  }
  return distinct.size() >= 3 && area(distinct) > kNoArea ? distinct : Polygon();
}

Polygon part_on(Polygon polygon, const std::vector<Side>& sides) {
  for (const Side& side : sides) {
    if (polygon.empty()) {
      break;
    }
    polygon = part_on(polygon, side);
  }
  return polygon;
}

// A convex polygon without its part on all of `sides`, in convex pieces.
void take_away(const Polygon& polygon, const std::vector<Side>& sides, std::vector<Polygon>& out) {
  Polygon rest = polygon;
  for (const Side& side : sides) {
    if (rest.empty()) {
      return;
    }
    const Polygon outside = part_on(rest, side.flipped());
    if (!outside.empty()) {
      out.push_back(outside);
    }
    rest = part_on(rest, side);
  }
}

class AlignedLegs {
public:
  explicit AlignedLegs(const DrawingSectionPath& path)
      : m_path(path), m_origin(path.aligned.front().start), m_u(path.aligned.front().along),
        m_v(gp_Vec(path.axis).Crossed(gp_Vec(m_u))) {}

  std::size_t count() const { return m_path.aligned.size(); }

  // The direction of the plane at the bend after leg `k`, towards the
  // later leg.
  gp_Dir bend(std::size_t k) const {
    const gp_Vec between = gp_Vec(m_path.aligned[k].along) + gp_Vec(m_path.aligned[k + 1].along);
    if (between.Magnitude() < 1e-9) {
      throw std::invalid_argument("an angled section's legs must not run back on each other");
    }
    return gp_Dir(between);
  }

  // Between the planes at leg `k`'s bends.
  std::vector<Side> between_bends(std::size_t k) const {
    std::vector<Side> out;
    if (k > 0) {
      out.push_back(side(m_path.aligned[k].start, bend(k - 1)));
    }
    if (k + 1 < count()) {
      out.push_back(side(m_path.aligned[k + 1].start, bend(k)).flipped());
    }
    return out;
  }

  // In front of leg `k`'s plane.
  Side ahead(std::size_t k) const { return side(m_path.aligned[k].start, m_path.aligned[k].normal); }

  // Within leg `k`'s stretch: its ends that are the line's own.
  std::vector<Side> within_line(std::size_t k) const {
    const DrawingSectionPath::AlignedLeg& leg = m_path.aligned[k];
    std::vector<Side> out;
    if (k == 0 && std::isfinite(leg.from)) {
      Side s = side(leg.start, leg.along);
      s.c -= leg.from;
      out.push_back(s);
    }
    if (k + 1 == count() && std::isfinite(leg.to)) {
      Side s = side(leg.start, leg.along).flipped();
      s.c += leg.to;
      out.push_back(s);
    }
    return out;
  }

  // What between leg `k`'s bends is shown by another leg, whose plane is
  // nearer, each piece by its sides: neighbours share nothing, and on one
  // line the first leg shows it. In front of the nearer leg's plane and
  // behind it are pieces of their own.
  std::vector<std::vector<Side>> shown_by_others(std::size_t k) const {
    std::vector<std::vector<Side>> out;
    const Side own = ahead(k);
    for (std::size_t j = 0; j < count(); ++j) {
      if (j + 1 >= k && j <= k + 1) {
        continue;
      }
      const Side other = ahead(j);
      // |other| less than |own|: other^2 - own^2 = less * more below 0.
      const Side less = other.plus(own.flipped());
      const Side more = other.plus(own);
      std::vector<Side> sides = between_bends(j);
      const auto none = [](const Side& s) { return std::hypot(s.a, s.b) < 1e-9 && std::abs(s.c) < 1e-6; };
      if (none(less) || none(more)) {
        if (j < k) {
          out.push_back(sides);
        }
        continue;
      }
      sides.push_back(less.flipped());
      sides.push_back(more);
      out.push_back(sides);
      sides[sides.size() - 2] = less;
      sides[sides.size() - 1] = more.flipped();
      out.push_back(sides);
    }
    return out;
  }

  // The box of a shape in the legs' plane, a little larger.
  Polygon box(const TopoDS_Shape& shape) const {
    const auto [u0, u1] = reach(shape, m_origin, m_u);
    const auto [v0, v1] = reach(shape, m_origin, gp_Dir(m_v));
    return {{u0 - kBeyond, v0 - kBeyond}, {u1 + kBeyond, v0 - kBeyond}, {u1 + kBeyond, v1 + kBeyond},
            {u0 - kBeyond, v1 + kBeyond}};
  }

  // A shape without what lies over a polygon of the legs' plane, all along
  // the axis.
  TopoDS_Shape without(const TopoDS_Shape& shape, const Polygon& polygon) const {
    const double low = reach(shape, m_origin, m_path.axis).first - kBeyond;
    analysis::Region region;
    region.u_axis = vec(m_u.XYZ());
    region.corners = polygon;
    return analysis::clip_in_region(shape, plane(m_origin.Translated(gp_Vec(m_path.axis) * low), m_path.axis), region);
  }

private:
  Side side(const gp_Pnt& at, const gp_Dir& towards) const {
    const gp_Vec n(towards);
    const gp_Vec from(at, m_origin);
    return {n.Dot(gp_Vec(m_u)), n.Dot(m_v), n.Dot(from)};
  }

  const DrawingSectionPath& m_path;
  gp_Pnt m_origin;
  gp_Dir m_u;
  gp_Vec m_v;
};

PathCut aligned_cut(const TopoDS_Shape& shape, const DrawingSection& section, const DrawingSectionPath& path,
                    const std::optional<double>& depth, bool faces, bool keep) {
  PathCut out;
  out.kept = shape;
  if (!has_faces(shape) || path.aligned.empty()) {
    return out;
  }
  const AlignedLegs legs(path);
  BRep_Builder builder;
  TopoDS_Compound kept;
  builder.MakeCompound(kept);
  // What turns a leg about its bends into the first leg's plane: about the
  // bend before it into the line of the leg before, then as that one.
  gp_Trsf turn;
  for (std::size_t k = 0; k < legs.count(); ++k) {
    const DrawingSectionPath::AlignedLeg& leg = path.aligned[k];
    if (k > 0) {
      const gp_Vec own(leg.normal);
      const gp_Vec before(path.aligned[k - 1].normal);
      gp_Trsf about;
      about.SetRotation(gp_Ax1(leg.start, path.axis),
                        std::atan2(own.Crossed(before).Dot(gp_Vec(path.axis)), own.Dot(before)));
      turn.Multiply(about);
    }
    // What the leg shows of the shape: between the planes at its bends
    // (clip takes a plane's normal side away), without what a leg that is
    // no neighbour of it shows.
    TopoDS_Shape part = shape;
    if (k > 0) {
      part = analysis::clip(part, plane(leg.start, legs.bend(k - 1).Reversed()));
    }
    if (k + 1 < legs.count() && has_faces(part)) {
      part = analysis::clip(part, plane(path.aligned[k + 1].start, legs.bend(k)));
    }
    for (const std::vector<Side>& sides : legs.shown_by_others(k)) {
      if (!has_faces(part)) {
        break;
      }
      const Polygon theirs = part_on(part_on(legs.box(part), legs.between_bends(k)), sides);
      if (!theirs.empty()) {
        part = legs.without(part, theirs);
      }
    }
    if (!has_faces(part)) {
      continue;
    }
    // The line's own ends limit the first and the last leg; at a bend the
    // stretch runs on across what the leg shows.
    const bool starts = k == 0 && std::isfinite(leg.from);
    const bool ends = k + 1 == legs.count() && std::isfinite(leg.to);
    const auto [low, high] = reach(part, leg.start, leg.along);
    const double from = starts ? leg.from : std::min(low, leg.to) - kBeyond;
    const double to = ends ? leg.to : std::max(high, leg.from) + kBeyond;
    const gp_Dir& normal = k == 0 ? section.normal : leg.normal;
    analysis::Section cut;
    const TopoDS_Shape left =
        leg_cut(part, plane(leg.start, normal), leg.along, from, to, starts || ends, depth, faces, keep, &cut);
    const TopLoc_Location turned = k == 0 ? TopLoc_Location() : TopLoc_Location(turn);
    if (has_faces(left)) {
      builder.Add(kept, left.Moved(turned));
    }
    if (faces) {
      if (!cut.faces.IsNull()) {
        cut.faces = cut.faces.Moved(turned);
      }
      if (!cut.curves.IsNull()) {
        cut.curves = cut.curves.Moved(turned);
      }
      out.cuts.push_back(cut);
    }
  }
  out.kept = kept;
  return out;
}

// Whether a point of the view lies on one of the cut faces (even-odd over
// each face's loops).
bool on_cut(const std::vector<CutFace>& cuts, const Point2& p) {
  for (const CutFace& face : cuts) {
    bool inside = false;
    for (const std::vector<Point2>& loop : face) {
      const std::size_t n = loop.size();
      for (std::size_t i = 0; i < n; ++i) {
        const Point2& a = loop[i];
        const Point2& b = loop[(i + 1) % n];
        if ((a[1] > p[1]) != (b[1] > p[1])) {
          const double x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
          if (p[0] < x) {
            inside = !inside;
          }
        }
      }
    }
    if (inside) {
      return true;
    }
  }
  return false;
}

} // namespace

PathCut cut(const TopoDS_Shape& shape, const DrawingSection& section, const DrawingSectionPath& path,
            const std::optional<double>& depth, bool faces, bool keep) {
  return path.kind == DrawingSectionPath::Kind::Offset ? offset_cut(shape, section, path, depth, faces, keep)
                                                       : aligned_cut(shape, section, path, depth, faces, keep);
}

TopoDS_Shape within_depth(const TopoDS_Shape& shape, const DrawingSection& section, const DrawingSectionPath& path,
                          double depth) {
  TopoDS_Shape left = shape;
  if (!has_faces(shape)) {
    return left;
  }
  if (path.kind == DrawingSectionPath::Kind::Offset) {
    const auto [low, high] = reach(shape, section.origin, path.along);
    for (const DrawingSectionPath::Leg& leg : path.legs) {
      const auto run = stretch(leg, low, high);
      if (run && has_faces(left)) {
        left = analysis::clip_within(left, behind(leg_plane(section, leg), depth),
                                     strip_of(path.along, run->first, run->second));
      }
    }
    return left;
  }
  if (path.aligned.empty()) {
    return left;
  }
  // Behind each leg's depth, what that leg shows: in the pieces that are
  // left of it without what the others show.
  const AlignedLegs legs(path);
  const Polygon box = legs.box(shape);
  for (std::size_t k = 0; k < legs.count(); ++k) {
    std::vector<Side> sides = legs.between_bends(k);
    for (const Side& s : legs.within_line(k)) {
      sides.push_back(s);
    }
    Side beyond = legs.ahead(k).flipped();
    beyond.c -= depth;
    sides.push_back(beyond);
    std::vector<Polygon> pieces;
    if (Polygon own = part_on(box, sides); !own.empty()) {
      pieces.push_back(std::move(own));
    }
    for (const std::vector<Side>& theirs : legs.shown_by_others(k)) {
      std::vector<Polygon> rest;
      for (const Polygon& piece : pieces) {
        take_away(piece, theirs, rest);
      }
      pieces = std::move(rest);
    }
    for (const Polygon& piece : pieces) {
      if (has_faces(left)) {
        left = legs.without(left, piece);
      }
    }
  }
  return left;
}

void drop_transition_lines(DrawnView& view, const DrawingViewSpec& spec, const std::vector<CutFace>& unhatched) {
  if (!spec.section || !spec.section_path || (view.cuts.empty() && unhatched.empty())) {
    return;
  }
  const DrawingSection& section = *spec.section;
  const DrawingSectionPath& path = *spec.section_path;
  const bool offset = path.kind == DrawingSectionPath::Kind::Offset;
  // The transitions lie across the line: at their distances along it,
  // which in the view is along `across` (the line's direction lies in the
  // view's plane, square to its direction).
  if (!offset && path.aligned.empty()) {
    return;
  }
  const gp_Vec along(offset ? path.along : path.aligned.front().along);
  const gp_Ax2 axes(gp::Origin(), spec.toward_eye, spec.x_axis);
  const Point2 across{along.Dot(gp_Vec(axes.XDirection())), along.Dot(gp_Vec(axes.YDirection()))};
  const double length = std::hypot(across[0], across[1]);
  if (length < 1e-9) {
    return;
  }
  const Point2 u{across[0] / length, across[1] / length};
  std::vector<double> at;
  if (offset) {
    const double base = gp_Vec(section.origin.XYZ()).Dot(along);
    for (std::size_t k = 0; k + 1 < path.legs.size(); ++k) {
      if (std::isfinite(path.legs[k].to)) {
        at.push_back(base + path.legs[k].to);
      }
    }
  } else {
    // Each bend where the legs turned into one line put it.
    double where = gp_Vec(path.aligned.front().start.XYZ()).Dot(along);
    for (std::size_t k = 0; k + 1 < path.aligned.size(); ++k) {
      where += path.aligned[k].to;
      at.push_back(where);
    }
  }
  const auto transition = [&](const DrawnCurve& c) {
    if (!c.visible || c.points.size() < 2 ||
        (c.type != DrawnCurve::Type::Line && c.type != DrawnCurve::Type::Polyline)) {
      return false;
    }
    for (const double where : at) {
      const bool lies = std::all_of(c.points.begin(), c.points.end(), [&](const Point2& p) {
        return std::abs(p[0] * u[0] + p[1] * u[1] - where) <= kOnTransition;
      });
      if (!lies) {
        continue;
      }
      const Point2& a = c.points.front();
      const Point2& b = c.points.back();
      const Point2 middle{(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0};
      const Point2 before{middle[0] - u[0] * kBeside, middle[1] - u[1] * kBeside};
      const Point2 after{middle[0] + u[0] * kBeside, middle[1] + u[1] * kBeside};
      if (on_cut(view.cuts, before) && on_cut(view.cuts, after)) {
        return true;
      }
      // Across a cross-section's faces of a shape it leaves whole
      // (mitcad#4032).
      if (on_cut(unhatched, before) && on_cut(unhatched, after)) {
        return true;
      }
    }
    return false;
  };
  view.curves.erase(std::remove_if(view.curves.begin(), view.curves.end(), transition), view.curves.end());
}

} // namespace mitcad::geometry::section_path
