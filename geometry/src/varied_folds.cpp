// SPDX-License-Identifier: MIT
#include "varied_folds.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <initializer_list>
#include <limits>
#include <optional>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_CurveType.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Ax1.hxx>
#include <gp_Quaternion.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "mitcad/geometry/cancel.hpp"

namespace mitcad::geometry::detail {
namespace {

// Places looked at from one copy to the next for a fold in a bend.
constexpr int kBetween = 4;

// Points taken along a curved edge of a copy.
constexpr int kEdgeSamples = 32;

// How far (mm) a copy must reach past another's plane, and two copies share
// of the line their planes meet in, for the two to meet: less is a touch.
constexpr double kMeets = 1.0e-6;

// A copy whose plane's normal runs along the path by less than this lies
// along the path.
constexpr double kEdgeOn = 1.0e-6;

// (mitcad#8093) The pieces a straight curve's walls are taken in from one copy
// to the next (they are twisted), and how near (mm) open curves lie to a plane
// to lie in it.
constexpr int kLineSteps = 8;
constexpr double kInPlane = 1.0e-5;

// (mitcad#8093) The copies of open curves looked at along a curve of the path;
// fold_in_bend() looks between them too.
constexpr int kCurveCopies = 64;

// (mitcad#8093) Along a path in no plane open curves past the center of a bend
// by less than this share of their reach touch it.
constexpr double kCarriedTouch = 1.0e-4;

// The frame of a copy: the path's, turned about the path as the copy is.
gp_Ax3 turned_frame(const ProfileCopies& copies, std::size_t i) {
  const gp_Ax3& frame = copies.frames[i];
  return frame.Rotated(gp_Ax1(frame.Location(), frame.Direction()), copies.angles[i]);
}

gp_Vec in_frame(const gp_Ax3& frame, const gp_Vec& local) {
  return gp_Vec(frame.XDirection()) * local.X() + gp_Vec(frame.YDirection()) * local.Y() +
         gp_Vec(frame.Direction()) * local.Z();
}

// How copy `i` is turned out of its turned frame.
gp_Quaternion tilt_of(const ProfileCopies& copies, std::size_t i) {
  return copies.tilts.empty() ? gp_Quaternion() : copies.tilts[i];
}

// The turn from one tilt to the next: about `axis` (in the turned frame's
// axes) by the angle returned, the short way.
double turn_between(const gp_Quaternion& from, const gp_Quaternion& to, gp_Vec& axis) {
  double angle = 0.0;
  (to * from.Inverted()).GetVectorAndAngle(axis, angle);
  return angle;
}

// The normal of the copies' planes in their turned frames (before a copy's
// own tilt), along the path; square to the path where it cannot be told (a
// profile along the path).
gp_Vec local_normal(const ProfileCopies& copies) {
  const gp_Ax3 frame = turned_frame(copies, copies.own);
  const gp_Vec n(copies.normal);
  const gp_Vec local(n.Dot(gp_Vec(frame.XDirection())), n.Dot(gp_Vec(frame.YDirection())),
                     n.Dot(gp_Vec(frame.Direction())));
  if (std::abs(local.Z()) < 1.0e-6) {
    return gp_Vec(0.0, 0.0, 1.0);
  }
  return local.Z() > 0.0 ? local : local.Reversed();
}

// Whether the copies' planes are square to the path.
bool square(const gp_Vec& local) { return std::hypot(local.X(), local.Y()) <= 1.0e-9; }

// No point of the copy is farther than this from the path's point.
double bound_of(const ProfileCopies& copies, std::size_t i) {
  return reach_within(copies.edges[i], copies.frames[i].Location());
}

// A place between two copies where a fold is looked for: on curve `edge` of
// the spine, `local` along it, `share` of the way from copy `slab` to the
// next.
struct Place {
  std::size_t slab = 0;
  int edge = 0;
  double local = 0.0;
  double s = 0.0;
  double share = 0.0;
  double curvature = 0.0;
  gp_Vec inward;
};

// The copies of a stretch as points, for how they lie to each other.
class Stretch {
public:
  Stretch(const ProfileCopies& copies, std::size_t first, std::size_t last) : m_copies(copies), m_first(first) {
    const gp_Vec normal = local_normal(copies);
    for (std::size_t i = first; i <= last; ++i) {
      const gp_Ax3 frame = turned_frame(copies, i);
      m_normals.push_back(in_frame(frame, normal).Normalized());
      m_points.push_back(points_of(i));
      Bnd_Box box;
      for (const gp_Pnt& p : m_points.back()) {
        box.Add(p);
      }
      m_boxes.push_back(box);
    }
  }

