// SPDX-License-Identifier: MIT
// Seams moved away from a tool body (mitcad#3678): see moved_seams.hpp.
#include "moved_seams.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdlib>
#include <iostream>
#include <limits>
#include <optional>
#include <set>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepLib.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_Curve.hxx>
#include <Geom_ElementarySurface.hxx>
#include <Geom_Plane.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <Precision.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "invalid_result.hpp"
#include "mitcad/geometry/naming.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

constexpr double kTurn = 6.283185307179586;

// The angles about the axis are counted in bins of half a degree; what the
// tool body and the face's holes reach is widened by three degrees on each
// side, so that the new seam keeps well clear of them.
constexpr int kBins = 720;
constexpr int kClearBins = 6;

// Points of an edge, and of a face's parameter grid along each direction,
// whose angles about the axis are taken: the ranges between neighbouring
// points count as reached.
constexpr int kEdgeSamples = 32;
constexpr int kFaceSamples = 8;

// Samples per edge in the search for where a loop crosses the new seam's
// angle, and the bisection's steps there.
constexpr int kCrossSamples = 64;
constexpr int kBisections = 60;

// A point closer than this (mm) to the axis has no angle about it.
constexpr double kOnAxis = 1e-6;

// At most this many faces of one body have their seams moved.
constexpr int kMostFaces = 8;

// (mitcad#4662) Whether `edge` is a seam of `face`: the face uses it twice,
// once each way, on p-curves a turn apart in u. BRep_Tool::IsClosed alone
// holds too for an edge between two faces on one surface (the faces Offset
// Face's cell and the body leave on one torus): OCCT then keeps the two
// faces' p-curves on that surface as a pair, and the edge, a rim between
// them, is no seam of either.
bool is_seam(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  if (BRep_Tool::Degenerated(edge) || !BRepTools::IsReallyClosed(edge, face)) {
    return false;
  }
  double first = 0.0;
  double last = 0.0;
  double other_first = 0.0;
  double other_last = 0.0;
  const occ::handle<Geom2d_Curve> one =
      BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Oriented(TopAbs_FORWARD)), face, first, last);
  const occ::handle<Geom2d_Curve> other =
      BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Oriented(TopAbs_REVERSED)), face, other_first, other_last);
  if (one.IsNull() || other.IsNull()) {
    return false;
  }
  const double t = 0.5 * (first + last);
  return std::abs(std::abs(one->Value(t).X() - other->Value(t).X()) - kTurn) < 1e-6;
}

// A seam edge of `face`: is_seam() where `strict` (the move from the
// face's own edges near its seam, mitcad#4662), BRep_Tool::IsClosed as
// before for the moves from a tool body and from lone edges along the
// seam's line (mitcad#4417), whose bodies were shelled with it (the
// stricter test lost the shell of a half-raised disc's lower top).
bool seam_edge(const TopoDS_Edge& edge, const TopoDS_Face& face, bool strict) {
  if (strict) {
    return is_seam(edge, face);
  }
  return !BRep_Tool::Degenerated(edge) && BRep_Tool::IsClosed(edge, face);
}

// A face's surface round an axis: the surface (without the face's
// location), its location, the axis in the surface's own coordinates, and
// the unit directions from the axis to the surface at u = 0 and at a
// quarter turn, so that a point's angle about the axis is its u (modulo a
// turn) whichever way the surface's frame is handed.
struct Round {
  occ::handle<Geom_Surface> surface;
  TopLoc_Location location;
  gp_Ax1 axis;
  gp_Vec x;
  gp_Vec y;

  // The direction from the axis to a point (in the surface's coordinates),
  // across the axis.
  gp_Vec radial(const gp_Pnt& local) const {
    gp_Vec r(axis.Location(), local);
    const gp_Vec along(axis.Direction());
    r -= along * r.Dot(along);
    return r;
  }

  // The angle of a point (in the model's coordinates) about the axis, in
  // [0, a turn); none on the axis.
  std::optional<double> angle(const gp_Pnt& point) const {
    const gp_Pnt local =
        location.IsIdentity() ? point : point.Transformed(location.Transformation().Inverted());
    const gp_Vec r = radial(local);
    if (r.Magnitude() <= kOnAxis) {
      return std::nullopt;
    }
    double a = std::atan2(r.Dot(y), r.Dot(x));
    if (a < 0.0) {
      a += kTurn;
    }
    return a;
  }

  // The surface's point at (u, v) in the model's coordinates.
  gp_Pnt at(double u, double v) const {
    const gp_Pnt local = surface->Value(u, v);
    return location.IsIdentity() ? local : local.Transformed(location.Transformation());
  }
};

