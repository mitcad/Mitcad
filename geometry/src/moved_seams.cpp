// SPDX-License-Identifier: MIT
// Seams moved away from a tool body (mitcad#3678): see moved_seams.hpp.
#include "moved_seams.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <optional>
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
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Precision.hxx>
#include <ShapeBuild_ReShape.hxx>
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

#include "history.hpp"
#include "invalid_result.hpp"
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
// any other surface.
std::optional<Round> round_of(const TopoDS_Face& face) {
  Round round;
  round.surface = BRep_Tool::Surface(face, round.location);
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
  // where no bin stays free.
  std::optional<double> clearest() const {
    std::vector<bool> taken(kBins, false);
    for (int i = 0; i < kBins; ++i) {
      if (!m_taken[static_cast<std::size_t>(i)]) {
        continue;
      }
      for (int k = -kClearBins; k <= kClearBins; ++k) {
        taken[static_cast<std::size_t>(wrapped(i + k))] = true;
      }
    }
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

private:
  static int wrapped(int i) { return ((i % kBins) + kBins) % kBins; }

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

// The layout of a face (forward) that goes once round its axis: one wire
// with seam edges whose other edges make two loops, each going once round
// in u, the other way from the other; its other wires without seams.
// None for any other face (a degenerate edge at a pole, a seam in pieces
// apart, a loop that turns back).
std::optional<Layout> layout_of(const TopoDS_Face& face) {
  Layout layout;
  bool outline = false;
  for (TopoDS_Iterator it(face); it.More(); it.Next()) {
    if (it.Value().ShapeType() != TopAbs_WIRE) {
      return std::nullopt;
    }
    const TopoDS_Wire& wire = TopoDS::Wire(it.Value());
    int count = 0;
    bool seam = false;
    for (TopoDS_Iterator e(wire); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Value());
      if (BRep_Tool::Degenerated(edge)) {
        return std::nullopt;
      }
      seam = seam || BRep_Tool::IsClosed(edge, face);
      ++count;
    }
    if (!seam) {
      layout.holes.push_back(wire);
      continue;
    }
    if (outline) {
      return std::nullopt;
    }
    outline = true;
    std::vector<TopoDS_Edge> order;
    for (BRepTools_WireExplorer w(wire, face); w.More(); w.Next()) {
      order.push_back(w.Current());
    }
    if (static_cast<int>(order.size()) != count) {
      return std::nullopt;
    }
    const std::size_t n = order.size();
    // From the edge after a seam edge, the runs of the other edges.
    std::size_t start = n;
    for (std::size_t i = 0; i < n && start == n; ++i) {
      if (BRep_Tool::IsClosed(order[i], face) && !BRep_Tool::IsClosed(order[(i + 1) % n], face)) {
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
      if (BRep_Tool::IsClosed(edge, face)) {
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
    if (runs.size() != 2) {
      return std::nullopt;
    }
    for (std::size_t r = 0; r < 2; ++r) {
      double du = 0.0;
      for (const TopoDS_Edge& edge : runs[r]) {
        gp_Pnt2d a;
        gp_Pnt2d b;
        if (!pcurve_ends(edge, face, a, b)) {
          return std::nullopt;
        }
        du += b.X() - a.X();
      }
      if (std::abs(std::abs(du) - kTurn) > 1e-6) {
        return std::nullopt;
      }
      layout.loops[r].edges = runs[r];
      layout.loops[r].direction = du > 0.0 ? 1 : -1;
    }
    if (layout.loops[0].direction == layout.loops[1].direction) {
      return std::nullopt;
    }
  }
  if (!outline) {
    return std::nullopt;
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

// The face of `own` (index `f`) with its seam moved away from the tool
// body (see the header), the whole of `own` rebuilt so; null where it
// cannot be.
ShapePtr moved_in(const Shape& own, int f, const Shape& target, const Shape& tool) {
  const TopoDS_Face face = TopoDS::Face(own.face(f).Oriented(TopAbs_FORWARD));
  const std::optional<Round> round = round_of(face);
  if (!round) {
    return nullptr;
  }
  const std::optional<Layout> layout = layout_of(face);
  if (!layout) {
    return nullptr;
  }
  same_parameter(*layout);
  // The angles the tool body and the face's holes reach, and the loops'
  // vertices.
  Bnd_Box region;
  BRepBndLib::Add(face, region);
  region.Enlarge(kNearSeam);
  Reach reach;
  if (!mark_tool(*round, tool.occt(), region, reach)) {
    return nullptr;
  }
  for (const TopoDS_Wire& hole : layout->holes) {
    for (TopExp_Explorer it(hole, TopAbs_EDGE); it.More(); it.Next()) {
      if (!reach.along(*round, edge_points(TopoDS::Edge(it.Current())))) {
        return nullptr;
      }
    }
  }
  for (const Loop& loop : layout->loops) {
    for (const TopoDS_Edge& edge : loop.edges) {
      for (TopExp_Explorer it(edge, TopAbs_VERTEX); it.More(); it.Next()) {
        if (const std::optional<double> a = round->angle(BRep_Tool::Pnt(TopoDS::Vertex(it.Current())))) {
          reach.point(*a);
        }
      }
    }
  }
  const std::optional<double> theta = reach.clearest();
  if (!theta) {
    return nullptr;
  }
  // The surface turned by theta: turned(u, v) = surface(u + theta, v).
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  occ::handle<Geom_Surface> turned;
  for (const double sign : {1.0, -1.0}) {
    const occ::handle<Geom_Surface> candidate =
        occ::down_cast<Geom_Surface>(round->surface->Rotated(round->axis, sign * *theta));
    if (candidate.IsNull()) {
      continue;
    }
    bool same = true;
    for (int i = 0; i < 8 && same; ++i) {
      for (int j = 0; j <= 2 && same; ++j) {
        const double u = kTurn * i / 8.0;
        const double v = v0 + (v1 - v0) * j / 2.0;
        same = candidate->Value(u, v).Distance(round->surface->Value(u + *theta, v)) <= Precision::Confusion();
      }
    }
    if (same) {
      turned = candidate;
      break;
    }
  }
  if (turned.IsNull()) {
    return nullptr;
  }
  // Where the loops cross the new seam: their edges split there.
  std::optional<Crossing> crossings[2];
  std::optional<Split> splits[2];
  for (std::size_t r = 0; r < 2; ++r) {
    crossings[r] = crossing_of(layout->loops[r], face, *theta);
    if (!crossings[r]) {
      return nullptr;
    }
    splits[r] = split_at(layout->loops[r].edges[crossings[r]->index], crossings[r]->t);
    if (!splits[r]) {
      return nullptr;
    }
  }
  const double va = crossings[0]->uv.Y();
  const double vb = crossings[1]->uv.Y();
  if (std::abs(va - vb) <= Precision::PConfusion()) {
    return nullptr;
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
  {
    BRepExtrema_DistShapeShape distance(seam, tool.occt());
    if (!distance.IsDone() || (distance.NbSolution() > 0 && distance.Value() <= kNearSeam)) {
      return nullptr;
    }
  }
  for (const TopoDS_Wire& hole : layout->holes) {
    BRepExtrema_DistShapeShape distance(seam, hole);
    if (!distance.IsDone() || (distance.NbSolution() > 0 && distance.Value() <= kNearSeam)) {
      return nullptr;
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
        return nullptr;
      }
    }
  }
  for (const TopoDS_Wire& hole : layout->holes) {
    for (TopExp_Explorer it(hole, TopAbs_EDGE); it.More(); it.Next()) {
      if (!move_pcurve(TopoDS::Edge(it.Current()), face, made, *theta)) {
        return nullptr;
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
    return nullptr;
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
    return nullptr;
  }
  FaceNamer namer(result);
  namer.carry(*reshape->History(), own);
  namer.finish();
  namer.set_valid(true); // checked above
  namer.set_unified(target.unified());
  ShapePtr out = namer.shape();
  if (out->face_count() != target.face_count()) {
    return nullptr;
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
      if (BRep_Tool::Degenerated(edge) || !BRep_Tool::IsClosed(edge, face)) {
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
        next = moved_in(*own, f, *at, tool);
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
  BRep_Builder builder;
  TopoDS_Compound lone;
  builder.MakeCompound(lone);
  int found = 0;
  try {
    OCC_CATCH_SIGNALS
    for (int f = 0; f < body.face_count(); ++f) {
      const TopoDS_Face face = TopoDS::Face(body.face(f).Oriented(TopAbs_FORWARD));
      const std::optional<Round> round = round_of(face);
      if (!round) {
        continue;
      }
      bool seam = false;
      for (TopExp_Explorer it(face, TopAbs_EDGE); it.More() && !seam; it.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
        seam = !BRep_Tool::Degenerated(edge) && BRep_Tool::IsClosed(edge, face);
      }
      if (!seam) {
        continue;
      }
      for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
        if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face)) {
          continue;
        }
        // Every point of the edge off the axis on the line at u = 0, which
        // is the seam's (round_of: a point's angle is its u).
        int counted = 0;
        bool along = true;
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
          ++counted;
        }
        if (along && counted >= 2) {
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

} // namespace mitcad::geometry::detail