  std::size_t size() const { return m_points.size(); }

  // The path's point at the copy.
  const gp_Pnt& at(std::size_t i) const { return m_copies.frames[m_first + i].Location(); }

  // How far copy `j` reaches to either side of the plane of copy `i` (back
  // along the path, and on along it).
  std::pair<double, double> across(std::size_t i, std::size_t j) const {
    double low = std::numeric_limits<double>::infinity();
    double high = -std::numeric_limits<double>::infinity();
    for (const gp_Pnt& p : m_points[j]) {
      const double h = gp_Vec(at(i), p).Dot(m_normals[i]);
      low = std::min(low, h);
      high = std::max(high, h);
    }
    return {low, high};
  }

  // Whether the plane of copy `k` parts the copies from `a` to `b` behind it
  // from those from `c` to `d` ahead of it.
  bool parts(std::size_t k, std::size_t a, std::size_t b, std::size_t c, std::size_t d) const {
    for (std::size_t i = a; i <= b; ++i) {
      if (i != k && across(k, i).second > kMeets) {
        return false;
      }
    }
    for (std::size_t i = c; i <= d; ++i) {
      if (i != k && across(k, i).first < -kMeets) {
        return false;
      }
    }
    return true;
  }

  // The room the loft from copy `i` to the next takes: the box of the two,
  // wider by how far the path and the turn bulge out between them.
  Bnd_Box room(std::size_t i) const {
    Bnd_Box box = m_boxes[i];
    box.Add(m_boxes[i + 1]);
    const double from = m_copies.stations[m_first + i];
    const double to = m_copies.stations[m_first + i + 1];
    const gp_Pnt middle((at(i).XYZ() + at(i + 1).XYZ()) / 2.0);
    const double turn = m_copies.angles[m_first + i + 1] - m_copies.angles[m_first + i];
    const double wide = std::sqrt(box.SquareExtent());
    box.Enlarge(2.0 * middle.Distance(m_copies.spine->point((from + to) / 2.0)) + wide * turn * turn / 8.0 + kMeets);
    return box;
  }

  // Whether two copies meet: along the line their planes meet in, the
  // stretches inside the one's outline and inside the other's overlap.
  bool meet(std::size_t i, std::size_t j) const {
    for (const auto& [from, to] : {std::pair{i, j}, std::pair{j, i}}) {
      const auto [low, high] = across(from, to);
      if (!(low < -kMeets && high > kMeets)) {
        return false;
      }
    }
    const gp_Vec line = m_normals[i].Crossed(m_normals[j]);
    if (line.Magnitude() < 1.0e-9) {
      return false;
    }
    const gp_Vec along = line.Normalized();
    const std::vector<double> one = crossed(i, j, along);
    const std::vector<double> other = crossed(j, i, along);
    for (std::size_t a = 0; a + 1 < one.size(); a += 2) {
      for (std::size_t b = 0; b + 1 < other.size(); b += 2) {
        if (std::min(one[a + 1], other[b + 1]) - std::max(one[a], other[b]) > kMeets) {
          return true;
        }
      }
    }
    return false;
  }

private:
  std::vector<gp_Pnt> points_of(std::size_t i) const {
    std::vector<gp_Pnt> points;
    for (const TopoDS_Edge& edge : m_copies.edges[i]) {
      const BRepAdaptor_Curve curve(edge);
      const int steps = curve.GetType() == GeomAbs_Line ? 1 : kEdgeSamples;
      for (int k = 0; k <= steps; ++k) {
        points.push_back(
            curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / steps));
      }
    }
    if (points.empty()) {
      points.push_back(m_copies.frames[i].Location());
    }
    return points;
  }