// The face's surface round an axis: a surface of revolution, a cylinder,
// cone, sphere or torus, periodic in u with a period of a turn. None for
// any other surface. With `untrimmed` (mitcad#5417) a surface trimmed to a
// range of parameters is taken for the surface it trims (the same
// parameters): the merge after a boolean leaves a face across the seam line
// that does not go round the axis on such a trimmed copy, not periodic.
std::optional<Round> round_of(const TopoDS_Face& face, bool untrimmed = false) {
  Round round;
  round.surface = BRep_Tool::Surface(face, round.location);
  while (untrimmed && !round.surface.IsNull()) {
    const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
        occ::down_cast<Geom_RectangularTrimmedSurface>(round.surface);
    if (trimmed.IsNull()) {
      break;
    }
    round.surface = trimmed->BasisSurface();
  }
  if (round.surface.IsNull() || !round.surface->IsUPeriodic() ||
      std::abs(round.surface->UPeriod() - kTurn) > 1e-9) {
    return std::nullopt;
  }
  const occ::handle<Geom_SurfaceOfRevolution> revolution = occ::down_cast<Geom_SurfaceOfRevolution>(round.surface);
  const occ::handle<Geom_ElementarySurface> elementary = occ::down_cast<Geom_ElementarySurface>(round.surface);
  if (!revolution.IsNull()) {
    round.axis = revolution->Axis();
  } else if (!elementary.IsNull() && occ::down_cast<Geom_Plane>(round.surface).IsNull()) {
    round.axis = elementary->Axis();
  } else {
    return std::nullopt;
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  // Away from a pole, where the directions are found.
  bool found = false;
  for (const double k : {0.5, 0.25, 0.75}) {
    const double v = v0 + (v1 - v0) * k;
    const gp_Vec x = round.radial(round.surface->Value(0.0, v));
    const gp_Vec y = round.radial(round.surface->Value(kTurn / 4.0, v));
    if (x.Magnitude() > kOnAxis && y.Magnitude() > kOnAxis) {
      round.x = x.Normalized();
      round.y = y.Normalized();
      found = true;
      break;
    }
  }
  if (!found || std::abs(round.x.Dot(round.y)) > 1e-6) {
    return std::nullopt;
  }
  // The line at u = 0 lies in one half plane through the axis (a profile
  // revolved from a plane through it), so that a point's angle about the
  // axis is its u: not so for a curve that winds about the axis.
  for (int j = 0; j <= 4; ++j) {
    const gp_Vec r = round.radial(round.surface->Value(0.0, v0 + (v1 - v0) * j / 4.0));
    if (r.Magnitude() > kOnAxis && (r.Normalized() - round.x).Magnitude() > 1e-7) {
      return std::nullopt;
    }
  }
  return round;
}

// The angles about an axis that something reaches, in half-degree bins.
class Reach {
public:
  Reach() : m_taken(kBins, false) {}

  // The shorter arc between two angles.
  void arc(double a, double b) {
    const double d = std::remainder(b - a, kTurn);
    mark(d >= 0.0 ? a : a + d, std::abs(d));
  }

  // One angle.
  void point(double a) { mark(a, 0.0); }

  // The arcs between neighbouring points of a sequence; false where a
  // point lies on the axis (where the arcs about it are not known).
  bool along(const Round& round, const std::vector<gp_Pnt>& points) {
    std::optional<double> before;
    for (const gp_Pnt& p : points) {
      const std::optional<double> here = round.angle(p);
      if (!here) {
        return false;
      }
      if (before) {
        arc(*before, *here);
      } else {
        point(*here);
      }
      before = here;
    }
    return true;
  }

  // The middle of the widest range of angles reached by nothing, with
  // kClearBins bins on each side of what is reached left out too; none
  // where no bin stays free. (mitcad#4662) `clear` bins instead where
  // given.
  std::optional<double> clearest(int clear = kClearBins) const {
    const std::vector<bool> taken = widened(clear);
    // The widest run of free bins, round the circle.
    int best_start = -1;
    int best_length = 0;
    int start = -1;
    for (int i = 0; i < 2 * kBins; ++i) {
      const bool free = !taken[static_cast<std::size_t>(i % kBins)];
      if (free && start < 0) {
        start = i;
      }
      if ((!free || i + 1 == 2 * kBins) && start >= 0) {
        const int end = free ? i + 1 : i;
        const int length = std::min(end - start, kBins);
        if (length > best_length && start < kBins) {
          best_length = length;
          best_start = start;
        }
        start = -1;
      }
    }
    if (best_start < 0) {
      return std::nullopt;
    }
    const double width = kTurn / kBins;
    const double middle = (best_start + best_length / 2.0) * width;
    return std::fmod(middle, kTurn);
  }

  // (mitcad#4662) The middle of the free bin (as clearest() counts them)
  // nearest to the angle `wanted`; none where no bin stays free.
  std::optional<double> nearest_free(double wanted) const {
    const std::vector<bool> taken = widened(kClearBins);
    const double width = kTurn / kBins;
    const int at = wrapped(static_cast<int>(std::floor(wanted / width)));
    for (int d = 0; d <= kBins / 2; ++d) {
      for (const int i : {at + d, at - d}) {
        if (!taken[static_cast<std::size_t>(wrapped(i))]) {
          return (wrapped(i) + 0.5) * width;
        }
      }
    }
    return std::nullopt;
  }

  // (mitcad#6375) Whether nothing reaches the angle `a` or a bin beside it.
  bool free_at(double a) const {
    const int at = static_cast<int>(std::floor(a / (kTurn / kBins)));
    for (int k = -1; k <= 1; ++k) {
      if (m_taken[static_cast<std::size_t>(wrapped(at + k))]) {
        return false;
      }
    }
    return true;
  }

private:
  static int wrapped(int i) { return ((i % kBins) + kBins) % kBins; }

  // The bins reached, with `clear` on each side of each.
  std::vector<bool> widened(int clear) const {
    std::vector<bool> taken(kBins, false);
    for (int i = 0; i < kBins; ++i) {
      if (!m_taken[static_cast<std::size_t>(i)]) {
        continue;
      }
      for (int k = -clear; k <= clear; ++k) {
        taken[static_cast<std::size_t>(wrapped(i + k))] = true;
      }
    }
    return taken;
  }

  void mark(double from, double length) {
    const double width = kTurn / kBins;
    const int first = static_cast<int>(std::floor(from / width));
    const int count = static_cast<int>(std::ceil(length / width)) + 1;
    for (int k = 0; k <= count; ++k) {
      m_taken[static_cast<std::size_t>(wrapped(first + k))] = true;
    }
  }

  std::vector<bool> m_taken;
};

// Points along an edge, none for a degenerate or unbounded one.
std::vector<gp_Pnt> edge_points(const TopoDS_Edge& edge) {
  std::vector<gp_Pnt> points;
  if (BRep_Tool::Degenerated(edge)) {
    return points;
  }
  const BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  if (Precision::IsInfinite(first) || Precision::IsInfinite(last)) {
    return points;
  }
  for (int i = 0; i <= kEdgeSamples; ++i) {
    points.push_back(curve.Value(first + (last - first) * i / kEdgeSamples));
  }
  return points;
}

// Marks in `reach` what the tool body's edges and faces within `region` reach;
// false where a point of them lies on the axis.
bool mark_tool(const Round& round, const TopoDS_Shape& tool, const Bnd_Box& region, Reach& reach) {
  ShapeMap seen;
  for (TopExp_Explorer it(tool, TopAbs_EDGE); it.More(); it.Next()) {
    const int before = seen.Extent();
    seen.Add(it.Current());
    if (seen.Extent() == before) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::Add(it.Current(), box);
    if (box.IsOut(region)) {
      continue;
    }
    if (!reach.along(round, edge_points(TopoDS::Edge(it.Current())))) {
      return false;
    }
  }
  // (mitcad#4662) Vertices of no edge of the tool (the ends of edges near
  // a seam that edges_near_seam takes alone).
  for (TopExp_Explorer it(tool, TopAbs_VERTEX, TopAbs_EDGE); it.More(); it.Next()) {
    const gp_Pnt point = BRep_Tool::Pnt(TopoDS::Vertex(it.Current()));
    if (region.IsOut(point)) {
      continue;
    }
    const std::optional<double> a = round.angle(point);
    if (!a) {
      return false;
    }
    reach.point(*a);
  }
  // The faces' parameter grids: a face that bulges past its edges about
  // the axis is reached all over.
  for (TopExp_Explorer it(tool, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    Bnd_Box box;
    BRepBndLib::Add(face, box);
    if (box.IsOut(region)) {
      continue;
    }
    TopLoc_Location location;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
    if (surface.IsNull()) {
      continue;
    }
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const auto point = [&](int i, int j) {
      const gp_Pnt p = surface->Value(u0 + (u1 - u0) * i / kFaceSamples, v0 + (v1 - v0) * j / kFaceSamples);
      return location.IsIdentity() ? p : p.Transformed(location.Transformation());
    };
    for (int i = 0; i <= kFaceSamples; ++i) {
      std::vector<gp_Pnt> row;
      std::vector<gp_Pnt> column;
      for (int j = 0; j <= kFaceSamples; ++j) {
        row.push_back(point(j, i));
        column.push_back(point(i, j));
      }
      if (!reach.along(round, row) || !reach.along(round, column)) {
        return false;
      }
    }
  }
  return true;
}

// The ends of an edge's p-curve in the face, in the order the face's
// outline runs it (the edge's orientation).
bool pcurve_ends(const TopoDS_Edge& edge, const TopoDS_Face& face, gp_Pnt2d& start, gp_Pnt2d& end) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
  if (pcurve.IsNull()) {
    return false;
  }
  const bool forward = edge.Orientation() != TopAbs_REVERSED;
  start = pcurve->Value(forward ? first : last);
  end = pcurve->Value(forward ? last : first);
  return true;
}

// A loop of the face's outline between its seam's two sides: its edges as
// the outline runs them, and +1 or -1 as it goes round in u.
struct Loop {
  std::vector<TopoDS_Edge> edges;
  int direction = 0;
};

// The face's outline that holds the seam, as its two loops (the first, the
// seam, the second, the seam back), and the face's other wires (holes).
struct Layout {
  Loop loops[2];
  std::vector<TopoDS_Wire> holes;
};

// The runs of an outline's edges (`order`, as the wire explorer gives
// them) between its seam edges, from the edge after a seam edge; none
// where no seam edge is followed by another edge. Seams as seam_edge()
// tells them with `strict`.
std::optional<std::vector<std::vector<TopoDS_Edge>>> seam_runs(const std::vector<TopoDS_Edge>& order,
                                                               const TopoDS_Face& face, bool strict) {
  const std::size_t n = order.size();
  std::size_t start = n;
  for (std::size_t i = 0; i < n && start == n; ++i) {
    if (seam_edge(order[i], face, strict) && !seam_edge(order[(i + 1) % n], face, strict)) {
      start = (i + 1) % n;
    }
  }
  if (start == n) {
    return std::nullopt;
  }
  std::vector<std::vector<TopoDS_Edge>> runs;
  std::vector<TopoDS_Edge> run;
  for (std::size_t k = 0; k < n; ++k) {
    const TopoDS_Edge& edge = order[(start + k) % n];
    if (seam_edge(edge, face, strict)) {
      if (!run.empty()) {
        runs.push_back(run);
        run.clear();
      }
      continue;
    }
    run.push_back(edge);
  }
  if (!run.empty()) {
    runs.push_back(run);
  }
  return runs;
}

// Sets `layout`'s loops to `runs` where they are two, each going once round
// in u, the other way from the other; false otherwise.
// With `why`, says why not (for a trace).
bool two_loops(const std::vector<std::vector<TopoDS_Edge>>& runs, const TopoDS_Face& face, Layout& layout,
               std::string* why = nullptr) {
  const auto refuse = [why](const std::string& reason) {
    if (why != nullptr) {
      *why = reason;
    }
    return false;
  };
  if (runs.size() != 2) {
    return refuse(std::to_string(runs.size()) + " loops");
  }
  Loop loops[2];
  for (std::size_t r = 0; r < 2; ++r) {
    double du = 0.0;
    for (const TopoDS_Edge& edge : runs[r]) {
      gp_Pnt2d a;
      gp_Pnt2d b;
      if (!pcurve_ends(edge, face, a, b)) {
        return refuse("an edge without a curve on the face");
      }
      du += b.X() - a.X();
    }
    if (std::abs(std::abs(du) - kTurn) > 1e-6) {
      return refuse("a loop of " + std::to_string(runs[r].size()) + " goes " + std::to_string(du / kTurn) +
                    " turns round");
    }
    loops[r].edges = runs[r];
    loops[r].direction = du > 0.0 ? 1 : -1;
  }
  if (loops[0].direction == loops[1].direction) {
    return refuse("both loops go round the same way");
  }
  layout.loops[0] = loops[0];
  layout.loops[1] = loops[1];
  return true;
}

// (mitcad#4662) The outline's edges other than its seam edges (`order`, as
// the face uses them), chained end to end into closed loops: each edge
// followed by the one that starts where it ends. None where an edge has no
// such follower or more than one (two loops touching at a vertex).
std::optional<std::vector<std::vector<TopoDS_Edge>>> chains_of(const std::vector<TopoDS_Edge>& rest);

std::optional<std::vector<std::vector<TopoDS_Edge>>> chained(const std::vector<TopoDS_Edge>& order,
                                                             const TopoDS_Face& face, bool strict) {
  std::vector<TopoDS_Edge> rest;
  for (const TopoDS_Edge& edge : order) {
    if (!seam_edge(edge, face, strict)) {
      rest.push_back(edge);
    }
  }
  return chains_of(rest);
}

// (mitcad#4662) `rest` (edges as their faces use them) chained end to end
// into closed loops, as chained() chains a face's edges.
std::optional<std::vector<std::vector<TopoDS_Edge>>> chains_of(const std::vector<TopoDS_Edge>& rest) {
  std::vector<bool> used(rest.size(), false);
  std::vector<std::vector<TopoDS_Edge>> loops;
  for (std::size_t first = 0; first < rest.size(); ++first) {
    if (used[first]) {
      continue;
    }
    used[first] = true;
    std::vector<TopoDS_Edge> loop{rest[first]};
    const TopoDS_Vertex begin = TopExp::FirstVertex(rest[first], true);
    TopoDS_Vertex end = TopExp::LastVertex(rest[first], true);
    if (begin.IsNull() || end.IsNull()) {
      return std::nullopt;
    }
    while (!end.IsSame(begin)) {
      std::size_t next = rest.size();
      for (std::size_t k = 0; k < rest.size(); ++k) {
        if (TopExp::FirstVertex(rest[k], true).IsSame(end)) {
          if (next != rest.size() || used[k]) {
            return std::nullopt;
          }
          next = k;
        }
      }
      if (next == rest.size()) {
        return std::nullopt;
      }
      used[next] = true;
      loop.push_back(rest[next]);
      end = TopExp::LastVertex(rest[next], true);
      if (end.IsNull()) {
        return std::nullopt;
      }
    }
    // No other edge starts where the loop does.
    for (std::size_t k = 0; k < rest.size(); ++k) {
      if (!used[k] && TopExp::FirstVertex(rest[k], true).IsSame(begin)) {
        return std::nullopt;
      }
    }
    loops.push_back(loop);
  }
  return loops;
}

// The layout of a face (forward) that goes once round its axis: one wire
// with seam edges whose other edges make two loops, each going once round
// in u, the other way from the other (between the seam's two sides, or
// end to end where the seam is in pieces); its other wires without seams.
// None for any other face (a degenerate edge at a pole, a loop that turns
// back, two loops touching at a vertex); with `why`, it says why (for a
// trace). Seams as seam_edge() tells them with `strict`.
std::optional<Layout> layout_of(const TopoDS_Face& face, bool strict, std::string* why = nullptr) {
  const auto refuse = [why](const std::string& reason) {
    if (why != nullptr) {
      *why = reason;
    }
    return std::optional<Layout>();
  };
  Layout layout;
  // The wires with seam edges, and all their edges as the face uses them.
  std::vector<TopoDS_Wire> outlines;
  std::vector<TopoDS_Edge> outline_edges;
  for (TopoDS_Iterator it(face); it.More(); it.Next()) {
    if (it.Value().ShapeType() != TopAbs_WIRE) {
      return refuse("a part of it is no wire");
    }
    const TopoDS_Wire& wire = TopoDS::Wire(it.Value());
    std::vector<TopoDS_Edge> edges;
    bool seam = false;
    for (TopoDS_Iterator e(wire); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Value());
      if (BRep_Tool::Degenerated(edge)) {
        return refuse("a degenerate edge (a pole)");
      }
      seam = seam || seam_edge(edge, face, strict);
      edges.push_back(edge);
    }
    if (!seam) {
      layout.holes.push_back(wire);
      continue;
    }
    outlines.push_back(wire);
    outline_edges.insert(outline_edges.end(), edges.begin(), edges.end());
  }
  if (outlines.empty()) {
    return refuse("no wire with a seam");
  }
  std::string runs_why;
  if (outlines.size() == 1) {
    std::vector<TopoDS_Edge> order;
    for (BRepTools_WireExplorer w(outlines.front(), face); w.More(); w.Next()) {
      order.push_back(w.Current());
    }
    if (order.size() == outline_edges.size()) {
      if (std::optional<std::vector<std::vector<TopoDS_Edge>>> runs = seam_runs(order, face, strict)) {
        if (two_loops(*runs, face, layout, &runs_why)) {
          return layout;
        }
      } else {
        runs_why = "no seam edge followed by another edge";
      }
    } else {
      runs_why = "the wire explorer runs " + std::to_string(order.size()) + " of " +
                 std::to_string(outline_edges.size());
    }
  } else {
    runs_why = std::to_string(outlines.size()) + " wires with seams";
  }
  // (mitcad#4662) A seam that a cut-out splits into pieces (the cut-out's
  // edge crossing the seam's line between them, in one outline or two):
  // the other edges are not two runs between the seam's two sides, but
  // they still close into two loops end to end.
  const std::optional<std::vector<std::vector<TopoDS_Edge>>> chains = chained(outline_edges, face, strict);
  if (!chains) {
    return refuse(runs_why + "; the edges do not chain end to end");
  }
  std::string chains_why;
  if (!two_loops(*chains, face, layout, &chains_why)) {
    return refuse(runs_why + "; chained: " + chains_why);
  }
  return layout;
}

// Where a loop crosses the angle `theta` (its u, modulo a turn): the
// edge's place in the loop, its parameter there and the point of its
// p-curve. None unless it crosses it once.
struct Crossing {
  std::size_t index = 0;
  double t = 0.0;
  gp_Pnt2d uv;
};

std::optional<Crossing> crossing_of(const Loop& loop, const TopoDS_Face& face, double theta) {
  std::optional<Crossing> found;
  int count = 0;
  for (std::size_t i = 0; i < loop.edges.size(); ++i) {
    const TopoDS_Edge& edge = loop.edges[i];
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (pcurve.IsNull()) {
      return std::nullopt;
    }
    const bool forward = edge.Orientation() != TopAbs_REVERSED;
    const auto at = [&](int k) {
      const double s = static_cast<double>(k) / kCrossSamples;
      return forward ? first + (last - first) * s : last - (last - first) * s;
    };
    // How many turns past theta the p-curve's u lies.
    const auto turns = [&](double t) { return (pcurve->Value(t).X() - theta) / kTurn; };
    double t_before = at(0);
    double w_before = turns(t_before);
    for (int k = 1; k <= kCrossSamples; ++k) {
      const double t_here = at(k);
      const double w_here = turns(t_here);
      const double low = std::floor(std::min(w_before, w_here));
      const double high = std::floor(std::max(w_before, w_here));
      if (high - low > 1.5) {
        return std::nullopt;
      }
      if (high > low) {
        ++count;
        // The parameter where u is theta plus `high` turns.
        double a = t_before;
        double b = t_here;
        const bool rising = w_before < w_here;
        for (int s = 0; s < kBisections; ++s) {
          const double m = 0.5 * (a + b);
          if ((turns(m) < high) == rising) {
            a = m;
          } else {
            b = m;
          }
        }
        const double t = 0.5 * (a + b);
        found = Crossing{i, t, pcurve->Value(t)};
      }
      t_before = t_here;
      w_before = w_here;
    }
  }
  if (count != 1) {
    return std::nullopt;
  }
  return found;
}

// An edge split at parameter `t` (of its forward orientation): the piece
// before and the piece after, forward, with the vertex between them.
struct Split {
  TopoDS_Edge before;
  TopoDS_Edge after;
  TopoDS_Vertex at;
};

// Gives the loops' edges (of the working copy) p-curves parameterized as
// their curves, where their flags say they are not: the crossing's
// parameter is then the curve's too.
void same_parameter(const Layout& layout) {
  for (const Loop& loop : layout.loops) {
    for (const TopoDS_Edge& edge : loop.edges) {
      const TopoDS_Edge base = TopoDS::Edge(edge.Oriented(TopAbs_FORWARD));
      if (!BRep_Tool::SameRange(base)) {
        BRepLib::SameRange(base, Precision::PConfusion());
      }
      if (!BRep_Tool::SameParameter(base)) {
        BRepLib::SameParameter(base, BRep_Tool::Tolerance(base));
      }
    }
  }
}

std::optional<Split> split_at(const TopoDS_Edge& edge, double t) {
  const TopoDS_Edge base = TopoDS::Edge(edge.Oriented(TopAbs_FORWARD));
  if (!BRep_Tool::SameParameter(base) || !BRep_Tool::SameRange(base)) {
    return std::nullopt;
  }
  double t0 = 0.0;
  double t1 = 0.0;
  BRep_Tool::Range(base, t0, t1);
  if (!(t > t0 && t < t1)) {
    return std::nullopt;
  }
  TopoDS_Vertex v0;
  TopoDS_Vertex v1;
  TopExp::Vertices(base, v0, v1);
  if (v0.IsNull() || v1.IsNull()) {
    return std::nullopt;
  }
  const double tolerance = BRep_Tool::Tolerance(base);
  const gp_Pnt point = BRepAdaptor_Curve(base).Value(t);
  // Well inside the edge: not on one of its vertices.
  for (const TopoDS_Vertex& end : {v0, v1}) {
    if (BRep_Tool::Pnt(end).Distance(point) <= std::max(BRep_Tool::Tolerance(end), kNearSeam)) {
      return std::nullopt;
    }
  }
  BRep_Builder builder;
  Split split;
  builder.MakeVertex(split.at, point, tolerance);
  const auto piece = [&](const TopoDS_Vertex& from, double a, const TopoDS_Vertex& to, double b) {
    TopoDS_Edge part = TopoDS::Edge(base.EmptyCopied());
    part.Orientation(TopAbs_FORWARD);
    builder.Add(part, from.Oriented(TopAbs_FORWARD));
    builder.Add(part, to.Oriented(TopAbs_REVERSED));
    builder.Range(part, a, b);
    builder.UpdateVertex(from, a, part, BRep_Tool::Tolerance(from));
    builder.UpdateVertex(to, b, part, BRep_Tool::Tolerance(to));
    return part;
  };
  split.before = piece(v0, t0, split.at, t);
  split.after = piece(split.at, t, v1, t1);
  return split;
}

// Gives `edge` a p-curve on `made` (the face rebuilt on its surface turned
// by `theta`): its p-curve on `face` moved by -theta and whole turns, so
// that its middle lies within the first turn of u.
bool move_pcurve(const TopoDS_Edge& edge, const TopoDS_Face& face, const TopoDS_Face& made, double theta) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
  if (pcurve.IsNull()) {
    return false;
  }
  const double u = pcurve->Value(0.5 * (first + last)).X() - theta;
  const double shift = -theta - kTurn * std::floor(u / kTurn);
  const occ::handle<Geom2d_Curve> moved = occ::down_cast<Geom2d_Curve>(pcurve->Translated(gp_Vec2d(shift, 0.0)));
  if (moved.IsNull()) {
    return false;
  }
  BRep_Builder().UpdateEdge(edge, moved, made, BRep_Tool::Tolerance(edge));
  return true;
}

// The loop's edges as the new outline runs them: from the split vertex
// round to it again.
std::vector<TopoDS_Edge> arranged(const Loop& loop, std::size_t crossed, const Split& split) {
  const bool forward = loop.edges[crossed].Orientation() != TopAbs_REVERSED;
  // The piece the outline runs first ends at the split vertex; the other
  // starts there.
  const TopoDS_Edge ends_there = forward ? split.before : TopoDS::Edge(split.after.Reversed());
  const TopoDS_Edge starts_there = forward ? split.after : TopoDS::Edge(split.before.Reversed());
  std::vector<TopoDS_Edge> out{starts_there};
  const std::size_t n = loop.edges.size();
  for (std::size_t k = 1; k < n; ++k) {
    out.push_back(loop.edges[(crossed + k) % n]);
  }
  out.push_back(ends_there);
  return out;
}