  // Where the outline of copy `i` crosses the plane of copy `j`, as lengths
  // along the unit vector `along` in both planes, in order: from the first to
  // the second is inside the outline, from the third to the fourth, and so
  // on. None where that cannot be told (an outline that touches the plane).
  std::vector<double> crossed(std::size_t i, std::size_t j, const gp_Vec& along) const {
    std::vector<double> places;
    for (const TopoDS_Edge& edge : m_copies.edges[m_first + i]) {
      const BRepAdaptor_Curve curve(edge);
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      const auto height = [&](double t) { return gp_Vec(at(j), curve.Value(t)).Dot(m_normals[j]); };
      const int steps = curve.GetType() == GeomAbs_Line ? 1 : kEdgeSamples;
      double before = first;
      bool ahead = height(first) > 0.0;
      for (int k = 1; k <= steps; ++k) {
        const double here = k == steps ? last : first + (last - first) * k / steps;
        const bool now = height(here) > 0.0;
        if (now != ahead) {
          double a = before;
          double b = here;
          for (int step = 0; step < 60; ++step) {
            const double middle = (a + b) / 2.0;
            const bool same = (height(middle) > 0.0) == ahead;
            (same ? a : b) = middle;
          }
          places.push_back(gp_Vec(at(j), curve.Value((a + b) / 2.0)).Dot(along));
        }
        before = here;
        ahead = now;
      }
    }
    if (places.size() % 2 != 0) {
      return {};
    }
    std::sort(places.begin(), places.end());
    return places;
  }

  const ProfileCopies& m_copies;
  std::size_t m_first = 0;
  std::vector<gp_Vec> m_normals;
  std::vector<std::vector<gp_Pnt>> m_points;
  std::vector<Bnd_Box> m_boxes;
};

// The curve of the spine that holds the stretch between two arc lengths when
// it is a line or a circular arc; -1 otherwise.
int plain_curve(const Spine& spine, double from, double to) {
  const double slack = 1.0e-9 * std::max(1.0, spine.length());
  for (int i = 0; i < spine.edge_count(); ++i) {
    if (from >= spine.edge_start(i) - slack && to <= spine.edge_start(i) + spine.edge_length(i) + slack &&
        (spine.edge_straight(i) || spine.edge_circle(i))) {
      return i;
    }
  }
  return -1;
}

} // namespace