// (mitcad#4662) The mean direction about the axis of the edges of `tool`,
// as an angle; none where they go round it evenly or lie on it.
std::optional<double> mean_angle(const Round& round, const TopoDS_Shape& tool) {
  double c = 0.0;
  double s = 0.0;
  int counted = 0;
  const auto add = [&](const gp_Pnt& point) {
    if (const std::optional<double> a = round.angle(point)) {
      c += std::cos(*a);
      s += std::sin(*a);
      ++counted;
    }
  };
  for (TopExp_Explorer it(tool, TopAbs_EDGE); it.More(); it.Next()) {
    for (const gp_Pnt& point : edge_points(TopoDS::Edge(it.Current()))) {
      add(point);
    }
  }
  // Vertices of no edge, as mark_tool counts them.
  for (TopExp_Explorer it(tool, TopAbs_VERTEX, TopAbs_EDGE); it.More(); it.Next()) {
    add(BRep_Tool::Pnt(TopoDS::Vertex(it.Current())));
  }
  if (counted == 0 || std::hypot(c, s) < 0.5 * counted) {
    return std::nullopt;
  }
  double a = std::atan2(s, c);
  if (a < 0.0) {
    a += kTurn;
  }
  return a;
}

// (mitcad#6375) The middle of the widest range between two neighbouring
// angles of `corners` (each in [0, a turn)) that `holes` leaves free there;
// of ranges equally wide (the teeth of a pattern), the first from the
// surface's own line on. None where there is no corner or no free range.
std::optional<double> between_corners(std::vector<double> corners, const Reach& holes) {
  constexpr double kSameWidth = 1e-6;
  if (corners.empty()) {
    return std::nullopt;
  }
  std::sort(corners.begin(), corners.end());
  std::optional<double> best;
  double widest = kSameWidth;
  for (std::size_t i = 0; i < corners.size(); ++i) {
    const double from = corners[i];
    const double to = i + 1 < corners.size() ? corners[i + 1] : corners.front() + kTurn;
    const double middle = std::fmod(0.5 * (from + to), kTurn);
    if (to - from > widest + kSameWidth && holes.free_at(middle)) {
      widest = to - from;
      best = middle;
    }
  }
  return best;
}

// Where moved_in puts a face's new seam.
enum class SeamTo {
  Widest,         // the middle of the widest range the tool body leaves free
  QuarterTurn,    // the free angle nearest a quarter turn from the tool (mitcad#4662)
  BetweenCorners, // the middle of the widest range between the outline's corners (mitcad#6375)
};

// The surface of `round` turned by `theta` about its axis, so that
// turned(u, v) = surface(u + theta, v) (checked over v0..v1); null where it
// cannot be.
occ::handle<Geom_Surface> turned_by(const Round& round, double theta, double v0, double v1) {
  for (const double sign : {1.0, -1.0}) {
    const occ::handle<Geom_Surface> candidate =
        occ::down_cast<Geom_Surface>(round.surface->Rotated(round.axis, sign * theta));
    if (candidate.IsNull()) {
      continue;
    }
    bool same = true;
    for (int i = 0; i < 8 && same; ++i) {
      for (int j = 0; j <= 2 && same; ++j) {
        const double u = kTurn * i / 8.0;
        const double v = v0 + (v1 - v0) * j / 2.0;
        same = candidate->Value(u, v).Distance(round.surface->Value(u + theta, v)) <= Precision::Confusion();
      }
    }
    if (same) {
      return candidate;
    }
  }
  return occ::handle<Geom_Surface>();
}

// The face of `own` (index `f`) with its seam moved away from the tool
// body (see the header), the whole of `own` rebuilt so; null where it
// cannot be. The seam goes to the middle of the widest range of angles the
// tool body and the face's holes leave free, or where `to` says so to the
// free angle nearest a quarter turn from the tool's mean direction, or
// between the corners of the face's outline (no tool body then: `tool` is
// null). Where it cannot be and `why` is given, `why` says why (for a
// trace). The last two are moves from the face's own edges, whose seams are
// told strictly (seam_edge()). Between the corners, a range that an edge of
// `kept_off` reaches the middle of is left out (mitcad#6955).
ShapePtr moved_in(const Shape& own, int f, const Shape& target, const Shape* tool, SeamTo to = SeamTo::Widest,
                  std::string* why = nullptr, const std::vector<TopoDS_Edge>& kept_off = {}) {
  const auto refuse = [why](const char* reason) {
    if (why != nullptr) {
      *why = reason;
    }
    return ShapePtr();
  };
  const TopoDS_Face face = TopoDS::Face(own.face(f).Oriented(TopAbs_FORWARD));
  // (A wall drafted before lies on its cone trimmed to one turn: the same
  // parameters, mitcad#6375.)
  const std::optional<Round> round = round_of(face, to == SeamTo::BetweenCorners);
  if (!round) {
    return refuse("its surface does not go round an axis");
  }
  std::string layout_why;
  const std::optional<Layout> layout = layout_of(face, to != SeamTo::Widest, why != nullptr ? &layout_why : nullptr);
  if (!layout) {
    if (why != nullptr) {
      *why = "its outline is not two loops round the axis (" + layout_why + ")";
    }
    return nullptr;
  }
  same_parameter(*layout);
  // The angles the tool body and the face's holes reach, and the loops'
  // vertices.
  Bnd_Box region;
  BRepBndLib::Add(face, region);
  region.Enlarge(kNearSeam);
  Reach reach;
  if (tool != nullptr && !mark_tool(*round, tool->occt(), region, reach)) {
    return refuse("the edges near it reach the axis");
  }
  for (const TopoDS_Wire& hole : layout->holes) {
    for (TopExp_Explorer it(hole, TopAbs_EDGE); it.More(); it.Next()) {
      if (!reach.along(*round, edge_points(TopoDS::Edge(it.Current())))) {
        return refuse("a hole of it reaches the axis");
      }
    }
  }
  std::vector<double> corners;
  for (const Loop& loop : layout->loops) {
    for (const TopoDS_Edge& edge : loop.edges) {
      for (TopExp_Explorer it(edge, TopAbs_VERTEX); it.More(); it.Next()) {
        if (const std::optional<double> a = round->angle(BRep_Tool::Pnt(TopoDS::Vertex(it.Current())))) {
          corners.push_back(*a);
        }
      }
    }
  }
  std::optional<double> theta;
  if (to == SeamTo::BetweenCorners) {
    for (const TopoDS_Edge& edge : kept_off) {
      if (!reach.along(*round, edge_points(edge))) {
        return refuse("an edge its seam is kept off reaches the axis");
      }
    }
    theta = between_corners(corners, reach);
  } else {
    for (const double a : corners) {
      reach.point(a);
    }
    if (to == SeamTo::QuarterTurn && tool != nullptr) {
      if (const std::optional<double> mean = mean_angle(*round, tool->occt())) {
        theta = reach.nearest_free(std::fmod(*mean + kTurn / 4.0, kTurn));
      }
    }
    if (!theta) {
      theta = reach.clearest();
    }
  }
  if (!theta) {
    return refuse("no angle is free");
  }
  if (why != nullptr) {
    *why = "the seam turned by " + std::to_string(*theta * 360.0 / kTurn) + " degrees";
  }
  // The surface turned by theta: turned(u, v) = surface(u + theta, v).
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const occ::handle<Geom_Surface> turned = turned_by(*round, *theta, v0, v1);
  if (turned.IsNull()) {
    return refuse("its surface cannot be turned");
  }
  // Where the loops cross the new seam: their edges split there.
  std::optional<Crossing> crossings[2];
  std::optional<Split> splits[2];
  for (std::size_t r = 0; r < 2; ++r) {
    crossings[r] = crossing_of(layout->loops[r], face, *theta);
    if (!crossings[r]) {
      return refuse("a loop does not cross the new seam's angle once");
    }
    splits[r] = split_at(layout->loops[r].edges[crossings[r]->index], crossings[r]->t);
    if (!splits[r]) {
      return refuse("a loop's edge cannot be split at the new seam");
    }
  }
  const double va = crossings[0]->uv.Y();
  const double vb = crossings[1]->uv.Y();
  if (std::abs(va - vb) <= Precision::PConfusion()) {
    return refuse("the loops cross the new seam at one height");
  }
  BRep_Builder builder;
  // The new seam: the turned surface's line at u = 0, from the lower of
  // the split vertices (in v) to the higher.
  const bool first_low = va < vb;
  const TopoDS_Vertex& low = first_low ? splits[0]->at : splits[1]->at;
  const TopoDS_Vertex& high = first_low ? splits[1]->at : splits[0]->at;
  // The vertices cover the seam's ends.
  for (const auto& [vertex, v] : {std::make_pair(low, std::min(va, vb)), std::make_pair(high, std::max(va, vb))}) {
    const double off = BRep_Tool::Pnt(vertex).Distance(round->at(*theta, v));
    if (off > BRep_Tool::Tolerance(vertex)) {
      builder.UpdateVertex(vertex, 1.5 * off);
    }
  }
  TopoDS_Edge seam;
  builder.MakeEdge(seam, turned->UIso(0.0), round->location, Precision::Confusion());
  builder.Range(seam, std::min(va, vb), std::max(va, vb));
  builder.Add(seam, low.Oriented(TopAbs_FORWARD));
  builder.Add(seam, high.Oriented(TopAbs_REVERSED));
  // Clear of the tool body and of the face's holes along its whole length.
  if (tool != nullptr) {
    BRepExtrema_DistShapeShape distance(seam, tool->occt());
    if (!distance.IsDone() || (distance.NbSolution() > 0 && distance.Value() <= kNearSeam)) {
      return refuse("the new seam comes near the edges");
    }
  }
  for (const TopoDS_Wire& hole : layout->holes) {
    BRepExtrema_DistShapeShape distance(seam, hole);
    if (!distance.IsDone() || (distance.NbSolution() > 0 && distance.Value() <= kNearSeam)) {
      return refuse("the new seam comes near a hole");
    }
  }
  // The face on the turned surface: the first loop from its split vertex
  // round to it, the seam up to the second loop's (forward where the first
  // is the lower), the second loop round, the seam back. The first loop
  // runs from u = 0 to a turn where it goes up in u, so the seam's side it
  // reaches lies at a turn, and the other side at 0.
  TopoDS_Face made;
  builder.MakeFace(made, turned, round->location, BRep_Tool::Tolerance(face));
  const std::vector<TopoDS_Edge> first = arranged(layout->loops[0], crossings[0]->index, *splits[0]);
  const std::vector<TopoDS_Edge> second = arranged(layout->loops[1], crossings[1]->index, *splits[1]);
  for (const std::vector<TopoDS_Edge>* edges : {&first, &second}) {
    for (const TopoDS_Edge& edge : *edges) {
      if (!move_pcurve(edge, face, made, *theta)) {
        return refuse("an edge's curve on the face cannot be moved");
      }
    }
  }
  for (const TopoDS_Wire& hole : layout->holes) {
    for (TopExp_Explorer it(hole, TopAbs_EDGE); it.More(); it.Next()) {
      if (!move_pcurve(TopoDS::Edge(it.Current()), face, made, *theta)) {
        return refuse("a hole's curve on the face cannot be moved");
      }
    }
  }
  const double reached = layout->loops[0].direction > 0 ? kTurn : 0.0;
  const double left = kTurn - reached;
  // The side the outline runs up (from the lower vertex to the higher) is
  // the seam's forward use.
  const double forward_u = first_low ? reached : left;
  const double reversed_u = first_low ? left : reached;
  const occ::handle<Geom2d_Line> forward_line = new Geom2d_Line(gp_Pnt2d(forward_u, 0.0), gp_Dir2d(0.0, 1.0));
  const occ::handle<Geom2d_Line> reversed_line = new Geom2d_Line(gp_Pnt2d(reversed_u, 0.0), gp_Dir2d(0.0, 1.0));
  builder.UpdateEdge(seam, forward_line, reversed_line, made, Precision::Confusion());
  builder.Range(seam, std::min(va, vb), std::max(va, vb));
  builder.SameParameter(seam, true);
  builder.SameRange(seam, true);
  TopoDS_Wire outline;
  builder.MakeWire(outline);
  for (const TopoDS_Edge& edge : first) {
    builder.Add(outline, edge);
  }
  builder.Add(outline, seam.Oriented(first_low ? TopAbs_FORWARD : TopAbs_REVERSED));
  for (const TopoDS_Edge& edge : second) {
    builder.Add(outline, edge);
  }
  builder.Add(outline, seam.Oriented(first_low ? TopAbs_REVERSED : TopAbs_FORWARD));
  outline.Closed(true);
  builder.Add(made, outline);
  for (const TopoDS_Wire& hole : layout->holes) {
    builder.Add(made, hole);
  }
  if (!BRepCheck_Analyzer(made, true, true).IsValid()) {
    return refuse("the rebuilt face is invalid");
  }
  // The face replaced, and the split edges by their pieces wherever else
  // they bound a face.
  const occ::handle<ShapeBuild_ReShape> reshape = new ShapeBuild_ReShape;
  for (std::size_t r = 0; r < 2; ++r) {
    const TopoDS_Edge& crossed = layout->loops[r].edges[crossings[r]->index];
    TopoDS_Compound pieces;
    builder.MakeCompound(pieces);
    builder.Add(pieces, splits[r]->before);
    builder.Add(pieces, splits[r]->after);
    reshape->Replace(crossed.Oriented(TopAbs_FORWARD), pieces);
  }
  made.Orientation(TopAbs_FORWARD);
  reshape->Replace(face, made);
  const TopoDS_Shape result = reshape->Apply(own.occt());
  if (result.IsNull() || !BRepCheck_Analyzer(result, true, true).IsValid()) {
    return refuse("the rebuilt body is invalid");
  }
  FaceNamer namer(result);
  namer.carry(*reshape->History(), own);
  namer.finish();
  namer.set_valid(true); // checked above
  namer.set_unified(target.unified());
  ShapePtr out = namer.shape();
  if (out->face_count() != target.face_count()) {
    return refuse("the rebuilt body has another number of faces");
  }
  out->copy_notes(target);
  return out;
}