// The volume the copies sweep over where the profile's point X (from the
// path's point, in the copy's plane) goes by: with t, n and b the path's
// tangent, its normal towards the bend's center and t x n, k the curvature,
// w the copy's turn about the path per length and N the plane's normal, the
// point moves by t + (k b + w t) x X and within the plane (its sizing), so
// it goes on through the plane by N.t (1 - X.g) with
//   g = k n - k (N.n / N.t) t - w (N.b / N.t) n + w (N.n / N.t) b.
// Square to the path g = k n: the copy runs backwards past the center of the
// bend. (mitcad#7059) Where the plane's angle to the path changes, it turns by
// q per length besides, and q x N / N.t is added to g. X.g is linear in X, so
// its largest value is on the outline, and from one copy to the next, which
// grow and turn evenly, in proportion between the two copies' own along the
// same direction in their turned frames.
std::optional<BendFold> fold_in_bend(const ProfileCopies& copies) {
  const Spine& spine = *copies.spine;
  const gp_Vec own_normal = local_normal(copies);
  const bool tilted = !copies.tilts.empty();
  const bool level = !tilted && square(own_normal);
  std::vector<double> bounds;
  for (std::size_t i = 0; i < copies.stations.size(); ++i) {
    bounds.push_back(bound_of(copies, i));
  }
  const auto turn_rate = [&](std::size_t i) {
    const double run = copies.stations[i + 1] - copies.stations[i];
    return run > 0.0 ? (copies.angles[i + 1] - copies.angles[i]) / run : 0.0;
  };
  const auto lean_of = [&](std::size_t i) {
    const gp_Vec n = tilted ? tilt_of(copies, i).Multiply(own_normal) : own_normal;
    return n.Z() > kEdgeOn ? std::hypot(n.X(), n.Y()) / n.Z() : 1.0 / kEdgeOn;
  };
  // (mitcad#7059) How the copies tilt from one to the next, per length.
  const auto tilt_rate = [&](std::size_t i) {
    const double run = copies.stations[i + 1] - copies.stations[i];
    if (!tilted || !(run > 0.0)) {
      return gp_Vec(0.0, 0.0, 0.0);
    }
    gp_Vec axis;
    const double angle = turn_between(copies.tilts[i], copies.tilts[i + 1], axis);
    return axis * (angle / run);
  };
  std::vector<Place> places;
  for (std::size_t i = 0; i + 1 < copies.stations.size(); ++i) {
    const double from = copies.stations[i];
    const double to = copies.stations[i + 1];
    const double most = std::max(bounds[i], bounds[i + 1]);
    const double rate = turn_rate(i);
    const double tilting = tilt_rate(i).Magnitude();
    const double lean = std::max(lean_of(i), lean_of(i + 1));
    for (int e = 0; e < spine.edge_count(); ++e) {
      const double start = std::max(from, spine.edge_start(e));
      const double run = std::min(to, spine.edge_start(e) + spine.edge_length(e)) - start;
      if (run <= 1.0e-9 * std::max(1.0, spine.length()) || (level && spine.edge_straight(e))) {
        continue;
      }
      for (int k = 0; k <= kBetween; ++k) {
        // (Just inside the curve: at a corner of the path its own frame.)
        const double share = std::clamp(static_cast<double>(k) / kBetween, 1.0e-6, 1.0 - 1.0e-6);
        Place place;
        place.slab = i;
        place.edge = e;
        place.s = start + run * share;
        place.local = place.s - spine.edge_start(e);
        place.share = (place.s - from) / (to - from);
        if (const std::optional<std::pair<double, gp_Dir>> bend = spine.edge_bend(e, place.local)) {
          place.curvature = bend->first;
          place.inward = gp_Vec(bend->second);
        }
        // (|g| is at most this: no point of the copies is far enough out.)
        if (((place.curvature + tilting) * (1.0 + lean) + 2.0 * std::abs(rate) * lean) * most > 1.0) {
          places.push_back(place);
        }
      }
    }
  }
  if (places.empty()) {
    return std::nullopt;
  }
  std::vector<double> stations;
  for (const Place& place : places) {
    stations.push_back(place.s);
  }
  const gp_Ax3& own = copies.frames[copies.own];
  const std::vector<gp_Ax3> frames =
      follow_frames(spine, copies.stations[copies.own], own.XDirection(), stations);
  std::optional<BendFold> found;
  double worst = 0.0;
  for (std::size_t p = 0; p < places.size(); ++p) {
    const Place& place = places[p];
    const std::size_t i = place.slab;
    const double angle = copies.angles[i] + (copies.angles[i + 1] - copies.angles[i]) * place.share;
    const gp_Ax3 frame =
        frames[p].Rotated(gp_Ax1(frames[p].Location(), frames[p].Direction()), angle);
    // (mitcad#7059) How the profile is tilted there, and how fast it tilts.
    gp_Quaternion tilt;
    if (tilted) {
      gp_Vec axis;
      const double turned = turn_between(copies.tilts[i], copies.tilts[i + 1], axis);
      tilt = gp_Quaternion(axis, turned * place.share) * copies.tilts[i];
    }
    const gp_Vec normal = tilted ? tilt.Multiply(own_normal) : own_normal;
    // The largest X.d of the profile there, `d` in its turned frame.
    const auto extent = [&](const gp_Vec& d) {
      const gp_Vec untilted = tilted ? tilt.Inverted().Multiply(d) : d;
      const auto of_copy = [&](std::size_t c) {
        if (copies.edges[c].empty()) {
          return 0.0;
        }
        const gp_Vec in_copy = tilted ? copies.tilts[c].Multiply(untilted) : untilted;
        return farthest_along(copies.edges[c], copies.frames[c].Location(),
                              in_frame(turned_frame(copies, c), in_copy));
      };
      return (1.0 - place.share) * of_copy(i) + place.share * of_copy(i + 1);
    };
    // (mitcad#7059) Tilted until its plane lies along the path: it goes on
    // through its plane no more.
    if (tilted && normal.Z() <= kEdgeOn) {
      if (!found) {
        found.emplace();
      }
      if (worst < std::numeric_limits<double>::infinity()) {
        worst = std::numeric_limits<double>::infinity();
        found->at = frames[p].Location();
      }
      continue;
    }
    const bool bends = place.curvature > 0.0;
    gp_Vec n = bends ? gp_Vec(place.inward.Dot(gp_Vec(frame.XDirection())),
                              place.inward.Dot(gp_Vec(frame.YDirection())), 0.0)
                     : gp_Vec(1.0, 0.0, 0.0);
    if (n.Magnitude() < 0.5) {
      continue;
    }
    n.Normalize();
    const gp_Vec t(0.0, 0.0, 1.0);
    const gp_Vec b = t.Crossed(n);
    const double rate = turn_rate(i);
    const double to_n = normal.Dot(n) / normal.Z();
    const double to_b = normal.Dot(b) / normal.Z();
    gp_Vec g = level ? n * place.curvature
                     : n * (place.curvature - rate * to_b) - t * (place.curvature * to_n) + b * (rate * to_n);
    if (tilted) {
      g += tilt_rate(i).Crossed(normal) / normal.Z();
    }
    const double back = extent(g);
    if (back <= 1.0 + g.Magnitude() * copies.touch) {
      continue;
    }
    if (!found) {
      found.emplace();
    }
    if (bends) {
      const double radius = 1.0 / place.curvature;
      const double reach = level ? back * radius : extent(n);
      if (reach >= radius - kAxisTouch) {
        found->bend = worse(found->bend, BendReach{radius, reach, frames[p].Location(), place.edge});
      }
    }
    if (back > worst) {
      worst = back;
      found->at = frames[p].Location();
    }
  }
  return found;
}

double widest_reach(const ProfileCopies& copies) {
  double widest = 0.0;
  for (std::size_t i = 0; i < copies.stations.size(); ++i) {
    widest = std::max(widest, bound_of(copies, i));
  }
  return widest;
}

std::optional<BendReach> bend_reached(const ProfileCopies& copies) {
  const Spine& spine = *copies.spine;
  std::vector<SectionInBend> sections;
  for (std::size_t i = 0; i < copies.stations.size(); ++i) {
    add_copy(sections, spine, copies.stations[i], copies.edges[i], bound_of(copies, i));
  }
  return reached_bend(sections);
}

CopyCrossings crossings_between(const ProfileCopies& copies, std::size_t first, std::size_t last) {
  CopyCrossings found;
  const Spine& spine = *copies.spine;
  // Along one line or one circular arc (less than a whole turn of it) copies
  // square to the path that reach no center never meet.
  const bool level = square(local_normal(copies));
  if (last <= first || (level && plain_curve(spine, copies.stations[first], copies.stations[last]) >= 0)) {
    return found;
  }
  throw_if_cancelled();
  const Stretch stretch(copies, first, last);
  const std::size_t slabs = stretch.size() - 1;
  std::vector<Bnd_Box> rooms;
  for (std::size_t i = 0; i < slabs; ++i) {
    rooms.push_back(stretch.room(i));
  }
  const auto meeting = [&](std::size_t i, std::size_t j) {
    if (!stretch.meet(i, j)) {
      return false;
    }
    if (!found.proven) {
      found.at = stretch.at(j);
    }
    found.proven = true;
    return true;
  };
  for (std::size_t a = 0; a < slabs; ++a) {
    if (meeting(a, a + 1)) {
      found.neighbours = true;
      return found;
    }
  }
  // (mitcad#8102) Round a whole closed path the last slab is the first one's
  // neighbour too.
  const bool around = copies.around && first == 0 && last + 1 == copies.stations.size();
  // From the start on: a cut where the loft would come to a part of the piece
  // it may meet.
  std::size_t start = 0;
  for (std::size_t b = 1; b < slabs; ++b) {
    bool comes_near = false;
    for (std::size_t a = start; a < b; ++a) {
      if (a + 1 == b) {
        // Neighbours share a copy: only their other copies can meet.
        comes_near = meeting(a, b + 1) || comes_near;
        continue;
      }
      if (around && a == 0 && b + 1 == slabs) {
        comes_near = meeting(1, b) || comes_near;
        continue;
      }
      // (The other way round, over the copy where it closes.)
      if (around && (stretch.parts(a, b, b + 1, a, a + 1) || stretch.parts(b + 1, b, b + 1, a, a + 1))) {
        continue;
      }
      if (level && plain_curve(spine, copies.stations[first + a], copies.stations[first + b + 1]) >= 0) {
        continue;
      }
      if (rooms[a].IsOut(rooms[b]) || stretch.parts(a + 1, a, a + 1, b, b + 1) ||
          stretch.parts(b, a, a + 1, b, b + 1) || stretch.parts((a + b + 1) / 2, a, a + 1, b, b + 1)) {
        continue;
      }
      if (!comes_near && !found.proven) {
        found.at = stretch.at(b);
      }
      comes_near = true;
      for (const std::size_t i : {a, a + 1}) {
        for (const std::size_t j : {b, b + 1}) {
          if (!found.proven) {
            meeting(i, j);
          }
        }
      }
    }
    if (comes_near) {
      found.cuts.push_back(first + b);
      start = b;
    }
  }
  return found;
}