// The faces of `target` that go round an axis with a seam edge the tool
// body comes within kNearSeam of, by index.
std::vector<int> seams_near(const Shape& target, const Shape& tool) {
  std::vector<int> found;
  Bnd_Box tool_box;
  BRepBndLib::Add(tool.occt(), tool_box);
  if (tool_box.IsVoid()) {
    return found;
  }
  tool_box.Enlarge(kNearSeam);
  for (int f = 0; f < target.face_count(); ++f) {
    const TopoDS_Face& face = target.face(f);
    Bnd_Box face_box;
    BRepBndLib::Add(face, face_box);
    if (face_box.IsOut(tool_box) || !round_of(face)) {
      continue;
    }
    bool reached = false;
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More() && !reached; it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (!seam_edge(edge, face, false)) {
        continue;
      }
      BRepExtrema_DistShapeShape distance(edge, tool.occt());
      reached = distance.IsDone() && distance.NbSolution() > 0 && distance.Value() <= kNearSeam;
    }
    if (reached) {
      found.push_back(f);
    }
  }
  return found;
}

} // namespace

ShapePtr seams_moved_from(const Shape& target, const Shape& tool) {
  ShapePtr current;
  const Shape* at = &target;
  // One face at a time: the next is looked for on the body with the seams
  // moved so far, whose faces are numbered as the target's.
  for (int round = 0; round < kMostFaces; ++round) {
    ShapePtr next;
    try {
      OCC_CATCH_SIGNALS
      for (const int f : seams_near(*at, tool)) {
        // On a copy whose edges have p-curves of their own: the rebuilt
        // face's edges get p-curves on its surface, and edges whose flags
        // say their p-curves are parameterized otherwise get new ones.
        const ShapePtr own = working_copy(*at);
        own_pcurves(own->occt());
        next = moved_in(*own, f, *at, &tool);
        if (next) {
          break;
        }
      }
    } catch (const Standard_Failure&) {
      next = nullptr;
    }
    if (!next) {
      break;
    }
    current = next;
    at = current.get();
  }
  return current;
}

ShapePtr seams_moved_from_lone_edges(const Shape& body) {
  // How far (mm) a point of an edge may lie from the seam's line and still
  // count as on it: the boolean leaves the cut's edge on the line itself.
  constexpr double kOnLine = 1e-4;
  // How far along the axis (mm) such an edge must run: ten times as far as
  // its points may lie off the line (mitcad#4918).
  constexpr double kAlongLine = 10.0 * kOnLine;
  BRep_Builder builder;
  TopoDS_Compound lone;
  builder.MakeCompound(lone);
  int found = 0;
  try {
    OCC_CATCH_SIGNALS
    fail_occt_allocation_if_asked("seam move");
    for (int f = 0; f < body.face_count(); ++f) {
      const TopoDS_Face face = TopoDS::Face(body.face(f).Oriented(TopAbs_FORWARD));
      const std::optional<Round> round = round_of(face);
      if (!round) {
        continue;
      }
      bool seam = false;
      for (TopExp_Explorer it(face, TopAbs_EDGE); it.More() && !seam; it.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
        seam = seam_edge(edge, face, false);
      }
      if (!seam) {
        continue;
      }
      for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
        if (BRep_Tool::Degenerated(edge) || seam_edge(edge, face, false)) {
          continue;
        }
        // Every point of the edge off the axis on the line at u = 0, which
        // is the seam's (round_of: a point's angle is its u).
        int counted = 0;
        bool along = true;
        // (mitcad#4918) How far the edge runs along the axis: an edge along
        // the line, not a speck of an edge across it. A boss whose rim
        // touches a closed side at the side's closing point keeps, of its
        // foot circle, an arc under a tenth of a micrometre long from its
        // seam's end to that point: every point of it lies within kOnLine
        // of the line, and the boss's seam was turned to the far side for
        // it; the kernel's Rounded wall of that body came out invalid, of
        // the body as it is valid.
        double low = std::numeric_limits<double>::max();
        double high = std::numeric_limits<double>::lowest();
        for (const gp_Pnt& point : edge_points(edge)) {
          const std::optional<double> a = round->angle(point);
          if (!a) {
            continue;
          }
          const gp_Pnt local =
              round->location.IsIdentity() ? point : point.Transformed(round->location.Transformation().Inverted());
          const double off = std::min(*a, kTurn - *a) * round->radial(local).Magnitude();
          if (off > kOnLine) {
            along = false;
            break;
          }
          const double height = gp_Vec(round->axis.Location(), local).Dot(gp_Vec(round->axis.Direction()));
          low = std::min(low, height);
          high = std::max(high, height);
          ++counted;
        }
        if (along && counted >= 2 && high - low > kAlongLine) {
          builder.Add(lone, edge);
          ++found;
        }
      }
    }
  } catch (const Standard_Failure&) {
    return nullptr;
  }
  if (found == 0) {
    return nullptr;
  }
  return seams_moved_from(body, Shape(lone));
}