gp_Dir normal_of_curves(const std::vector<TopoDS_Edge>& edges, const gp_Pln& plane, const gp_Dir& along) {
  for (const TopoDS_Edge& edge : edges) {
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    for (int k = 0; k <= kEdgeSamples; ++k) {
      if (plane.Distance(curve.Value(first + (last - first) * k / kEdgeSamples)) > kInPlane) {
        return along;
      }
    }
  }
  return plane.Axis().Direction();
}

std::optional<BendFold> fold_of_curves(const Spine& spine, double at, const std::vector<TopoDS_Edge>& edges,
                                       const gp_Dir& normal) {
  ProfileCopies copies;
  copies.spine = &spine;
  copies.normal = normal;
  // (Along a line nothing bends between the copies at its ends.)
  copies.stations = {0.0, at, spine.length()};
  for (int i = 0; i < spine.edge_count(); ++i) {
    const int steps = spine.edge_straight(i) ? 1 : kCurveCopies;
    for (int k = 0; k < steps; ++k) {
      copies.stations.push_back(spine.edge_start(i) + spine.edge_length(i) * k / steps);
    }
  }
  const double same = 1.0e-9 * std::max(1.0, spine.length());
  std::sort(copies.stations.begin(), copies.stations.end());
  copies.stations.erase(std::unique(copies.stations.begin(), copies.stations.end(),
                                    [same](double a, double b) { return b - a <= same; }),
                        copies.stations.end());
  for (std::size_t i = 0; i < copies.stations.size(); ++i) {
    if (std::abs(copies.stations[i] - at) < std::abs(copies.stations[copies.own] - at)) {
      copies.own = i;
    }
  }
  const gp_Dir tangent = spine.tangent(copies.stations[copies.own]);
  const std::optional<gp_Dir> plane = spine.plane_normal();
  copies.frames = follow_frames(spine, copies.stations[copies.own],
                                plane ? plane->Crossed(tangent) : any_normal(tangent), copies.stations);
  copies.angles.assign(copies.stations.size(), 0.0);
  if (!plane) {
    // (The kernel's frames along a path in no plane are its own.)
    copies.touch = std::max(kAxisTouch, kCarriedTouch * reach_within(edges, spine.point(at)));
  }
  for (std::size_t i = 0; i < copies.stations.size(); ++i) {
    if (i == copies.own) {
      copies.edges.push_back(edges);
      continue;
    }
    gp_Trsf move;
    move.SetDisplacement(copies.frames[copies.own], copies.frames[i]);
    std::vector<TopoDS_Edge> placed;
    for (const TopoDS_Edge& edge : edges) {
      placed.push_back(TopoDS::Edge(edge.Moved(TopLoc_Location(move))));
    }
    copies.edges.push_back(std::move(placed));
  }
  return fold_in_bend(copies);
}

void WallTriangles::add(const ProfileCopies& copies) {
  // The points of a copy, the same ones on every copy, edge by edge.
  const auto points_of = [&copies](std::size_t i) {
    std::vector<std::vector<gp_Pnt>> rows;
    for (const TopoDS_Edge& edge : copies.edges[i]) {
      const BRepAdaptor_Curve curve(edge);
      const int steps = curve.GetType() == GeomAbs_Line ? kLineSteps : kEdgeSamples;
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      std::vector<gp_Pnt> row;
      for (int k = 0; k <= steps; ++k) {
        row.push_back(curve.Value(first + (last - first) * k / steps));
      }
      rows.push_back(std::move(row));
    }
    return rows;
  };
  const auto together = [](const std::vector<std::vector<gp_Pnt>>& rows) {
    std::vector<gp_Pnt> all;
    for (const std::vector<gp_Pnt>& row : rows) {
      all.insert(all.end(), row.begin(), row.end());
    }
    return all;
  };
  const std::size_t start = m_slabs.size();
  std::vector<std::vector<gp_Pnt>> before = points_of(0);
  for (std::size_t i = 1; i < copies.stations.size(); ++i) {
    std::vector<std::vector<gp_Pnt>> here = points_of(i);
    Slab slab;
    slab.from = together(before);
    slab.to = together(here);
    slab.at = copies.spine->point((copies.stations[i - 1] + copies.stations[i]) / 2.0);
    for (std::size_t e = 0; e < std::min(before.size(), here.size()); ++e) {
      const std::vector<gp_Pnt>& a = before[e];
      const std::vector<gp_Pnt>& b = here[e];
      for (std::size_t k = 0; k + 1 < std::min(a.size(), b.size()); ++k) {
        for (const std::array<gp_Pnt, 3>& corners :
             {std::array<gp_Pnt, 3>{{a[k], a[k + 1], b[k]}}, std::array<gp_Pnt, 3>{{a[k + 1], b[k + 1], b[k]}}}) {
          slab.triangles.push_back({corners, box_of(corners)});
        }
      }
    }
    before = std::move(here);
    if (slab.triangles.empty()) {
      continue;
    }
    slab.box = slab.triangles.front().box;
    for (const Triangle& triangle : slab.triangles) {
      for (int axis = 1; axis <= 3; ++axis) {
        slab.box.low.SetCoord(axis, std::min(slab.box.low.Coord(axis), triangle.box.low.Coord(axis)));
        slab.box.high.SetCoord(axis, std::max(slab.box.high.Coord(axis), triangle.box.high.Coord(axis)));
      }
    }
    m_slabs.push_back(std::move(slab));
  }
  if (copies.around && m_slabs.size() > start) {
    m_slabs.back().closes = start;
  }
}