namespace {

// (mitcad#4662) The edges of the body's face `f` (when it goes once round an
// axis and has a seam) that come within `distance` of its seam: an edge
// sharing no vertex with the seam that comes so near it, and an edge
// joining two pieces of a seam that a cut-out splits; of an edge that
// comes near only at one end (of the ends not on the seam), that end
// alone, as a vertex: the edge's far part is no part of what is near (a
// rim edge from a notch's corner just beside the seam runs round the
// whole axis to the notch's other corner). A null shape where there are
// none. `about` gets a line on the face for a trace.
TopoDS_Shape edges_near_seam(const Shape& body, int f, double distance, std::string& about) {
  const TopoDS_Face face = TopoDS::Face(body.face(f).Oriented(TopAbs_FORWARD));
  {
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    about = "face " + std::to_string(f) + " (" + (surface.IsNull() ? "no surface" : surface->DynamicType()->Name()) +
            ")";
  }
  if (!round_of(face)) {
    about += ": not round an axis";
    return TopoDS_Shape();
  }
  ShapeMap edges;
  TopExp::MapShapes(face, TopAbs_EDGE, edges);
  BRep_Builder builder;
  TopoDS_Compound seams;
  builder.MakeCompound(seams);
  std::vector<TopoDS_Edge> seam_edges;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.FindKey(i));
    if (is_seam(edge, face)) {
      seam_edges.push_back(edge);
      builder.Add(seams, edge);
    }
  }
  about += ": " + std::to_string(seam_edges.size()) + " seam edges of " + std::to_string(edges.Extent());
  if (seam_edges.empty()) {
    return TopoDS_Shape();
  }
  // The piece of the seam a vertex ends, or -1.
  const auto piece_of = [&](const TopoDS_Vertex& vertex) {
    for (std::size_t s = 0; s < seam_edges.size(); ++s) {
      for (TopExp_Explorer it(seam_edges[s], TopAbs_VERTEX); it.More(); it.Next()) {
        if (it.Current().IsSame(vertex)) {
          return static_cast<int>(s);
        }
      }
    }
    return -1;
  };
  const auto within = [&](const TopoDS_Shape& shape) {
    BRepExtrema_DistShapeShape measured(shape, seams);
    return measured.IsDone() && measured.NbSolution() > 0 && measured.Value() <= distance;
  };
  TopoDS_Compound found;
  builder.MakeCompound(found);
  int count = 0;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.FindKey(i));
    if (BRep_Tool::Degenerated(edge) || is_seam(edge, face)) {
      continue;
    }
    TopoDS_Vertex v0;
    TopoDS_Vertex v1;
    TopExp::Vertices(edge, v0, v1);
    if (v0.IsNull() || v1.IsNull()) {
      continue;
    }
    const int p0 = piece_of(v0);
    const int p1 = piece_of(v1);
    bool reached = false;
    if (p0 < 0 && p1 < 0) {
      // Both ends off the seam: the edge where it comes near it; but where
      // an end of it is what comes near, only that end (a rim edge that
      // ends at a notch's corner beside the seam runs on all round the
      // axis, and its whole length would leave the moved seam no angle).
      if (within(edge)) {
        const bool near0 = within(v0);
        const bool near1 = within(v1);
        if (near0 != near1) {
          builder.Add(found, near0 ? v0 : v1);
          ++count;
          continue;
        }
        reached = true;
      }
    } else if (p0 >= 0 && p1 >= 0) {
      reached = p0 != p1;
    } else if (within(p0 < 0 ? v0 : v1)) {
      // Its other end comes near the seam: that end.
      builder.Add(found, p0 < 0 ? v0 : v1);
      ++count;
      continue;
    }
    if (reached) {
      builder.Add(found, edge);
      ++count;
    }
  }
  about += ", " + std::to_string(count) + " near it";
  if (count == 0) {
    return TopoDS_Shape();
  }
  return found;
}

using Ancestors =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// Whether the two lists hold the same two faces.
bool same_two_faces(const NCollection_List<TopoDS_Shape>& a, const NCollection_List<TopoDS_Shape>& b) {
  if (a.Extent() != 2 || b.Extent() != 2 || a.First().IsSame(a.Last())) {
    return false;
  }
  return (a.First().IsSame(b.First()) && a.Last().IsSame(b.Last())) ||
         (a.First().IsSame(b.Last()) && a.Last().IsSame(b.First()));
}

// (mitcad#6375) `shape` with the faces of each of its shells in the order
// of `faces`: the same faces, edges and vertices, only the shells and what
// holds them are new.
TopoDS_Shape with_faces_in_order(const TopoDS_Shape& shape, const ShapeMap& faces) {
  if (shape.ShapeType() > TopAbs_SHELL) {
    return shape;
  }
  std::vector<TopoDS_Shape> parts;
  for (TopoDS_Iterator it(shape, false); it.More(); it.Next()) {
    parts.push_back(with_faces_in_order(it.Value(), faces));
  }
  if (shape.ShapeType() == TopAbs_SHELL) {
    std::stable_sort(parts.begin(), parts.end(), [&faces](const TopoDS_Shape& a, const TopoDS_Shape& b) {
      return faces.FindIndex(a) < faces.FindIndex(b);
    });
  }
  TopoDS_Shape made = shape.EmptyCopied();
  made.Orientation(TopAbs_FORWARD);
  BRep_Builder builder;
  for (const TopoDS_Shape& part : parts) {
    builder.Add(made, part);
  }
  made.Closed(shape.Closed());
  made.Orientation(shape.Orientation());
  return made;
}

// (mitcad#6375) `joined` (what an operation with this history made of
// `body`) with its faces in the order of the body's faces they were made
// from; null where a face of the body has no single image in it.
TopoDS_Shape in_order_of(const TopoDS_Shape& joined, const Shape& body, const BRepTools_History& history) {
  ShapeMap made;
  TopExp::MapShapes(joined, TopAbs_FACE, made);
  ShapeMap order;
  for (int i = 0; i < body.face_count(); ++i) {
    const NCollection_List<TopoDS_Shape>& images = history.Modified(body.face(i));
    if (images.Extent() > 1) {
      return TopoDS_Shape();
    }
    const TopoDS_Shape image = images.IsEmpty() ? TopoDS_Shape(body.face(i)) : images.First();
    if (!made.Contains(image)) {
      return TopoDS_Shape();
    }
    order.Add(image);
  }
  if (order.Extent() != made.Extent()) {
    return TopoDS_Shape();
  }
  return with_faces_in_order(joined, order);
}

// (mitcad#4662) `moved` (a body whose face had its seam moved) with the
// edges joined that meet at `ends` (the old seam's vertices), where two
// edges between the same two faces meet there and continue each other
// (OCCT's ShapeUpgrade_UnifySameDomain on edges, splines concatenated,
// every other vertex kept); `moved` itself where none is joined or the
// joined body is not valid. With the seam gone, such a vertex only splits
// the rim: beside a notch it leaves a rim edge shorter than the wall
// between it and the notch's corner, which the kernel's offset of the
// notch's wall swallows, and the closed offset failed on it as it failed
// with the seam there. The same body with the seam built elsewhere has
// one rim edge there. `about` says what was done, for a trace. The join
// rebuilds the shell from neighbour to neighbour (OCCT's ShapeFix_Shell),
// so its faces come in another order than `moved`'s; with `in_order` they
// are put back into it (mitcad#6375).
ShapePtr joined_at(const ShapePtr& moved, const std::vector<TopoDS_Vertex>& ends, std::string& about,
                   bool in_order = false) {
  const TopoDS_Shape& shape = moved->occt();
  Ancestors vertex_edges;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, vertex_edges);
  Ancestors edge_faces;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> keep;
  int joining = 0;
  for (int v = 1; v <= vertex_edges.Extent(); ++v) {
    const TopoDS_Shape& vertex = vertex_edges.FindKey(v);
    bool join = std::any_of(ends.begin(), ends.end(), [&](const TopoDS_Vertex& end) { return end.IsSame(vertex); });
    if (join) {
      const NCollection_List<TopoDS_Shape>& edges = vertex_edges(v);
      join = edges.Extent() == 2 && !edges.First().IsSame(edges.Last()) &&
             !BRep_Tool::Degenerated(TopoDS::Edge(edges.First())) &&
             !BRep_Tool::Degenerated(TopoDS::Edge(edges.Last()));
      if (join) {
        const NCollection_List<TopoDS_Shape>* a = edge_faces.Seek(edges.First());
        const NCollection_List<TopoDS_Shape>* b = edge_faces.Seek(edges.Last());
        join = a != nullptr && b != nullptr && same_two_faces(*a, *b);
      }
    }
    if (join) {
      ++joining;
    } else {
      keep.Add(vertex);
    }
  }
  if (joining == 0) {
    about += "; no edges to join at the old seam's ends";
    return moved;
  }
  ShapeUpgrade_UnifySameDomain unify(shape, true, false, true);
  unify.KeepShapes(keep);
  unify.Build();
  TopoDS_Shape joined = unify.Shape();
  ShapeMap before;
  TopExp::MapShapes(shape, TopAbs_EDGE, before);
  ShapeMap after;
  if (!joined.IsNull()) {
    TopExp::MapShapes(joined, TopAbs_EDGE, after);
  }
  if (joined.IsNull() || after.Extent() == before.Extent() || !is_valid(joined)) {
    about += "; the edges at the old seam's ends not joined";
    return moved;
  }
  if (in_order) {
    joined = in_order_of(joined, *moved, *unify.History());
    if (joined.IsNull()) {
      about += "; the edges at the old seam's ends not joined (a face has no single image)";
      return moved;
    }
  }
  FaceNamer namer(joined);
  namer.carry(*unify.History(), *moved);
  namer.finish();
  namer.set_valid(true); // checked above
  namer.set_unified(moved->unified());
  ShapePtr out = namer.shape();
  if (out->face_count() != moved->face_count()) {
    about += "; the edges at the old seam's ends not joined (the faces changed)";
    return moved;
  }
  out->copy_notes(*moved);
  about += "; " + std::to_string(before.Extent() - after.Extent()) + " edges joined at the old seam's ends";
  return out;
}

// (mitcad#4662) How far (mm) a point of an edge may lie from a surface's
// line at u = 0 and still count as on it.
constexpr double kOnSeamLine = 1e-4;

// Whether two faces lie on one surface: the same surface at the same
// location.
bool on_one_surface(const TopoDS_Face& a, const TopoDS_Face& b) {
  TopLoc_Location at_a;
  TopLoc_Location at_b;
  const occ::handle<Geom_Surface>& one = BRep_Tool::Surface(a, at_a);
  const occ::handle<Geom_Surface>& other = BRep_Tool::Surface(b, at_b);
  return !one.IsNull() && one == other && at_a.IsEqual(at_b);
}

// The vertices of the face's seam edges.
std::vector<TopoDS_Vertex> seam_ends(const TopoDS_Face& face) {
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  std::vector<TopoDS_Vertex> ends;
  for (TopExp_Explorer e(forward, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    if (!is_seam(edge, forward)) {
      continue;
    }
    for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
      ends.push_back(TopoDS::Vertex(v.Current()));
    }
  }
  return ends;
}

bool has_seam(const TopoDS_Face& face) {
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    if (is_seam(TopoDS::Edge(it.Current()), face)) {
      return true;
    }
  }
  return false;
}