std::optional<gp_Pnt> WallTriangles::crossing() const {
  for (std::size_t b = 1; b < m_slabs.size(); ++b) {
    throw_if_cancelled();
    for (std::size_t a = 0; a < b; ++a) {
      if (m_slabs[b].closes != a && !apart(m_slabs[a].box, m_slabs[b].box) && !share_copy(m_slabs[a], m_slabs[b]) &&
          cross(m_slabs[a], m_slabs[b])) {
        return m_slabs[b].at;
      }
    }
  }
  return std::nullopt;
}

WallTriangles::Box WallTriangles::box_of(const std::array<gp_Pnt, 3>& corners) {
  Box box{corners[0].XYZ(), corners[0].XYZ()};
  for (const gp_Pnt& corner : corners) {
    for (int axis = 1; axis <= 3; ++axis) {
      box.low.SetCoord(axis, std::min(box.low.Coord(axis), corner.Coord(axis)));
      box.high.SetCoord(axis, std::max(box.high.Coord(axis), corner.Coord(axis)));
    }
  }
  return box;
}

bool WallTriangles::apart(const Box& a, const Box& b) {
  for (int axis = 1; axis <= 3; ++axis) {
    if (a.high.Coord(axis) < b.low.Coord(axis) || b.high.Coord(axis) < a.low.Coord(axis)) {
      return true;
    }
  }
  return false;
}

bool WallTriangles::share_copy(const Slab& a, const Slab& b) {
  const auto same = [](const std::vector<gp_Pnt>& one, const std::vector<gp_Pnt>& other) {
    return one.size() == other.size() &&
           std::equal(one.begin(), one.end(), other.begin(),
                      [](const gp_Pnt& p, const gp_Pnt& q) { return p.Distance(q) <= kMeets; });
  };
  return same(a.to, b.from) || same(a.from, b.from) || same(a.to, b.to) || same(a.from, b.to);
}

// Whether the line from p to q goes through the triangle from one side of it to
// the other. (Where it goes through the triangle's border it does too: walls
// that cross evenly do so along the borders of their triangles.)
bool WallTriangles::pierces(const gp_Pnt& p, const gp_Pnt& q, const Triangle& triangle) {
  const auto& [a, b, c] = triangle.corners;
  const gp_Vec across = gp_Vec(a, b).Crossed(gp_Vec(a, c));
  const double size = across.Magnitude();
  if (size <= kMeets * kMeets) {
    return false;
  }
  const gp_Vec normal = across / size;
  const double from = gp_Vec(a, p).Dot(normal);
  const double to = gp_Vec(a, q).Dot(normal);
  if (!(std::min(from, to) < -kMeets && std::max(from, to) > kMeets)) {
    return false;
  }
  const gp_Pnt at = p.Translated(gp_Vec(p, q) * (from / (from - to)));
  const auto inside = [&](const gp_Pnt& one, const gp_Pnt& other) {
    return gp_Vec(one, other).Crossed(gp_Vec(one, at)).Dot(normal) >= -1.0e-9 * size;
  };
  return inside(a, b) && inside(b, c) && inside(c, a);
}

bool WallTriangles::cross(const Slab& a, const Slab& b) {
  std::vector<const Triangle*> beside;
  for (const Triangle& triangle : b.triangles) {
    if (!apart(triangle.box, a.box)) {
      beside.push_back(&triangle);
    }
  }
  for (const Triangle& one : a.triangles) {
    if (beside.empty() || apart(one.box, b.box)) {
      continue;
    }
    for (const Triangle* other : beside) {
      if (apart(one.box, other->box)) {
        continue;
      }
      for (std::size_t k = 0; k < 3; ++k) {
        if (pierces(one.corners[k], one.corners[(k + 1) % 3], *other) ||
            pierces(other->corners[k], other->corners[(k + 1) % 3], one)) {
          return true;
        }
      }
    }
  }
  return false;
}

} // namespace mitcad::geometry::detail