// Whether every point of `edge` off the axis lies on the line at u = 0 of
// `round`'s surface.
bool along_seam_line(const Round& round, const TopoDS_Edge& edge) {
  int counted = 0;
  for (const gp_Pnt& point : edge_points(edge)) {
    const std::optional<double> a = round.angle(point);
    if (!a) {
      continue;
    }
    const gp_Pnt local =
        round.location.IsIdentity() ? point : point.Transformed(round.location.Transformation().Inverted());
    if (std::min(*a, kTurn - *a) * round.radial(local).Magnitude() > kOnSeamLine) {
      return false;
    }
    ++counted;
  }
  return counted >= 2;
}

// (mitcad#4662) `own` (a working copy of `target` with p-curves of its
// own, whose edges this gives p-curves on the new face) with the first two
// faces made one that lie on one surface round an axis, have no seam, the
// same orientation, and meet only along the surface's line at u = 0: the
// surface's period split them there, not an edge of the design. Offset
// Face's cell, cut by a notch through its whole height beside the torus's
// seam, leaves its band so: a face that goes round all but the notch and a
// strip between the notch and the line, narrower than the wall (0.1 mm),
// which the closed offset swallows; the same body built with its seam a
// quarter turn away has the one face. The face is rebuilt on the surface
// turned to an angle neither face reaches (the notch's), the edges they
// share left out, and the edges that met at those edges' ends joined
// where two between the same two faces meet there (joined_at). Null where
// there is no such pair or the merge fails; `about` says what was done.
ShapePtr merged_at_seam_line(const Shape& own, const Shape& target, std::string& about) {
  const TopoDS_Shape& shape = own.occt();
  Ancestors edge_faces;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  BRep_Builder builder;
  for (int e = 1; e <= edge_faces.Extent(); ++e) {
    const NCollection_List<TopoDS_Shape>& faces = edge_faces(e);
    if (faces.Extent() != 2) {
      continue;
    }
    const TopoDS_Face a = TopoDS::Face(faces.First());
    const TopoDS_Face b = TopoDS::Face(faces.Last());
    if (a.IsSame(b) || a.Orientation() != b.Orientation() || !on_one_surface(a, b)) {
      continue;
    }
    const TopoDS_Face af = TopoDS::Face(a.Oriented(TopAbs_FORWARD));
    const TopoDS_Face bf = TopoDS::Face(b.Oriented(TopAbs_FORWARD));
    const std::optional<Round> round = round_of(af);
    if (!round || has_seam(af) || has_seam(bf)) {
      continue;
    }
    // Every edge the two faces share, along the line.
    ShapeMap shared;
    std::vector<TopoDS_Vertex> ends;
    bool along = true;
    for (int k = 1; k <= edge_faces.Extent() && along; ++k) {
      if (!same_two_faces(edge_faces(k), faces)) {
        continue;
      }
      const TopoDS_Edge& edge = TopoDS::Edge(edge_faces.FindKey(k));
      along = along_seam_line(*round, edge);
      shared.Add(edge);
      for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
        ends.push_back(TopoDS::Vertex(v.Current()));
      }
    }
    if (!along) {
      continue;
    }
    about = "two faces on one surface split at its seam's line";
    const auto refuse = [&about](const char* reason) {
      about += std::string(": not merged: ") + reason;
      return ShapePtr();
    };
    // Their other edges, each with the face whose p-curve it takes.
    std::vector<TopoDS_Edge> kept;
    std::vector<TopoDS_Face> from;
    for (const TopoDS_Face& face : {af, bf}) {
      for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
        if (shared.Contains(it.Current())) {
          continue;
        }
        if (BRep_Tool::Degenerated(TopoDS::Edge(it.Current()))) {
          return refuse("a degenerate edge");
        }
        kept.push_back(TopoDS::Edge(it.Current()));
        from.push_back(face);
      }
    }
    // An angle neither face reaches, where the new face's surface starts.
    Bnd_Box region;
    BRepBndLib::Add(af, region);
    BRepBndLib::Add(bf, region);
    region.Enlarge(kNearSeam);
    TopoDS_Compound both;
    builder.MakeCompound(both);
    builder.Add(both, af);
    builder.Add(both, bf);
    Reach reach;
    if (!mark_tool(*round, both, region, reach)) {
      return refuse("they reach the axis");
    }
    const std::optional<double> theta = reach.clearest(0);
    if (!theta) {
      return refuse("they go all round");
    }
    double v0 = 0.0;
    double v1 = 0.0;
    for (const TopoDS_Face& face : {af, bf}) {
      double fu0 = 0.0;
      double fu1 = 0.0;
      double fv0 = 0.0;
      double fv1 = 0.0;
      BRepTools::UVBounds(face, fu0, fu1, fv0, fv1);
      v0 = face.IsSame(af) ? fv0 : std::min(v0, fv0);
      v1 = face.IsSame(af) ? fv1 : std::max(v1, fv1);
    }
    const occ::handle<Geom_Surface> turned = turned_by(*round, *theta, v0, v1);
    if (turned.IsNull()) {
      return refuse("the surface cannot be turned");
    }
    TopoDS_Face made;
    builder.MakeFace(made, turned, round->location, std::max(BRep_Tool::Tolerance(af), BRep_Tool::Tolerance(bf)));
    for (std::size_t i = 0; i < kept.size(); ++i) {
      if (!move_pcurve(kept[i], from[i], made, *theta)) {
        return refuse("an edge's curve on the face cannot be moved");
      }
    }
    const std::optional<std::vector<std::vector<TopoDS_Edge>>> wires = chains_of(kept);
    if (!wires) {
      return refuse("their other edges do not close end to end");
    }
    for (const std::vector<TopoDS_Edge>& edges : *wires) {
      TopoDS_Wire wire;
      builder.MakeWire(wire);
      for (const TopoDS_Edge& edge : edges) {
        builder.Add(wire, edge);
      }
      wire.Closed(true);
      builder.Add(made, wire);
    }
    if (!BRepCheck_Analyzer(made, true, true).IsValid()) {
      return refuse("the merged face is invalid");
    }
    made.Orientation(TopAbs_FORWARD);
    const occ::handle<ShapeBuild_ReShape> reshape = new ShapeBuild_ReShape;
    reshape->Replace(af, made);
    reshape->Remove(bf);
    const TopoDS_Shape result = reshape->Apply(shape);
    if (result.IsNull() || !BRepCheck_Analyzer(result, true, true).IsValid()) {
      return refuse("the body with them merged is invalid");
    }
    FaceNamer namer(result);
    namer.carry(*reshape->History(), own);
    // The strip's names go with it into the merged face.
    for (int f = 0; f < own.face_count(); ++f) {
      if (own.face(f).IsSame(b)) {
        namer.add(made, own.face_names(f), -1);
      }
    }
    namer.finish();
    namer.set_valid(true); // checked above
    namer.set_unified(target.unified());
    ShapePtr out = namer.shape();
    if (out->face_count() + 1 != target.face_count()) {
      return refuse("the body with them merged has another number of faces");
    }
    out->copy_notes(target);
    about += ": merged on the surface turned by " + std::to_string(*theta * 360.0 / kTurn) + " degrees";
    return joined_at(out, ends, about);
  }
  return nullptr;
}

} // namespace

ShapePtr seams_moved_from_near_edges(const Shape& body, double distance, std::string* trace) {
  if (!(distance > 0.0)) {
    return nullptr;
  }
  ShapePtr current;
  const Shape* at = &body;
  // First the faces that the surface's period alone split at its seam's
  // line made one, a pair at a time.
  for (int round = 0; round < kMostFaces; ++round) {
    std::string about;
    ShapePtr merged;
    try {
      OCC_CATCH_SIGNALS
      const ShapePtr own = working_copy(*at);
      own_pcurves(own->occt());
      merged = merged_at_seam_line(*own, *at, about);
    } catch (const Standard_Failure& failure) {
      about += std::string("; the kernel failed: ") + failure.what();
      merged = nullptr;
    }
    if (trace != nullptr && !about.empty()) {
      *trace += "seam line: round " + std::to_string(round) + ", " + about + "\n";
    }
    if (!merged) {
      break;
    }
    current = merged;
    at = current.get();
  }
  // One face at a time, as seams_moved_from does.
  for (int round = 0; round < kMostFaces; ++round) {
    ShapePtr next;
    try {
      OCC_CATCH_SIGNALS
      for (int f = 0; f < at->face_count() && !next; ++f) {
        std::string about;
        const TopoDS_Shape reaching = edges_near_seam(*at, f, distance, about);
        if (!reaching.IsNull()) {
          const ShapePtr own = working_copy(*at);
          own_pcurves(own->occt());
          // The old seam's vertices (of the copy, which the moved body
          // keeps).
          const std::vector<TopoDS_Vertex> ends = seam_ends(own->face(f));
          std::string why;
          const Shape close_edges(reaching);
          next = moved_in(*own, f, *at, &close_edges, SeamTo::QuarterTurn, &why);
          about += next ? std::string("; ") + why : "; not moved: " + why;
          if (next) {
            next = joined_at(next, ends, about);
          }
        }
        if (trace != nullptr) {
          *trace += "seam move: round " + std::to_string(round) + ", " + about + "\n";
        }
      }
    } catch (const Standard_Failure& failure) {
      if (trace != nullptr) {
        *trace += std::string("seam move: the kernel failed: ") + failure.what() + "\n";
      }
      next = nullptr;
    }
    if (!next) {
      break;
    }
    current = next;
    at = current.get();
  }
  return current;
}

CorneredSeams seams_at_corners(const Shape& body, const std::vector<int>& faces) {
  CorneredSeams found;
  std::set<int> beside;
  try {
    OCC_CATCH_SIGNALS
    for (const int f : faces) {
      if (!round_of(TopoDS::Face(body.face(f).Oriented(TopAbs_FORWARD)), true)) {
        continue;
      }
      bool cornered = false;
      for (const TopoDS_Vertex& end : seam_ends(body.face(f))) {
        const int vertex = body.vertex_index(end);
        if (vertex < 0) {
          continue;
        }
        std::set<int> others(body.vertex_faces(vertex).begin(), body.vertex_faces(vertex).end());
        others.erase(f);
        // One other face: the one across the rim, which runs on past the
        // seam's end. More: a corner.
        if (others.size() > 1) {
          cornered = true;
          beside.insert(others.begin(), others.end());
        }
      }
      if (cornered) {
        found.faces.push_back(f);
      }
    }
  } catch (const Standard_Failure&) {
    return CorneredSeams();
  }
  found.beside.assign(beside.begin(), beside.end());
  return found;
}

namespace {

// The edges of the body's face `f` that a face of `beside` other than it
// uses too (mitcad#6955).
std::vector<TopoDS_Edge> edges_shared(const Shape& body, int f, const std::vector<int>& beside) {
  ShapeMap theirs;
  for (const int other : beside) {
    if (other != f) {
      TopExp::MapShapes(body.face(other), TopAbs_EDGE, theirs);
    }
  }
  ShapeMap own;
  TopExp::MapShapes(body.face(f), TopAbs_EDGE, own);
  std::vector<TopoDS_Edge> shared;
  for (int i = 1; i <= own.Extent(); ++i) {
    if (theirs.Contains(own(i))) {
      shared.push_back(TopoDS::Edge(own(i)));
    }
  }
  return shared;
}

// The body with the seam of each of `faces` moved to the middle of the
// widest range between two corners of its outline that no edge it shares
// with a face of `beside` reaches, and the edges joined that met at the old
// seam's ends (seams_moved_off_corners and seams_moved_off_edges_beside).
ShapePtr moved_between_corners(const Shape& body, const std::vector<int>& faces, const std::vector<int>& beside,
                               std::string* trace) {
  ShapePtr current;
  const Shape* at = &body;
  for (const int f : faces) {
    ShapePtr next;
    std::string about = "face " + std::to_string(f);
    try {
      OCC_CATCH_SIGNALS
      // On a copy, as seams_moved_from does; the moved body's faces are
      // numbered as the body's.
      const ShapePtr own = working_copy(*at);
      own_pcurves(own->occt());
      const std::vector<TopoDS_Vertex> ends = seam_ends(own->face(f));
      std::string why;
      next = moved_in(*own, f, *at, nullptr, SeamTo::BetweenCorners, &why, edges_shared(*own, f, beside));
      about += (next ? ": " : ": not moved: ") + why;
      if (next) {
        next = joined_at(next, ends, about, true);
      }
    } catch (const Standard_Failure& failure) {
      about += std::string(": the kernel failed: ") + failure.what();
      next = nullptr;
    }
    // Every face under its old number, by its name (or a piece of it: names
    // that several faces of the body share are numbered on the moved one).
    for (int i = 0; next && i < body.face_count(); ++i) {
      const std::string name = primary_name(body, i);
      if (!name.empty() && !face_matches(next->face_names(i), name)) {
        about += "; the faces' order changed";
        next = nullptr;
      }
    }
    if (trace != nullptr) {
      *trace += (trace->empty() ? "" : "; ") + about;
    }
    if (next) {
      current = next;
      at = current.get();
    }
  }
  return current;
}

} // namespace

ShapePtr seams_moved_off_corners(const Shape& body, const std::vector<int>& faces, std::string* trace) {
  return moved_between_corners(body, seams_at_corners(body, faces).faces, {}, trace);
}

ShapePtr seams_moved_off_edges_beside(const Shape& body, const std::vector<int>& faces,
                                      const std::vector<int>& beside, std::string* trace) {
  return moved_between_corners(body, faces, beside, trace);
}

namespace {

// (mitcad#5417) How far (radians) inside a face's range of u the surface's
// line at a whole turn must lie for the face to lie across it: a face whose
// edge only touches the line keeps it.
constexpr double kAcrossLine = 1e-6;

// (mitcad#5417) The middle of the face's range of u where the face (forward)
// lies on its surface round an axis across the line at a whole turn without
// going round the axis: none of its edges a seam or degenerate, its range of
// u narrower than a turn, a whole turn inside it. None for any other face;
// `why` then says why not (for a trace).
std::optional<double> across_line(const TopoDS_Face& face, std::string* why = nullptr) {
  int edges = 0;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    ++edges;
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face)) {
      if (why != nullptr) {
        *why = BRep_Tool::Degenerated(edge) ? "a degenerate edge" : "a seam edge";
      }
      return std::nullopt;
    }
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const std::string range = std::to_string(edges) + " edges, u " + std::to_string(u0) + " to " + std::to_string(u1);
  if (!(u1 - u0 < kTurn - 2.0 * kAcrossLine)) {
    if (why != nullptr) {
      *why = "goes round the axis: " + range;
    }
    return std::nullopt;
  }
  const double line = kTurn * std::ceil((u0 + kAcrossLine) / kTurn);
  if (line >= u1 - kAcrossLine) {
    if (why != nullptr) {
      *why = "beside the line: " + range;
    }
    return std::nullopt;
  }
  if (why != nullptr) {
    *why = "across the line: " + range;
  }
  return 0.5 * (u0 + u1);
}

// (mitcad#5417) The face (forward, of a working copy) rebuilt on its surface
// turned by `theta` about the axis: its wires as they are, each edge given a
// curve on the new face, its curve on `face` moved by -theta (the same for
// every edge, so the loops stay closed). Null where it cannot be or the new
// face is not valid; `why` then says why (for a trace).
TopoDS_Face turned_patch(const TopoDS_Face& face, const Round& round, double theta, std::string& why) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const occ::handle<Geom_Surface> turned = turned_by(round, theta, v0, v1);
  if (turned.IsNull()) {
    why = "the surface could not be turned";
    return TopoDS_Face();
  }
  BRep_Builder builder;
  TopoDS_Face made;
  builder.MakeFace(made, turned, round.location, BRep_Tool::Tolerance(face));
  for (TopoDS_Iterator wires(face); wires.More(); wires.Next()) {
    // A face with a lone vertex or edge inside is left as it is.
    if (wires.Value().ShapeType() != TopAbs_WIRE) {
      why = "a lone vertex or edge inside";
      return TopoDS_Face();
    }
    for (TopExp_Explorer it(wires.Value(), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
      if (pcurve.IsNull()) {
        why = "an edge without a curve on the face";
        return TopoDS_Face();
      }
      const occ::handle<Geom2d_Curve> moved =
          occ::down_cast<Geom2d_Curve>(pcurve->Translated(gp_Vec2d(-theta, 0.0)));
      if (moved.IsNull()) {
        why = "an edge's curve on the face could not be moved";
        return TopoDS_Face();
      }
      builder.UpdateEdge(edge, moved, made, BRep_Tool::Tolerance(edge));
    }
    builder.Add(made, wires.Value());
  }
  if (!BRepCheck_Analyzer(made, true, true).IsValid()) {
    why = "the turned face is not valid";
    return TopoDS_Face();
  }
  why = "turned by " + std::to_string(theta * 360.0 / kTurn) + " degrees";
  return made;
}

} // namespace

ShapePtr patches_turned_off_seams(const Shape& body) {
  try {
    OCC_CATCH_SIGNALS
    // The faces across their surface's line, looked for on the body itself
    // (nothing is written into it).
    const bool tracing = seam_turn_tracing();
    std::vector<int> found;
    for (int f = 0; f < body.face_count(); ++f) {
      const TopoDS_Face face = TopoDS::Face(body.face(f).Oriented(TopAbs_FORWARD));
      const bool round = round_of(face, true).has_value();
      std::string why = "not round an axis";
      if (round && across_line(face, &why)) {
        found.push_back(f);
      }
      if (tracing) {
        const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
        const std::string kind = surface.IsNull() ? std::string("no surface") : surface->DynamicType()->Name();
        seam_turn_trace("number " + std::to_string(f) + " of " + std::to_string(body.face_count()) + " (" + kind +
                        "): " + why);
      }
    }
    if (found.empty()) {
      return nullptr;
    }
    // On a copy whose edges have p-curves of their own: the rebuilt faces'
    // edges get p-curves on the turned surfaces.
    const ShapePtr own = working_copy(body);
    own_pcurves(own->occt());
    const occ::handle<ShapeBuild_ReShape> reshape = new ShapeBuild_ReShape;
    bool turned = false;
    for (const int f : found) {
      const TopoDS_Face face = TopoDS::Face(own->face(f).Oriented(TopAbs_FORWARD));
      const std::optional<Round> round = round_of(face, true);
      const std::optional<double> middle = across_line(face);
      if (!round || !middle) {
        continue;
      }
      // The face's middle to half a turn: the line lies opposite it.
      std::string why;
      TopoDS_Face made = turned_patch(face, *round, *middle - 0.5 * kTurn, why);
      if (tracing) {
        seam_turn_trace("number " + std::to_string(f) + ": " + why);
      }
      if (made.IsNull()) {
        continue;
      }
      made.Orientation(TopAbs_FORWARD);
      reshape->Replace(face, made);
      turned = true;
    }
    if (!turned) {
      return nullptr;
    }
    const TopoDS_Shape result = reshape->Apply(own->occt());
    if (result.IsNull() || !BRepCheck_Analyzer(result, true, true).IsValid()) {
      if (tracing) {
        seam_turn_trace("the body with its faces turned is not valid");
      }
      return nullptr;
    }
    FaceNamer namer(result);
    namer.carry(*reshape->History(), *own);
    namer.finish();
    namer.set_valid(true); // checked above
    namer.set_unified(body.unified());
    ShapePtr out = namer.shape();
    if (out->face_count() != body.face_count()) {
      if (tracing) {
        seam_turn_trace("the body with its faces turned has another number of faces");
      }
      return nullptr;
    }
    out->copy_notes(body);
    return out;
  } catch (const Standard_Failure& failure) {
    if (seam_turn_tracing()) {
      seam_turn_trace(std::string("the kernel failed turning faces: ") + failure.what());
    }
    return nullptr;
  }
}

bool seam_turn_tracing() {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_SEAM_TURN_TRACE") != 0 || value == nullptr) {
    return false;
  }
  std::free(value);
  return true;
#else
  return std::getenv("MITCAD_SEAM_TURN_TRACE") != nullptr;
#endif
}

void seam_turn_trace(const std::string& line) {
  std::cerr << "seam turn: " << line << '\n';
}

} // namespace mitcad::geometry::detail
