// SPDX-License-Identifier: MIT
#include "spine.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <limits>
#include <optional>
#include <stdexcept>
#include <string>
#include <typeinfo>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepLib_FindSurface.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRepFill_TypeOfContact.hxx>
#include <BndLib_Add2dCurve.hxx>
#include <Bnd_Box2d.hxx>
#include <ElCLib.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_Shape.hxx>
#include <NCollection_HArray1.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <ShapeExtend_WireData.hxx>
#include <ShapeFix_Wire.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Pnt2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Vec2d.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Line.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <TopLoc_Location.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <ShapeConstruct_ProjectCurveOnSurface.hxx>
#include <Standard_Failure.hxx>
#include <Standard_Type.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Circ.hxx>
#include <gp_Elips.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Quaternion.hxx>

#include "history.hpp"
#include "measured_distance.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

constexpr double kTwoPi = 6.28318530717958647692;

// Distinct knots and multiplicities of a full knot vector.
void compress_knots(const std::vector<double>& full, std::vector<double>& knots, std::vector<int>& mults) {
  for (const double k : full) {
    if (!knots.empty() && std::abs(k - knots.back()) <= 1e-12 * std::max(1.0, std::abs(k))) {
      ++mults.back();
    } else {
      knots.push_back(k);
      mults.push_back(1);
    }
  }
}

TopoDS_Edge edge_of(BRepBuilderAPI_MakeEdge& maker) {
  if (!maker.IsDone()) {
    throw std::invalid_argument("a path curve could not be built");
  }
  return maker.Edge();
}

} // namespace

TopoDS_Edge model_edge(const ModelCurve& c) {
  switch (c.kind) {
  case ModelCurveKind::Line: {
    if (c.start.Distance(c.end) <= Precision::Confusion()) {
      throw std::invalid_argument("a path line has no length");
    }
    BRepBuilderAPI_MakeEdge maker(c.start, c.end);
    return edge_of(maker);
  }
  case ModelCurveKind::Conic: {
    require_positive("radius", c.minor);
    const gp_Ax2 axes(c.center, c.normal, c.x_axis);
    if (std::abs(c.major - c.minor) <= 1e-12 * std::max(1.0, c.major)) {
      const gp_Circ circle(axes, c.major);
      BRepBuilderAPI_MakeEdge maker = c.closed ? BRepBuilderAPI_MakeEdge(circle)
                                               : BRepBuilderAPI_MakeEdge(circle, c.first, c.last);
      return edge_of(maker);
    }
    if (c.major < c.minor) {
      // gp_Elips needs the major radius first: turn the axes a quarter.
      const gp_Ax2 turned(c.center, c.normal, axes.YDirection());
      const gp_Elips ellipse(turned, c.minor, c.major);
      const double quarter = kTwoPi / 4.0;
      BRepBuilderAPI_MakeEdge maker = c.closed ? BRepBuilderAPI_MakeEdge(ellipse)
                                               : BRepBuilderAPI_MakeEdge(ellipse, c.first - quarter,
                                                                         c.last - quarter);
      return edge_of(maker);
    }
    const gp_Elips ellipse(axes, c.major, c.minor);
    BRepBuilderAPI_MakeEdge maker = c.closed ? BRepBuilderAPI_MakeEdge(ellipse)
                                             : BRepBuilderAPI_MakeEdge(ellipse, c.first, c.last);
    return edge_of(maker);
  }
  case ModelCurveKind::BSpline: {
    if (c.degree < 1 || c.poles.size() < 2 ||
        c.knots.size() != c.poles.size() + static_cast<std::size_t>(c.degree) + 1 ||
        (!c.weights.empty() && c.weights.size() != c.poles.size())) {
      throw std::invalid_argument("a path B-spline has inconsistent data");
    }
    std::vector<double> distinct;
    std::vector<int> mults;
    compress_knots(c.knots, distinct, mults);
    NCollection_Array1<gp_Pnt> poles(1, static_cast<int>(c.poles.size()));
    for (std::size_t i = 0; i < c.poles.size(); ++i) {
      poles.SetValue(static_cast<int>(i) + 1, c.poles[i]);
    }
    NCollection_Array1<double> knots(1, static_cast<int>(distinct.size()));
    NCollection_Array1<int> multiplicities(1, static_cast<int>(distinct.size()));
    for (std::size_t i = 0; i < distinct.size(); ++i) {
      knots.SetValue(static_cast<int>(i) + 1, distinct[i]);
      multiplicities.SetValue(static_cast<int>(i) + 1, mults[i]);
    }
    occ::handle<Geom_BSplineCurve> curve;
    if (c.weights.empty()) {
      curve = new Geom_BSplineCurve(poles, knots, multiplicities, c.degree);
    } else {
      NCollection_Array1<double> weights(1, static_cast<int>(c.weights.size()));
      for (std::size_t i = 0; i < c.weights.size(); ++i) {
        weights.SetValue(static_cast<int>(i) + 1, c.weights[i]);
      }
      curve = new Geom_BSplineCurve(poles, weights, knots, multiplicities, c.degree);
    }
    BRepBuilderAPI_MakeEdge maker(curve);
    return edge_of(maker);
  }
  case ModelCurveKind::Helix: {
    // (mitcad#385) On the unrolled cylinder of its radius about its axis
    // the helix is a line, rising a pitch per turn; its 3D curve is
    // approximated from that within 1e-7 mm.
    require_positive("helix radius", c.major);
    if (!(std::abs(c.minor) > Precision::Confusion()) || !(c.last > c.first)) {
      throw std::invalid_argument("a path helix needs a pitch and a turn");
    }
    const occ::handle<Geom_Surface> surface = new Geom_CylindricalSurface(gp_Ax3(c.center, c.normal, c.x_axis), c.major);
    const gp_Vec2d direction(1.0, c.minor / kTwoPi);
    const occ::handle<Geom2d_Line> line =
        new Geom2d_Line(gp_Pnt2d(c.first, c.minor * c.first / kTwoPi), gp_Dir2d(direction));
    BRepBuilderAPI_MakeEdge maker(line, surface, 0.0, (c.last - c.first) * direction.Magnitude());
    TopoDS_Edge edge = edge_of(maker);
    const int samples = std::max(32, static_cast<int>(std::ceil((c.last - c.first) / kTwoPi * 32.0)));
    BRepLib::BuildCurves3d(edge, 1.0e-7, GeomAbs_C1, 14, samples);
    return edge;
  }
  case ModelCurveKind::Point:
    break;
  }
  throw std::invalid_argument("a path curve is a point");
}

TopoDS_Wire path_wire(const Path& path) {
  if (path.empty()) {
    throw std::invalid_argument("the path has no curves");
  }
  std::vector<TopoDS_Edge> edges;
  edges.reserve(path.size());
  BRepBuilderAPI_MakeWire wire;
  bool joined = true;
  for (const PathCurve& piece : path) {
    edges.push_back(model_edge(piece.curve));
    if (joined) {
      wire.Add(edges.back());
      joined = wire.IsDone();
    }
  }
  if (joined) {
    return wire.Wire();
  }
  // (mitcad#641) The model chains the curves within 1e-6 of the path's size
  // (features/path.rs), the wire joins them within their vertices' 1e-7: the
  // curves of a body's edges whose vertices are wider than that (a sketch's
  // curves placed by its solve within its tolerance and extruded) end apart
  // by more. Ends within the model's tolerance share one vertex.
  double size = 1.0;
  for (const TopoDS_Edge& edge : edges) {
    for (const TopoDS_Vertex& v : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
      const gp_Pnt p = BRep_Tool::Pnt(v);
      size = std::max({size, std::abs(p.X()), std::abs(p.Y()), std::abs(p.Z())});
    }
  }
  const double tolerance = 1.0e-6 * size;
  for (std::size_t i = 1; i < edges.size(); ++i) {
    const double gap = BRep_Tool::Pnt(TopExp::LastVertex(edges[i - 1])).Distance(BRep_Tool::Pnt(TopExp::FirstVertex(edges[i])));
    if (gap > tolerance) {
      throw std::invalid_argument(placed_error("a path curve does not join the curve before it",
                                               "path curve " + path[i].name + " does not join the curve before it"));
    }
  }
  occ::handle<ShapeExtend_WireData> data = new ShapeExtend_WireData();
  for (const TopoDS_Edge& edge : edges) {
    data->Add(edge);
  }
  ShapeFix_Wire fix;
  fix.Load(data);
  fix.ClosedWireMode() = BRep_Tool::Pnt(TopExp::LastVertex(edges.back())).Distance(BRep_Tool::Pnt(TopExp::FirstVertex(edges.front()))) <= tolerance;
  fix.FixConnected(tolerance);
  return data->Wire();
}

Spine::Spine(const TopoDS_Wire& wire) : m_wire(wire) {
  double start = 0.0;
  for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
    const TopoDS_Edge& edge = it.Current();
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    Piece piece;
    piece.edge = edge;
    piece.curve = BRep_Tool::Curve(edge, piece.first, piece.last);
    if (piece.curve.IsNull()) {
      throw std::invalid_argument("a path edge has no curve");
    }
    piece.forward = edge.Orientation() != TopAbs_REVERSED;
    piece.start = start;
    piece.length = GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(piece.curve, piece.first, piece.last));
    start += piece.length;
    m_pieces.push_back(piece);
  }
  if (m_pieces.empty() || start <= Precision::Confusion()) {
    throw std::invalid_argument("the path has no length");
  }
  m_length = start;
  m_closed = point(0.0).Distance(point(m_length)) <= 1e-6 * std::max(1.0, m_length);
}

const Spine::Piece& Spine::piece_at(double s, double& local) const {
  s = std::clamp(s, 0.0, m_length);
  for (const Piece& piece : m_pieces) {
    if (s <= piece.start + piece.length || &piece == &m_pieces.back()) {
      local = std::clamp(s - piece.start, 0.0, piece.length);
      return piece;
    }
  }
  local = 0.0;
  return m_pieces.back();
}

double Spine::parameter(const Piece& piece, double local) const {
  const GeomAdaptor_Curve curve(piece.curve, piece.first, piece.last);
  if (piece.forward) {
    if (local <= 0.0) {
      return piece.first;
    }
    if (local >= piece.length) {
      return piece.last;
    }
    return GCPnts_AbscissaPoint(curve, local, piece.first).Parameter();
  }
  if (local <= 0.0) {
    return piece.last;
  }
  if (local >= piece.length) {
    return piece.first;
  }
  return GCPnts_AbscissaPoint(curve, -local, piece.last).Parameter();
}

gp_Pnt Spine::point(double s) const {
  double local = 0.0;
  const Piece& piece = piece_at(s, local);
  return piece.curve->Value(parameter(piece, local));
}

gp_Dir Spine::tangent(double s) const {
  double local = 0.0;
  const Piece& piece = piece_at(s, local);
  gp_Pnt p;
  gp_Vec v;
  piece.curve->D1(parameter(piece, local), p, v);
  if (v.Magnitude() <= Precision::Confusion()) {
    throw std::invalid_argument("the path has no direction at a point");
  }
  return piece.forward ? gp_Dir(v) : gp_Dir(v.Reversed());
}

std::optional<gp_Dir> Spine::plane_normal() const {
  BRepLib_FindSurface find(m_wire, 1.0e-7, true);
  if (!find.Found()) {
    return std::nullopt;
  }
  const occ::handle<Geom_Plane> plane = occ::handle<Geom_Plane>::DownCast(find.Surface());
  if (plane.IsNull()) {
    return std::nullopt;
  }
  // A straight wire lies in many planes: none of them is its plane.
  bool straight = true;
  for (const Piece& piece : m_pieces) {
    straight = straight && GeomAdaptor_Curve(piece.curve).GetType() == GeomAbs_Line;
  }
  if (straight) {
    return std::nullopt;
  }
  gp_Pln found = plane->Pln();
  if (!find.Location().IsIdentity()) {
    found.Transform(find.Location().Transformation());
  }
  const gp_Dir normal = found.Axis().Direction();
  // (mitcad#1555) The plane is the wire's only when the wire's points lie
  // in it within 1e-7 mm and its tangents within 1e-6 radians, checked
  // here: BRepLib_FindSurface widens its tolerance to the edges' own. A
  // planar path is swept with the plane's normal as a constant binormal,
  // which keeps the section's angle to that normal, so along a path that
  // leaves the plane the section would lean from square by the angle its
  // tangent makes with the plane (0.98 degrees along a path 0.3 mm out of
  // its plane over 100 mm).
  constexpr int samples = 64;
  for (const Piece& piece : m_pieces) {
    for (int i = 0; i <= samples; ++i) {
      gp_Pnt p;
      gp_Vec v;
      piece.curve->D1(piece.first + (piece.last - piece.first) * i / samples, p, v);
      if (found.Distance(p) > 1.0e-7 ||
          (v.Magnitude() > Precision::Confusion() && std::abs(gp_Dir(v).Dot(normal)) > 1.0e-6)) {
        return std::nullopt;
      }
    }
  }
  return normal;
}

std::vector<gp_Pnt> Spine::samples() const {
  const int count = 64 * static_cast<int>(m_pieces.size());
  const double step = m_length / count;
  std::vector<gp_Pnt> points;
  points.reserve(static_cast<std::size_t>(count) + 1);
  for (int i = 0; i <= count; ++i) {
    points.push_back(point(i * step));
  }
  return points;
}

std::pair<double, double> Spine::around_nearest(const gp_Pnt& near, const std::vector<gp_Pnt>& samples) const {
  const int count = static_cast<int>(samples.size()) - 1;
  const double step = m_length / count;
  int best = 0;
  double distance = std::numeric_limits<double>::infinity();
  for (int i = 0; i <= count; ++i) {
    const double d = samples[static_cast<std::size_t>(i)].Distance(near);
    if (d < distance) {
      distance = d;
      best = i;
    }
  }
  return {std::max(0.0, (best - 1) * step), std::min(m_length, (best + 1) * step)};
}

double Spine::nearest_between(const gp_Pnt& near, const std::pair<double, double>& ends) const {
  double a = ends.first;
  double b = ends.second;
  const double ratio = (std::sqrt(5.0) - 1.0) / 2.0;
  for (int k = 0; k < 80 && b - a > 1e-12 * std::max(1.0, m_length); ++k) {
    const double c = b - ratio * (b - a);
    const double d = a + ratio * (b - a);
    if (point(c).Distance(near) < point(d).Distance(near)) {
      b = d;
    } else {
      a = c;
    }
  }
  return (a + b) / 2.0;
}

double Spine::nearest(const gp_Pnt& near) const {
  // Samples, then golden-section refinement in the best sample's bracket.
  return nearest_between(near, around_nearest(near, samples()));
}

std::vector<double> Spine::crossings(const gp_Pln& plane, double tolerance, bool closing) const {
  const gp_Vec normal(plane.Axis().Direction());
  const auto side = [&](double s) { return gp_Vec(plane.Location(), point(s)).Dot(normal); };
  const int count = std::max(64, 32 * static_cast<int>(m_pieces.size()));
  const double step = m_length / count;
  const double precision = 1e-14 * std::max(1.0, m_length);
  std::vector<double> found;
  double previous = side(0.0);
  if (previous == 0.0) {
    found.push_back(0.0);
  }
  for (int i = 1; i <= count; ++i) {
    const double s = i == count ? m_length : i * step;
    const double value = side(s);
    if (value == 0.0) {
      // (A closed wire's end is its start.)
      if (!(m_closed && i == count && !found.empty() && found.front() == 0.0)) {
        found.push_back(s);
      }
    } else if (previous != 0.0 && (previous < 0.0) != (value < 0.0)) {
      // Bisection: the sign changes once in this bracket of the samples.
      double a = s - step;
      double b = s;
      double fa = previous;
      for (int k = 0; k < 200 && b - a > precision; ++k) {
        const double m = (a + b) / 2.0;
        const double fm = side(m);
        if (fm == 0.0) {
          a = b = m;
          break;
        }
        if ((fa < 0.0) == (fm < 0.0)) {
          a = m;
          fa = fm;
        } else {
          b = m;
        }
      }
      found.push_back((a + b) / 2.0);
    }
    previous = value;
  }
  // (mitcad#6896) A closed wire that crosses where it closes: its two ends
  // lie on either side of the plane, by a rounding, with no change of side
  // between the samples there.
  const double start_side = side(0.0);
  if (closing && m_closed && start_side != 0.0 && previous != 0.0 && (start_side < 0.0) != (previous < 0.0)) {
    const gp_Pnt start = point(0.0);
    if (found.empty() || (point(found.front()).Distance(start) > tolerance &&
                          point(found.back()).Distance(start) > tolerance)) {
      found.insert(found.begin(), 0.0);
    }
  }
  if (!m_closed) {
    const gp_Pnt first = point(0.0);
    const gp_Pnt last = point(m_length);
    if (std::abs(side(0.0)) <= tolerance &&
        (found.empty() || point(found.front()).Distance(first) > tolerance)) {
      found.insert(found.begin(), 0.0);
    }
    if (std::abs(side(m_length)) <= tolerance &&
        (found.empty() || point(found.back()).Distance(last) > tolerance)) {
      found.push_back(m_length);
    }
  }
  return found;
}

double Spine::locate(const gp_Pln& plane, const gp_Pnt& near) const {
  const gp_Dir normal = plane.Axis().Direction();
  const auto side = [&](double s) { return gp_Vec(plane.Location(), point(s)).Dot(gp_Vec(normal)); };
  const int count = 64 * static_cast<int>(m_pieces.size());
  const double step = m_length / count;
  const double tolerance = 1e-9 * std::max(1.0, m_length);
  double best = -1.0;
  double distance = std::numeric_limits<double>::infinity();
  const auto consider = [&](double s) {
    const double d = point(s).Distance(near);
    if (d < distance) {
      distance = d;
      best = s;
    }
  };
  double previous = side(0.0);
  if (std::abs(previous) <= tolerance) {
    consider(0.0);
  }
  for (int i = 1; i <= count; ++i) {
    const double s = std::min(m_length, i * step);
    const double value = side(s);
    if (std::abs(value) <= tolerance) {
      consider(s);
    } else if ((previous < 0.0) != (value < 0.0) && std::abs(previous) > tolerance) {
      double a = s - step;
      double b = s;
      double fa = previous;
      for (int k = 0; k < 100 && b - a > 1e-13 * std::max(1.0, m_length); ++k) {
        const double m = (a + b) / 2.0;
        const double fm = side(m);
        if ((fa < 0.0) == (fm < 0.0)) {
          a = m;
          fa = fm;
        } else {
          b = m;
        }
      }
      consider((a + b) / 2.0);
    }
    previous = value;
  }
  return best >= 0.0 ? best : nearest(near);
}

void Spine::add_part(std::vector<TopoDS_Edge>& edges, double from, double to) const {
  // An end nearer than the modelling tolerance to a vertex of the wire is
  // taken at the vertex: no edge that short can be built.
  const double snap = std::max(1e-9 * std::max(1.0, m_length), Precision::Confusion());
  for (const Piece& piece : m_pieces) {
    const double end = piece.start + piece.length;
    if (from <= piece.start + snap && to >= end - snap) {
      edges.push_back(piece.edge);
      continue;
    }
    double a = std::max(from, piece.start);
    double b = std::min(to, end);
    if (a <= piece.start + snap) {
      a = piece.start;
    }
    if (b >= end - snap) {
      b = end;
    }
    if (b - a <= snap) {
      continue;
    }
    double u = parameter(piece, a - piece.start);
    double v = parameter(piece, b - piece.start);
    if (u > v) {
      std::swap(u, v);
    }
    BRepBuilderAPI_MakeEdge maker(piece.curve, u, v);
    if (!maker.IsDone()) {
      throw std::runtime_error("a part of the path could not be built");
    }
    edges.push_back(piece.forward ? maker.Edge() : TopoDS::Edge(maker.Edge().Reversed()));
  }
}

TopoDS_Wire Spine::part(double from, double to) const {
  const double tolerance = 1e-9 * std::max(1.0, m_length);
  if (to - from <= std::max(tolerance, Precision::Confusion())) {
    throw std::invalid_argument("the swept part of the path has no length");
  }
  // (mitcad#6993) A part that ends before a closed wire's start: one side of
  // a sweep over the start, from a profile before it.
  if (m_closed && to < -tolerance) {
    from += m_length;
    to += m_length;
  }
  if (from >= -tolerance && from <= tolerance && to >= m_length - tolerance) {
    return m_wire;
  }
  std::vector<TopoDS_Edge> edges;
  if (from < -tolerance) {
    if (!m_closed) {
      throw std::invalid_argument("the path is not closed");
    }
    add_part(edges, m_length + from, m_length);
    add_part(edges, 0.0, to);
  } else {
    add_part(edges, from, to);
    if (m_closed && to > m_length + tolerance) {
      // (mitcad#7001) On through the closed wire's start.
      add_part(edges, 0.0, to - m_length);
    }
  }
  if (edges.empty()) {
    throw std::invalid_argument("the swept part of the path has no length");
  }
  BRepBuilderAPI_MakeWire wire;
  for (const TopoDS_Edge& edge : edges) {
    wire.Add(edge);
    if (!wire.IsDone()) {
      throw std::runtime_error("the swept part of the path does not join up");
    }
  }
  return wire.Wire();
}

gp_Pnt Spine::edge_point(int i, double local) const {
  const Piece& piece = m_pieces.at(static_cast<std::size_t>(i));
  return piece.curve->Value(parameter(piece, std::clamp(local, 0.0, piece.length)));
}

gp_Dir Spine::edge_tangent(int i, double local) const {
  const Piece& piece = m_pieces.at(static_cast<std::size_t>(i));
  gp_Pnt p;
  gp_Vec v;
  piece.curve->D1(parameter(piece, std::clamp(local, 0.0, piece.length)), p, v);
  if (v.Magnitude() <= Precision::Confusion()) {
    throw std::invalid_argument("the path has no direction at a point");
  }
  return piece.forward ? gp_Dir(v) : gp_Dir(v.Reversed());
}

std::optional<std::pair<double, gp_Dir>> Spine::edge_bend(int i, double local) const {
  const Piece& piece = m_pieces.at(static_cast<std::size_t>(i));
  gp_Pnt p;
  gp_Vec d1;
  gp_Vec d2;
  piece.curve->D2(parameter(piece, std::clamp(local, 0.0, piece.length)), p, d1, d2);
  const double speed = d1.Magnitude();
  if (speed <= Precision::Confusion()) {
    return std::nullopt;
  }
  // The part of the second derivative across the tangent, over the speed
  // squared: the curvature times the normal (either way along the curve).
  const gp_Vec across = d2 - d1 * (d2.Dot(d1) / (speed * speed));
  const double curvature = across.Magnitude() / (speed * speed);
  if (curvature <= 1.0e-12) {
    return std::nullopt;
  }
  return std::make_pair(curvature, gp_Dir(across));
}

std::optional<gp_Circ> Spine::edge_circle(int i) const {
  const Piece& piece = m_pieces.at(static_cast<std::size_t>(i));
  const GeomAdaptor_Curve curve(piece.curve, piece.first, piece.last);
  if (curve.GetType() != GeomAbs_Circle) {
    return std::nullopt;
  }
  gp_Circ circle = curve.Circle();
  // The circle's parameter runs counter-clockwise about its axis.
  if (!piece.forward) {
    circle.SetAxis(circle.Axis().Reversed());
  }
  return circle;
}

Spine::EdgeCurve Spine::edge_curve(int i) const {
  const Piece& piece = m_pieces.at(static_cast<std::size_t>(i));
  return {piece.curve, piece.first, piece.last, piece.forward};
}

double Spine::edge_parameter(int i, double local) const {
  const Piece& piece = m_pieces.at(static_cast<std::size_t>(i));
  return parameter(piece, std::clamp(local, 0.0, piece.length));
}

bool Spine::edge_straight(int i) const {
  const Piece& piece = m_pieces.at(static_cast<std::size_t>(i));
  return GeomAdaptor_Curve(piece.curve, piece.first, piece.last).GetType() == GeomAbs_Line;
}

gp_Dir any_normal(const gp_Dir& direction) {
  const gp_Dir axis = std::abs(direction.X()) < 0.6 ? gp_Dir(1, 0, 0)
                      : std::abs(direction.Y()) < 0.6 ? gp_Dir(0, 1, 0)
                                                      : gp_Dir(0, 0, 1);
  return direction.Crossed(axis);
}

std::vector<gp_Ax3> follow_frames(const Spine& spine, double s0, const gp_Dir& normal,
                                  const std::vector<double>& stations) {
  const std::optional<gp_Dir> plane = spine.plane_normal();
  std::vector<gp_Ax3> frames;
  if (plane) {
    // A planar path: the frame keeps its angle to the plane's normal.
    const gp_Dir t0 = spine.tangent(s0);
    const gp_Dir b0 = *plane;
    const gp_Dir n0 = b0.Crossed(t0);
    const double c = gp_Vec(normal).Dot(gp_Vec(n0));
    const double s = gp_Vec(normal).Dot(gp_Vec(b0));
    for (const double station : stations) {
      const gp_Dir t = spine.tangent(station);
      const gp_Vec n = gp_Vec(b0.Crossed(t)) * c + gp_Vec(b0) * s;
      frames.emplace_back(spine.point(station), t, gp_Dir(n));
    }
    return frames;
  }
  // Double reflection (Wang et al. 2008) in small steps from s0 to each
  // station.
  const auto carry = [&spine](double from, double to, gp_Vec r) {
    const int steps = std::max(1, static_cast<int>(std::ceil(std::abs(to - from) / spine.length() * 512.0)));
    gp_Pnt x0 = spine.point(from);
    gp_Vec t0(spine.tangent(from));
    for (int k = 1; k <= steps; ++k) {
      const double s = from + (to - from) * k / steps;
      const gp_Pnt x1 = spine.point(s);
      const gp_Vec t1(spine.tangent(s));
      const gp_Vec v1(x0, x1);
      const double c1 = v1.Dot(v1);
      if (c1 > 0.0) {
        const gp_Vec rl = r - v1 * (2.0 / c1 * v1.Dot(r));
        const gp_Vec tl = t0 - v1 * (2.0 / c1 * v1.Dot(t0));
        const gp_Vec v2 = t1 - tl;
        const double c2 = v2.Dot(v2);
        r = c2 > 0.0 ? rl - v2 * (2.0 / c2 * v2.Dot(rl)) : rl;
      }
      // Keep it at right angles to the tangent and of unit length.
      r = r - t1 * r.Dot(t1);
      r.Normalize();
      x0 = x1;
      t0 = t1;
    }
    return r;
  };
  // From s0 out along the stations both ways (they are in increasing order).
  std::vector<gp_Vec> normals(stations.size(), gp_Vec(normal));
  double at = s0;
  gp_Vec r(normal);
  for (std::size_t i = 0; i < stations.size(); ++i) {
    if (stations[i] >= s0) {
      r = carry(at, stations[i], r);
      at = stations[i];
      normals[i] = r;
    }
  }
  at = s0;
  r = gp_Vec(normal);
  for (std::size_t i = stations.size(); i-- > 0;) {
    if (stations[i] < s0) {
      r = carry(at, stations[i], r);
      at = stations[i];
      normals[i] = r;
    }
  }
  for (std::size_t i = 0; i < stations.size(); ++i) {
    frames.emplace_back(spine.point(stations[i]), spine.tangent(stations[i]), gp_Dir(normals[i]));
  }
  return frames;
}

std::vector<NamedWire> face_loops(const TopoDS_Face& face,
                                  const std::vector<std::pair<TopoDS_Edge, std::string>>& names) {
  const TopoDS_Wire outer = BRepTools::OuterWire(face);
  std::vector<TopoDS_Wire> wires{outer};
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    if (!w.Current().IsSame(outer)) {
      wires.push_back(TopoDS::Wire(w.Current()));
    }
  }
  std::vector<NamedWire> loops;
  for (const TopoDS_Wire& wire : wires) {
    NamedWire loop{wire, {}};
    for (TopExp_Explorer e(wire, TopAbs_EDGE); e.More(); e.Next()) {
      for (const auto& [edge, name] : names) {
        if (edge.IsSame(e.Current())) {
          loop.edges.emplace_back(TopoDS::Edge(e.Current()), name);
        }
      }
    }
    loops.push_back(std::move(loop));
  }
  return loops;
}

PipeMode perpendicular_mode(const Spine& spine) {
  PipeMode mode;
  if (const std::optional<gp_Dir> normal = spine.plane_normal()) {
    mode.kind = PipeMode::Kind::Binormal;
    mode.binormal = *normal;
  }
  return mode;
}

PipeMode perpendicular_mode(const Spine& spine, const Path& path) {
  if (path.size() == 1 && path.front().curve.kind == ModelCurveKind::Helix) {
    PipeMode mode;
    mode.kind = PipeMode::Kind::Binormal;
    mode.binormal = path.front().curve.normal;
    return mode;
  }
  return perpendicular_mode(spine);
}

namespace {

// (mitcad#3489) How far (radians) the curves of a spine may turn where
// they meet for frames carried along it: within the mitres' least turn
// (port patch 1662), where the pipe shell builds no corner.
constexpr double kCarriedKink = 1.0e-4;

// (mitcad#3489) The points along each curve of a spine where its
// curvature is looked at (its ends among them).
constexpr int kCurvatureStations = 16;

// (mitcad#3489) A curvature this small beside the curve's greatest
// counts as none, as a curve whose greatest curvature times its length is
// this small runs straight all along (OCCT takes it as a line).
constexpr double kStraightRatio = 1.0e-6;

// (mitcad#3489) Whether the spine turns no corner where its curves meet.
bool smooth_joints(const Spine& spine) {
  for (int i = 0; i + 1 < spine.edge_count(); ++i) {
    if (spine.edge_tangent(i, spine.edge_length(i)).Angle(spine.edge_tangent(i + 1, 0.0)) > kCarriedKink) {
      return false;
    }
  }
  return true;
}

// The spans of the B-spline and Bézier curves of a wire.
int curve_spans(const TopoDS_Wire& wire) {
  int spans = 0;
  for (TopExp_Explorer e(wire, TopAbs_EDGE); e.More(); e.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
    if (curve.GetType() == GeomAbs_BSplineCurve) {
      spans += curve.NbKnots() - 1;
    } else if (curve.GetType() == GeomAbs_BezierCurve) {
      spans += 1;
    }
  }
  return spans;
}

} // namespace

bool frenet_undefined(const Spine& spine) {
  for (int i = 0; i < spine.edge_count(); ++i) {
    const double length = spine.edge_length(i);
    if (spine.edge_straight(i) || spine.edge_circle(i) || length <= Precision::Confusion()) {
      continue;
    }
    double most = 0.0;
    double least = std::numeric_limits<double>::infinity();
    for (int k = 0; k <= kCurvatureStations; ++k) {
      const std::optional<std::pair<double, gp_Dir>> bend =
          spine.edge_bend(i, length * static_cast<double>(k) / kCurvatureStations);
      const double curvature = bend ? bend->first : 0.0;
      most = std::max(most, curvature);
      least = std::min(least, curvature);
    }
    if (most * length > kStraightRatio && least <= kStraightRatio * most) {
      return true;
    }
  }
  return false;
}

bool normal_turns_over(const Spine& spine) {
  // The stations of OCCT's law along an edge, and the windows looked at: one
  // step long, a quarter of a step apart, each at so many places inside.
  constexpr int kLawSteps = 10;
  constexpr int kWindows = 4 * kLawSteps;
  constexpr int kInside = 16;
  // Where the bend changes evenly and its normal turns by a quarter turn over
  // a window, the bend in the middle is at most 0.71 of that at the window's
  // ends; along a helix, whose normal turns all along, it is the same.
  constexpr double kDip = 0.75;
  // A turn of the normal (radians) that is a jump where it is left in an
  // eighth of the way between two of the places inside, 1/1280 of the edge:
  // one that turns evenly makes 160 turns along the edge then.
  constexpr double kJump = 0.7853981633974483;
  constexpr int kHalvings = 3;
  if (spine.closed() || spine.plane_normal() || !smooth_joints(spine)) {
    return false;
  }
  for (int i = 0; i < spine.edge_count(); ++i) {
    const double length = spine.edge_length(i);
    if (spine.edge_straight(i) || spine.edge_circle(i) || length <= Precision::Confusion()) {
      continue;
    }
    // The curvature times the normal.
    const auto bend_at = [&](double local) {
      const std::optional<std::pair<double, gp_Dir>> bend = spine.edge_bend(i, local);
      return bend ? gp_Vec(bend->second) * bend->first : gp_Vec(0.0, 0.0, 0.0);
    };
    // (Carried back without twisting to where the other one is.)
    const auto bend_carried = [&](double from, double to) {
      const gp_Quaternion back(gp_Vec(spine.edge_tangent(i, to)), gp_Vec(spine.edge_tangent(i, from)));
      return back.Multiply(bend_at(to));
    };
    // How far the normal turns from one place to another (radians).
    const auto turn_between = [&](double from, double to) {
      const gp_Vec before = bend_at(from);
      const gp_Vec after = bend_carried(from, to);
      return std::atan2(before.Crossed(after).Magnitude(), before.Dot(after));
    };
    const double step = length / kLawSteps;
    for (int k = 0; k <= kWindows; ++k) {
      const double middle = length * k / kWindows;
      const double from = std::max(0.0, middle - step / 2.0);
      const double to = std::min(length, middle + step / 2.0);
      const gp_Vec before = bend_at(from);
      const gp_Vec after = bend_carried(from, to);
      const double lesser = std::min(before.Magnitude(), after.Magnitude());
      const double greater = std::max(before.Magnitude(), after.Magnitude());
      if (greater * length <= kStraightRatio || before.Dot(after) > 0.0) {
        continue;
      }
      for (int n = 1; n < kInside; ++n) {
        if (bend_at(from + (to - from) * n / kInside).Magnitude() <= kDip * lesser) {
          return true;
        }
      }
      // Where the bend jumps (a fit point of a spline with a tangent of its
      // own) the normal turns at once and the bend need not lessen: most of
      // the turn is then still within a small part of the window, where one
      // that turns evenly has turned next to nothing.
      for (int n = 0; n < kInside; ++n) {
        double low = from + (to - from) * n / kInside;
        double high = from + (to - from) * (n + 1) / kInside;
        for (int halved = 0; halved < kHalvings && turn_between(low, high) > kJump; ++halved) {
          const double half = (low + high) / 2.0;
          (turn_between(low, half) > turn_between(half, high) ? high : low) = half;
        }
        if (turn_between(low, high) > kJump) {
          return true;
        }
      }
    }
  }
  return false;
}

std::optional<PipeMode> carried_mode(const Spine& spine) {
  const double length = spine.length();
  if (spine.closed() || length <= Precision::Confusion() || spine.plane_normal()) {
    return std::nullopt;
  }
  const int edges = spine.edge_count();
  if (!smooth_joints(spine) || !frenet_undefined(spine)) {
    return std::nullopt;
  }
  // The greatest curvature along the curves, at about 64 points along the
  // spine (each curve's ends among them).
  double tightest = 0.0;
  for (int i = 0; i < edges; ++i) {
    const double piece = spine.edge_length(i);
    const int steps = std::clamp(static_cast<int>(std::ceil(64.0 * piece / length)), 4, 64);
    for (int k = 0; k <= steps; ++k) {
      if (const std::optional<std::pair<double, gp_Dir>> bend =
              spine.edge_bend(i, piece * static_cast<double>(k) / steps)) {
        tightest = std::max(tightest, bend->first);
      }
    }
  }
  // The curve beside the spine through the frames' normals, nearer to it
  // than a quarter of its tightest bend's radius, so that each plane square
  // to the spine meets it once beside the spine's point.
  double beside = 0.05 * length;
  if (tightest > 0.0) {
    beside = std::min(beside, 0.25 / tightest);
  }
  // (mitcad#5958) The curve a piece of the spine at a time, each piece
  // starting where the one before ends: along a line the line beside it and
  // along a circular arc the circle that the point beside it turns on about
  // the arc's axis (the frames carried along a line move straight along it,
  // along an arc turn about its axis: exactly), along any other curve a
  // spline through the frames carried along it, its tangents at its ends
  // the frames' own. One spline fitted through the frames along the whole
  // spine wavered where a line meets an arc (the spine's curvature jumps
  // there, the fit is C2): the frames turned by about 1.5e-4 rad along a
  // line, a square profile's sides there 4.6e-4 mm off their planes.
  const auto failed = [] { return std::runtime_error("the frames along the path could not be built"); };
  BRepBuilderAPI_MakeWire guide;
  int spans = 0;
  gp_Pnt at = spine.point(0.0).Translated(gp_Vec(any_normal(spine.tangent(0.0))) * beside);
  for (int i = 0; i < edges; ++i) {
    const double start = spine.edge_start(i);
    const double piece = spine.edge_length(i);
    if (piece <= Precision::Confusion()) {
      continue;
    }
    const std::optional<gp_Circ> arc = spine.edge_circle(i);
    TopoDS_Edge edge;
    gp_Pnt to;
    if (spine.edge_straight(i)) {
      to = at.Translated(gp_Vec(spine.edge_tangent(i, 0.0)) * piece);
      BRepBuilderAPI_MakeEdge make(at, to);
      if (!make.IsDone()) {
        throw failed();
      }
      edge = make.Edge();
    } else if (arc && piece < (kTwoPi - 1.0e-6) * arc->Radius()) {
      const gp_Dir axis = arc->Axis().Direction();
      const gp_Pnt& origin = arc->Location();
      const gp_Pnt centre = origin.Translated(gp_Vec(axis) * gp_Vec(origin, at).Dot(gp_Vec(axis)));
      const double radius = centre.Distance(at);
      if (radius <= Precision::Confusion()) {
        throw failed();
      }
      const gp_Circ around(gp_Ax2(centre, axis, gp_Dir(gp_Vec(centre, at))), radius);
      const double angle = piece / arc->Radius();
      to = ElCLib::Value(angle, around);
      BRepBuilderAPI_MakeEdge make(around, 0.0, angle);
      if (!make.IsDone()) {
        throw failed();
      }
      edge = make.Edge();
    } else {
      // The frames carried from the curve's point at the piece's start.
      const gp_Vec t0(spine.edge_tangent(i, 0.0));
      gp_Vec off(spine.edge_point(i, 0.0), at);
      off -= t0 * off.Dot(t0);
      if (off.Magnitude() <= Precision::Confusion()) {
        throw failed();
      }
      const int steps = std::clamp(static_cast<int>(std::ceil(128.0 * piece / length)), 16, 128);
      std::vector<double> stations;
      for (int k = 0; k <= steps; ++k) {
        stations.push_back(std::min(length, start + piece * static_cast<double>(k) / steps));
      }
      const std::vector<gp_Ax3> frames = follow_frames(spine, start, gp_Dir(off), stations);
      const occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, steps + 1);
      const occ::handle<NCollection_HArray1<double>> parameters = new NCollection_HArray1<double>(1, steps + 1);
      for (int k = 0; k <= steps; ++k) {
        const gp_Ax3& frame = frames[static_cast<std::size_t>(k)];
        points->SetValue(k + 1, k == 0 ? at : frame.Location().Translated(gp_Vec(frame.XDirection()) * beside));
        parameters->SetValue(k + 1, piece * static_cast<double>(k) / steps);
      }
      // The curve's tangent per unit of the spine's arc length: the
      // spine's, shortened where the point beside it lies towards the
      // centre of the bend (frames that do not twist turn their x as
      // dx/ds = -(x . k n) t).
      const auto pace = [&](double local, const gp_Ax3& frame) {
        double stretch = 1.0;
        if (const std::optional<std::pair<double, gp_Dir>> bend = spine.edge_bend(i, local)) {
          stretch -= beside * bend->first * gp_Vec(bend->second).Dot(gp_Vec(frame.XDirection()));
        }
        return gp_Vec(spine.edge_tangent(i, local)) * stretch;
      };
      GeomAPI_Interpolate interpolate(points, parameters, false, Precision::Confusion());
      interpolate.Load(pace(0.0, frames.front()), pace(piece, frames.back()), false);
      interpolate.Perform();
      if (!interpolate.IsDone() || interpolate.Curve().IsNull()) {
        throw failed();
      }
      const occ::handle<Geom_BSplineCurve> curve = interpolate.Curve();
      spans += curve->NbKnots() - 1;
      to = points->Value(steps + 1);
      BRepBuilderAPI_MakeEdge make(curve);
      if (!make.IsDone()) {
        throw failed();
      }
      edge = make.Edge();
    }
    guide.Add(edge);
    if (!guide.IsDone()) {
      throw failed();
    }
    at = to;
  }
  if (!guide.IsDone()) {
    throw failed();
  }
  PipeMode mode;
  mode.kind = PipeMode::Kind::Carried;
  mode.auxiliary = guide.Wire();
  mode.curvilinear = false;
  // (Along an auxiliary curve OCCT approximates the swept surfaces in at
  // most 30 pieces by default; the frames' law follows the curve's spans.)
  mode.max_segments = std::max(30, 4 * (curve_spans(spine.wire()) + spans));
  return mode;
}

namespace {

// The curve on the face's surface that the 3D curve lies on within
// `tolerance` over [first, last] (same parameters), or none.
occ::handle<Geom2d_Curve> curve_on(const TopoDS_Face& face, const occ::handle<Geom_Curve>& curve, double first,
                                   double last, double tolerance) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  // Quick rejection: the curve's middle must be near the face.
  const gp_Pnt middle = curve->Value((first + last) / 2.0);
  BRepExtrema_DistShapeShape near(BRepBuilderAPI_MakeVertex(middle).Vertex(), face);
  if (!near.IsDone() || near.Value() > tolerance) {
    return {};
  }
  ShapeConstruct_ProjectCurveOnSurface project;
  project.Init(surface, Precision::Confusion());
  occ::handle<Geom2d_Curve> pcurve;
  try {
    if (!project.Perform(curve, first, last, pcurve) || pcurve.IsNull()) {
      return {};
    }
  } catch (const Standard_Failure&) {
    return {};
  }
  constexpr int kSamples = 64;
  for (int i = 0; i <= kSamples; ++i) {
    const double t = first + (last - first) * i / kSamples;
    const gp_Pnt2d uv = pcurve->Value(t);
    if (curve->Value(t).Distance(surface->Value(uv.X(), uv.Y())) > tolerance) {
      return {};
    }
  }
  return pcurve;
}

// A path's edge with its curve on a face: `on` counts among the faces.
struct LaidEdge {
  TopoDS_Edge edge;
  occ::handle<Geom_Curve> curve;
  double first = 0.0;
  double last = 0.0;
  occ::handle<Geom2d_Curve> pcurve;
  std::size_t on = 0;
};

// The plane of a face, or null for any other surface.
occ::handle<Geom_Plane> plane_under(const TopoDS_Face& face) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
          occ::down_cast<Geom_RectangularTrimmedSurface>(surface);
      !trimmed.IsNull()) {
    return occ::down_cast<Geom_Plane>(trimmed->BasisSurface());
  }
  return occ::down_cast<Geom_Plane>(surface);
}

// (mitcad#7059) A face that has the plane's normal all along the laid edge
// and is no plane itself, and the edge's curve on it: for a straight edge the
// cylinder that touches the plane along it (the kernel still sees a straight
// path with a constant normal and sweeps exact faces), for any other the
// plane written as a line moved along its other axis, with the same
// parameters.
TopoDS_Face along_plane(LaidEdge& laid, const occ::handle<Geom_Plane>& plane) {
  gp_Pnt origin;
  gp_Vec du;
  gp_Vec dv;
  plane->D1(0.0, 0.0, origin, du, dv);
  const GeomAdaptor_Curve curve(laid.curve, laid.first, laid.last);
  if (curve.GetType() == GeomAbs_Line) {
    const gp_Lin line = curve.Line();
    constexpr double kTouching = 1.0; // its radius: any
    // (The line lies opposite the cylinder's seam.)
    gp_Ax3 axes(line.Location(), line.Direction(), gp_Dir(du.Crossed(dv)).Reversed());
    axes.Translate(gp_Vec(axes.XDirection()) * kTouching);
    const double half = kTwoPi / 2.0;
    laid.pcurve = new Geom2d_Line(gp_Pnt2d(half, 0.0), gp_Dir2d(0.0, 1.0));
    const occ::handle<Geom_Surface> touching = new Geom_CylindricalSurface(axes, kTouching);
    return BRepBuilderAPI_MakeFace(touching, half - 1.0, half + 1.0, laid.first - 1.0, laid.last + 1.0,
                                   Precision::Confusion())
        .Face();
  }
  Bnd_Box2d box;
  BndLib_Add2dCurve::Add(laid.pcurve, laid.first, laid.last, 1.0, box);
  double u0 = 0.0;
  double v0 = 0.0;
  double u1 = 0.0;
  double v1 = 0.0;
  box.Get(u0, v0, u1, v1);
  const occ::handle<Geom_Curve> moved = new Geom_Line(origin, gp_Dir(du));
  const occ::handle<Geom_Surface> same = new Geom_SurfaceOfLinearExtrusion(moved, gp_Dir(dv));
  return BRepBuilderAPI_MakeFace(same, u0, u1, v0, v1, Precision::Confusion()).Face();
}

} // namespace

TopoDS_Wire on_faces(const TopoDS_Wire& wire, const std::vector<TopoDS_Face>& faces, double tolerance,
                     TopoDS_Compound& support) {
  BRepBuilderAPI_Copy copy(wire, true, false);
  const TopoDS_Wire result = TopoDS::Wire(copy.Shape());
  std::vector<LaidEdge> edges;
  for (TopExp_Explorer e(result, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    LaidEdge laid;
    laid.edge = edge;
    laid.curve = BRep_Tool::Curve(edge, laid.first, laid.last);
    if (laid.curve.IsNull()) {
      throw std::invalid_argument("a path curve has no geometry");
    }
    for (; laid.on < faces.size(); ++laid.on) {
      laid.pcurve = curve_on(faces[laid.on], laid.curve, laid.first, laid.last, tolerance);
      if (!laid.pcurve.IsNull()) {
        break;
      }
    }
    if (laid.pcurve.IsNull()) {
      throw std::invalid_argument("the path must lie on the guide surface: a path curve lies on none of its faces");
    }
    edges.push_back(laid);
  }
  // The kernel takes for each edge the first face of the support that gives a
  // curve of it, and a plane gives one of every edge: its projection. On more
  // faces than one no plane may be among them (mitcad#7059).
  const bool one_face = std::all_of(edges.begin(), edges.end(),
                                    [&](const LaidEdge& laid) { return laid.on == edges.front().on; });
  BRep_Builder builder;
  builder.MakeCompound(support);
  std::vector<bool> added(faces.size(), false);
  for (LaidEdge& laid : edges) {
    TopoDS_Face face = faces[laid.on];
    const occ::handle<Geom_Plane> plane = one_face ? occ::handle<Geom_Plane>() : plane_under(face);
    if (!plane.IsNull()) {
      face = along_plane(laid, plane);
      builder.Add(support, face);
    } else if (!added[laid.on]) {
      builder.Add(support, face);
      added[laid.on] = true;
    }
    builder.UpdateEdge(laid.edge, laid.pcurve, face, std::max(tolerance, BRep_Tool::Tolerance(laid.edge)));
  }
  return result;
}

// Fixed binormals (mitcad#397).

namespace {

// How far the surface a path sweeps along a fixed binormal reaches from
// the path (mm; mitcad#397: only its normal along the path is used).
constexpr double kBinormalReach = 10.0;

// Throws where the wire's curves (its closing joint included) meet at a
// corner: the frames on either side do not meet in a mitre.
void require_no_corners(const TopoDS_Wire& wire) {
  std::vector<std::pair<gp_Vec, gp_Vec>> ends;
  for (BRepTools_WireExplorer e(wire); e.More(); e.Next()) {
    const BRepAdaptor_Curve curve(e.Current());
    gp_Pnt p;
    gp_Vec a;
    gp_Vec b;
    curve.D1(curve.FirstParameter(), p, a);
    curve.D1(curve.LastParameter(), p, b);
    if (e.Current().Orientation() == TopAbs_REVERSED) {
      ends.emplace_back(-b, -a);
    } else {
      ends.emplace_back(a, b);
    }
  }
  const std::size_t joints =
      ends.size() < 2 ? 0 : (BRep_Tool::IsClosed(wire) ? ends.size() : ends.size() - 1);
  for (std::size_t i = 0; i < joints; ++i) {
    const gp_Vec& out = ends[i].second;
    const gp_Vec& in = ends[(i + 1) % ends.size()].first;
    if (out.Magnitude() > 0.0 && in.Magnitude() > 0.0 && out.Angle(in) > kBinormalKink) {
      throw std::invalid_argument("unsupported: a fixed binormal along a path with corners");
    }
  }
}

} // namespace

void require_binormal_frames(const TopoDS_Wire& wire, const gp_Dir& binormal) {
  const Spine spine(wire);
  constexpr int kStations = 64;
  for (int i = 0; i < spine.edge_count(); ++i) {
    for (int k = 0; k <= kStations; ++k) {
      const gp_Dir tangent = spine.edge_tangent(i, spine.edge_length(i) * k / kStations);
      if (gp_Vec(tangent).Crossed(gp_Vec(binormal)).Magnitude() < 1.0e-6) {
        throw std::invalid_argument("the path runs along the sweep's binormal");
      }
    }
  }
  require_no_corners(wire);
}

TopoDS_Compound binormal_support(const TopoDS_Wire& wire, const gp_Dir& binormal, TopoDS_Wire& spine) {
  require_no_corners(wire);
  BRepBuilderAPI_Copy copy(wire, true, false);
  spine = TopoDS::Wire(copy.Shape());
  BRep_Builder builder;
  TopoDS_Compound support;
  builder.MakeCompound(support);
  for (TopExp_Explorer e(spine, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    TopLoc_Location location;
    double first = 0.0;
    double last = 0.0;
    occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
    if (curve.IsNull()) {
      throw std::invalid_argument("a path curve has no geometry");
    }
    if (!location.IsIdentity()) {
      curve = occ::handle<Geom_Curve>::DownCast(curve->Transformed(location.Transformation()));
    }
    const gp_Dir along = edge.Orientation() == TopAbs_REVERSED ? binormal.Reversed() : binormal;
    const occ::handle<Geom_SurfaceOfLinearExtrusion> surface = new Geom_SurfaceOfLinearExtrusion(curve, along);
    BRepBuilderAPI_MakeFace face(surface, first, last, -kBinormalReach, kBinormalReach, Precision::Confusion());
    if (!face.IsDone()) {
      throw std::runtime_error("the path could not be swept along the binormal");
    }
    // (The edge's own location is taken into account by the builder.)
    builder.UpdateEdge(edge, new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(1.0, 0.0)), face.Face(),
                       BRep_Tool::Tolerance(edge));
    builder.Add(support, face.Face());
  }
  return support;
}

// Paths beside guide surfaces (mitcad#161).

bool lies_on_faces(const TopoDS_Wire& wire, const std::vector<TopoDS_Face>& faces, double tolerance) {
  for (TopExp_Explorer e(wire, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (curve.IsNull()) {
      return false;
    }
    const bool on = std::any_of(faces.begin(), faces.end(), [&](const TopoDS_Face& face) {
      return !curve_on(face, curve, first, last, tolerance).IsNull();
    });
    if (!on) {
      return false;
    }
  }
  return true;
}

// The unit normal of the faces (with their orientation) at their point
// nearest to `point`, or nothing where none is found; `to_faces` measures to
// them.
std::optional<gp_Dir> guide_normal(const TopoDS_Shape& faces, DistanceTo& to_faces, const gp_Pnt& point) {
  const BRepExtrema_DistShapeShape& distance = to_faces.measure(point);
  if (!distance.IsDone() || distance.NbSolution() < 1) {
    return std::nullopt;
  }
  const gp_Pnt on = distance.PointOnShape2(1);
  // The face the nearest point lies on (one of those at an edge or a
  // vertex), by the gap to its surface.
  std::optional<gp_Dir> best;
  double gap = std::numeric_limits<double>::infinity();
  for (TopExp_Explorer f(faces, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    if (surface.IsNull()) {
      continue;
    }
    ShapeAnalysis_Surface analysis(surface);
    const gp_Pnt2d uv = analysis.ValueOfUV(on, Precision::Confusion());
    if (analysis.Gap() >= gap) {
      continue;
    }
    gp_Pnt p;
    gp_Vec du;
    gp_Vec dv;
    surface->D1(uv.X(), uv.Y(), p, du, dv);
    const gp_Vec n = du.Crossed(dv);
    if (n.Magnitude() <= gp::Resolution()) {
      continue;
    }
    gap = analysis.Gap();
    best = face.Orientation() == TopAbs_REVERSED ? gp_Dir(n.Reversed()) : gp_Dir(n);
  }
  return best;
}

std::optional<gp_Dir> guide_normal(const TopoDS_Shape& faces, const gp_Pnt& point) {
  DistanceTo to_faces(faces);
  return guide_normal(faces, to_faces, point);
}

TopoDS_Wire normal_spine(const TopoDS_Wire& wire, const std::vector<TopoDS_Face>& faces, double offset) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const TopoDS_Face& face : faces) {
    builder.Add(compound, face);
  }
  DistanceTo to_compound(compound);
  std::vector<gp_Pnt> points;
  for (BRepTools_WireExplorer e(wire); e.More(); e.Next()) {
    const TopoDS_Edge& edge = e.Current();
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    const double length = GCPnts_AbscissaPoint::Length(curve);
    // Every half millimetre, at least 16 points an edge.
    const int n = std::clamp(static_cast<int>(std::ceil(length / 0.5)), 16, 4000);
    const bool reversed = edge.Orientation() == TopAbs_REVERSED;
    // The points of each edge after the first start after its first point
    // (the previous edge's last).
    for (int i = points.empty() ? 0 : 1; i <= n; ++i) {
      const double s = static_cast<double>(i) / n;
      const double t = reversed ? last - (last - first) * s : first + (last - first) * s;
      gp_Pnt p;
      gp_Vec d;
      curve.D1(t, p, d);
      if (d.Magnitude() <= gp::Resolution()) {
        continue;
      }
      const gp_Dir tangent(reversed ? d.Reversed() : d);
      const std::optional<gp_Dir> normal = guide_normal(compound, to_compound, p);
      if (!normal) {
        throw std::invalid_argument("the guide surface's normal is not found beside the path");
      }
      // At right angles to the path.
      const gp_Vec across = gp_Vec(*normal) - gp_Vec(tangent) * normal->Dot(tangent);
      if (across.Magnitude() <= 1.0e-6) {
        throw std::invalid_argument("the path runs along the guide surface's normal");
      }
      points.push_back(p.Translated(gp_Vec(gp_Dir(across)) * offset));
    }
  }
  if (points.size() < 2) {
    throw std::invalid_argument("the path is too short for its guide surface");
  }
  NCollection_Array1<gp_Pnt> array(1, static_cast<int>(points.size()));
  for (std::size_t i = 0; i < points.size(); ++i) {
    array.SetValue(static_cast<int>(i) + 1, points[i]);
  }
  GeomAPI_PointsToBSpline fit(array, 3, 8, GeomAbs_C2, 1.0e-6);
  if (!fit.IsDone()) {
    throw std::runtime_error("the guide surface's normal along the path could not be built");
  }
  return BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(fit.Curve()).Edge()).Wire();
}

void name_caps(FaceNamer& namer, const TopoDS_Shape& section, const NameList& names) {
  if (names.empty() || section.IsNull()) {
    return;
  }
  ShapeMap section_edges;
  TopExp::MapShapes(section, TopAbs_EDGE, section_edges);
  std::vector<TopoDS_Shape> caps;
  for (TopExp_Explorer f(namer.result(), TopAbs_FACE); f.More(); f.Next()) {
    if (namer.named(f.Current())) {
      continue;
    }
    bool bounded = f.Current().IsSame(section);
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); !bounded && e.More(); e.Next()) {
      bounded = section_edges.Contains(e.Current());
    }
    if (bounded) {
      caps.push_back(f.Current());
    }
  }
  if (caps.empty()) {
    // The nearest unnamed face.
    double best = std::numeric_limits<double>::infinity();
    for (TopExp_Explorer f(namer.result(), TopAbs_FACE); f.More(); f.Next()) {
      if (namer.named(f.Current())) {
        continue;
      }
      BRepExtrema_DistShapeShape distance(section, f.Current());
      if (distance.IsDone() && distance.Value() < best) {
        best = distance.Value();
        caps = {f.Current()};
      }
    }
  }
  for (const TopoDS_Shape& cap : caps) {
    for (const std::string& name : names) {
      namer.add(cap, name);
    }
  }
}

TopoDS_Shape oriented_solid(const TopoDS_Shape& shape, const char* what) {
  TopoDS_Solid solid;
  if (shape.ShapeType() == TopAbs_SOLID) {
    solid = TopoDS::Solid(shape);
  } else {
    TopExp_Explorer s(shape, TopAbs_SOLID);
    if (s.More()) {
      solid = TopoDS::Solid(s.Current());
    } else {
      BRep_Builder builder;
      TopoDS_Shell shell;
      TopExp_Explorer sh(shape, TopAbs_SHELL);
      if (sh.More()) {
        shell = TopoDS::Shell(sh.Current());
      } else {
        // Faces closed on themselves (a tube of one face).
        builder.MakeShell(shell);
        for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
          builder.Add(shell, f.Current());
        }
      }
      if (!BRep_Tool::IsClosed(shell)) {
        throw std::runtime_error(std::string(what) + ": no closed shell was built");
      }
      shell.Closed(true);
      builder.MakeSolid(solid);
      builder.Add(solid, shell);
    }
  }
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

void set_mode(BRepOffsetAPI_MakePipeShell& pipe, const PipeMode& mode) {
  switch (mode.kind) {
  case PipeMode::Kind::CorrectedFrenet:
    if (mode.discrete) {
      pipe.SetDiscreteMode();
    } else {
      pipe.SetMode(false);
    }
    break;
  case PipeMode::Kind::Binormal:
    pipe.SetMode(mode.binormal);
    break;
  case PipeMode::Kind::Fixed:
    pipe.SetMode(mode.fixed);
    break;
  case PipeMode::Kind::Support:
    if (!pipe.SetMode(mode.support)) {
      throw std::invalid_argument("the path does not lie on the guide surface");
    }
    break;
  case PipeMode::Kind::Auxiliary:
    // The normal towards the curve beside the spine, met in the plane at
    // right angles to the spine (`normal_spine` puts its points there), or
    // at the same fraction of its length (mitcad#539).
    pipe.SetMode(mode.auxiliary, mode.curvilinear, BRepFill_NoContact);
    break;
  case PipeMode::Kind::Frenet:
  case PipeMode::Kind::ClosedCircularFrenet:
    pipe.SetMode(true);
    break;
  case PipeMode::Kind::Carried:
    // (mitcad#3489) The carried frames' normals, by the plane rule.
    pipe.SetMode(mode.auxiliary, false, BRepFill_NoContact);
    break;
  }
  if (mode.max_segments > 0) {
    pipe.SetMaxSegments(mode.max_segments);
  }
}

bool allow_turns(PipeMode& mode, double turns, double fit_within) {
  // The pieces a turn that approximate a swept side at most, as
  // screwed_loop's. The sides need up to four a turn, halved together, so a
  // helix of some 30 turns asked for 128 of OCCT's 100: the last piece took
  // the turns that were left (four, tens of mm off), and the end's corners,
  // farther off than they are apart, were merged (mitcad#7887).
  constexpr double kPiecesPerTurn = 16.0;
  constexpr double kOcctPieces = 100.0;
  // (OCCT sets room aside for all of them: 1e5 take some 300 MB.)
  constexpr double kMostPieces = 1.0e5;
  const double pieces = std::ceil(turns * kPiecesPerTurn);
  if (!(pieces > kOcctPieces)) {
    return false;
  }
  mode.max_segments = std::max(mode.max_segments, static_cast<int>(std::min(pieces, kMostPieces)));
  mode.fit_within = fit_within;
  return true;
}

double frame_turns(const Spine& spine) {
  // Points looked at along each span, and the turn between two of them (rad)
  // that is no turning but a jump: the normal changes sides where a curve
  // bends the other way.
  constexpr int kPerSpan = 32;
  constexpr double kJump = 1.0;
  // Where a curve bends less than this part of its sharpest bend it runs
  // straight, and its normal says nothing.
  constexpr double kStraight = 1.0e-3;
  double most = 0.0;
  for (int i = 0; i < spine.edge_count(); ++i) {
    if (spine.edge_straight(i) || spine.edge_circle(i)) {
      continue;
    }
    const Spine::EdgeCurve edge = spine.edge_curve(i);
    const int spans = GeomAdaptor_Curve(edge.curve, edge.first, edge.last).NbIntervals(GeomAbs_CN);
    const int count = kPerSpan * std::max(1, spans);
    struct Bent {
      gp_Vec tangent;
      gp_Vec binormal;
      double curvature = 0.0;
    };
    std::vector<Bent> places;
    places.reserve(static_cast<std::size_t>(count));
    double sharpest = 0.0;
    for (int k = 0; k < count; ++k) {
      gp_Pnt at;
      gp_Vec first;
      gp_Vec second;
      edge.curve->D2(edge.first + (edge.last - edge.first) * (k + 0.5) / count, at, first, second);
      const double speed = first.Magnitude();
      const gp_Vec across = first.Crossed(second);
      if (speed <= gp::Resolution() || across.Magnitude() <= gp::Resolution()) {
        continue;
      }
      places.push_back({first / speed, across.Normalized(), across.Magnitude() / (speed * speed * speed)});
      sharpest = std::max(sharpest, places.back().curvature);
    }
    double turned = 0.0;
    const Bent* before = nullptr;
    for (const Bent& place : places) {
      if (place.curvature < kStraight * sharpest) {
        continue;
      }
      if (before != nullptr) {
        // The angle of the turn that takes one frame to the other.
        const double trace =
            place.tangent.Dot(before->tangent) + place.binormal.Dot(before->binormal) +
            place.binormal.Crossed(place.tangent).Dot(before->binormal.Crossed(before->tangent));
        const double angle = std::acos(std::clamp((trace - 1.0) / 2.0, -1.0, 1.0));
        if (angle < kJump) {
          turned += angle;
        }
      }
      before = &place;
    }
    most = std::max(most, turned / kTwoPi);
  }
  return most;
}

PipeMode frame_mode(bool frenet, const Path& auxiliary, bool curvilinear,
                    const std::optional<gp_Dir>& constant_binormal, const PipeMode& fallback) {
  PipeMode mode = fallback;
  if (frenet) {
    mode.kind = PipeMode::Kind::Frenet;
  } else if (!auxiliary.empty()) {
    mode.kind = PipeMode::Kind::Auxiliary;
    mode.auxiliary = path_wire(auxiliary);
    mode.curvilinear = curvilinear;
  } else if (constant_binormal) {
    mode.kind = PipeMode::Kind::Binormal;
    mode.binormal = *constant_binormal;
  }
  return mode;
}

namespace {

// The spans of the spine's B-spline curves.
int spline_spans(const TopoDS_Wire& spine) {
  int spans = 0;
  for (TopExp_Explorer e(spine, TopAbs_EDGE); e.More(); e.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
    if (curve.GetType() == GeomAbs_BSplineCurve) {
      spans += curve.NbKnots() - 1;
    }
  }
  return spans;
}

// The loop swept along the spine (pipe_shell), with corners of the spine
// made by `transition`.
ShapePtr pipe_shell_with(const NamedWire& loop, const TopoDS_Wire& spine, const PipeMode& mode,
                         const NameList& first, const NameList& last, double tolerance,
                         BRepBuilderAPI_TransitionMode transition) {
  BRepOffsetAPI_MakePipeShell pipe(spine);
  pipe.SetTolerance(tolerance, tolerance, 1.0e-2);
  set_mode(pipe, mode);
  // (Along an auxiliary curve the frames' law is approximated in at most
  // 30 pieces by default: along a spline of more spans, a Flex route's,
  // the swept surface then lay up to 0.9 mm off the path, mitcad#1713.)
  const bool check_fit = mode.check_fit || mode.kind == PipeMode::Kind::ClosedCircularFrenet;
  if (check_fit) {
    // Sharp changes of Frenet frame can require several pieces per knot
    // span. OCCT can return a solid even when that budget is exhausted.
    pipe.SetMaxSegments(std::max({120, 16 * spline_spans(spine), mode.max_segments}));
  } else if (mode.kind == PipeMode::Kind::Auxiliary) {
    pipe.SetMaxSegments(std::max({30, 4 * spline_spans(spine), mode.max_segments}));
  }
  if (transition == BRepBuilderAPI_RightCorner) {
    // Mitred from a turn of 1e-4 rad on (port patch 1662): through a smaller
    // turn than OCCT's 1e-2 rad the section keeps its frame and leans by the
    // turn (the slight kinks between the pieces of an intersection curve).
    // Rounded corners keep OCCT's 1e-2 rad.
    pipe.SetTransitionMode(transition, 1.0e-4);
  } else {
    pipe.SetTransitionMode(transition);
  }
  if (mode.place.IsNull()) {
    pipe.Add(loop.wire, false, false);
  } else {
    pipe.Add(loop.wire, mode.place, false, false);
  }
  detail::build(pipe);
  if (!pipe.IsDone()) {
    throw std::runtime_error(kNotSwept);
  }
  if (mode.fit_within > 0.0 && !(pipe.ErrorOnSurface() <= mode.fit_within)) {
    throw std::runtime_error(kTooManyTurns);
  }
  if (check_fit && !(pipe.ErrorOnSurface() <= tolerance)) {
    throw std::runtime_error("the swept surface could not be fitted within tolerance");
  }
  if (!pipe.MakeSolid()) {
    throw std::runtime_error("the swept profile does not close into a solid");
  }
  FaceNamer namer(oriented_solid(pipe.Shape(), "the sweep"));
  for (const auto& [edge, name] : loop.edges) {
    namer.generated(pipe, edge, name);
  }
  name_caps(namer, pipe.FirstShape(), first);
  name_caps(namer, pipe.LastShape(), last);
  return namer.shape();
}

// A valid solid that encloses a volume (mitcad#385: corners whose sides
// fold through each other can pass the shape check, the solid then
// enclosing a negative volume once oriented).
bool sound(const Shape& shape) {
  if (!is_valid(shape.occt())) {
    return false;
  }
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass() > 0.0;
}

// (mitcad#1564) Whether pipe_shell says what each try of the corners gave
// on the standard error, as port patch 1666's corners do: while
// MITCAD_TRACE_PIPE_CORNERS is set (read each time, so that a test can set
// it round one pipe).
bool tracing_corners() {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_TRACE_PIPE_CORNERS") != 0 || value == nullptr) {
    return false;
  }
  const bool on = value[0] != '\0';
  std::free(value);
  return on;
#else
  const char* value = std::getenv("MITCAD_TRACE_PIPE_CORNERS");
  return value != nullptr && value[0] != '\0';
#endif
}

// The trace of a try that built a shape: the checker's first problem with
// it (what makes it unsound) and its volume.
void trace_try(const char* what, const Shape& shape) {
  if (!tracing_corners()) {
    return;
  }
  std::string verdict = "valid";
  try {
    require_valid(shape.occt(), "it");
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception& problem) {
    verdict = problem.what();
  }
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  std::fprintf(stderr, "pipe try, %s corners: %s, volume %.6f\n", what, verdict.c_str(), props.Mass());
  if (verdict != "valid") {
    // The edges whose curves on a face the checker refuses: where they lie,
    // their curve's and the face's surface's types, their tolerance and how
    // far the curve on the face lies from the edge's curve.
    const BRepCheck_Analyzer analyzer(shape.occt(), true, true);
    int listed = 0;
    for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More() && listed < 8; f.Next()) {
      const TopoDS_Face face = TopoDS::Face(f.Current());
      for (TopExp_Explorer e(face, TopAbs_EDGE); e.More() && listed < 8; e.Next()) {
        const TopoDS_Edge edge = TopoDS::Edge(e.Current());
        const occ::handle<BRepCheck_Result>& result = analyzer.Result(edge);
        if (result.IsNull() || !result->IsStatusOnShape(face)) {
          continue;
        }
        bool bad = false;
        for (const BRepCheck_Status status : result->StatusOnShape(face)) {
          bad = bad || status != BRepCheck_NoError;
        }
        if (!bad) {
          continue;
        }
        ++listed;
        const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
        double first = 0.0;
        double last = 0.0;
        const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
        double off = 0.0;
        gp_Pnt middle;
        if (!curve.IsNull() && !BRep_Tool::Degenerated(edge)) {
          const BRepAdaptor_Curve on_face(edge, face);
          const BRepAdaptor_Curve in_space(edge);
          middle = in_space.Value(0.5 * (in_space.FirstParameter() + in_space.LastParameter()));
          for (int k = 0; k <= 16; ++k) {
            const double t =
                in_space.FirstParameter() + (in_space.LastParameter() - in_space.FirstParameter()) * k / 16.0;
            off = std::max(off, in_space.Value(t).Distance(on_face.Value(t)));
          }
        }
        const Geom_Curve *curve_object = curve.get();
        const Geom_Surface *surface_object = surface.get();
        std::fprintf(stderr,
                     "  refused edge on a face: middle (%.4f, %.4f, %.4f), "
                     "curve %s%s, face %s, tolerance %.3e, "
                     "curve on the face off by %.3e\n",
                     middle.X(), middle.Y(), middle.Z(),
                     curve.IsNull() ? "none" : typeid(*curve_object).name(),
                     BRep_Tool::Degenerated(edge) ? " (degenerated)" : "",
                     surface.IsNull() ? "none" : typeid(*surface_object).name(),
                     BRep_Tool::Tolerance(edge), off);
      }
    }
    // The wires the checker refuses on their face: the face's surface, and
    // each edge's ends (as the wire runs it) in space and on the face.
    int wires = 0;
    for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More() && wires < 3; f.Next()) {
      const TopoDS_Face face = TopoDS::Face(f.Current());
      for (TopExp_Explorer w(face, TopAbs_WIRE); w.More() && wires < 3; w.Next()) {
        const occ::handle<BRepCheck_Result>& result = analyzer.Result(w.Current());
        if (result.IsNull() || !result->IsStatusOnShape(face)) {
          continue;
        }
        bool bad = false;
        for (const BRepCheck_Status status : result->StatusOnShape(face)) {
          bad = bad || status != BRepCheck_NoError;
        }
        if (!bad) {
          continue;
        }
        ++wires;
        const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
        const Geom_Surface *surface_object = surface.get();
        std::fprintf(stderr, "  refused wire on a face %s (%s):\n",
                     surface.IsNull() ? "none" : typeid(*surface_object).name(),
                     face.Orientation() == TopAbs_REVERSED ? "reversed"
                                                           : "forward");
        for (TopoDS_Iterator e(w.Current()); e.More(); e.Next()) {
          const TopoDS_Edge edge = TopoDS::Edge(e.Value());
          double first = 0.0;
          double last = 0.0;
          const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
          TopoDS_Vertex start;
          TopoDS_Vertex end;
          TopExp::Vertices(edge, start, end, true);
          const bool reversed = edge.Orientation() == TopAbs_REVERSED;
          gp_Pnt2d uv0;
          gp_Pnt2d uv1;
          if (!pcurve.IsNull()) {
            uv0 = pcurve->Value(reversed ? last : first);
            uv1 = pcurve->Value(reversed ? first : last);
          }
          const gp_Pnt p0 = start.IsNull() ? gp_Pnt() : BRep_Tool::Pnt(start);
          const gp_Pnt p1 = end.IsNull() ? gp_Pnt() : BRep_Tool::Pnt(end);
          std::fprintf(stderr,
                       "    edge%s%s: from (%.4f, %.4f, %.4f) tol %.2e to (%.4f, %.4f, %.4f) tol %.2e, on the face "
                       "(%.6f, %.6f) to (%.6f, %.6f)%s\n",
                       BRep_Tool::Degenerated(edge) ? " (degenerated)" : "", reversed ? " reversed" : "", p0.X(),
                       p0.Y(), p0.Z(), start.IsNull() ? 0.0 : BRep_Tool::Tolerance(start), p1.X(), p1.Y(), p1.Z(),
                       end.IsNull() ? 0.0 : BRep_Tool::Tolerance(end), uv0.X(), uv0.Y(), uv1.X(), uv1.Y(),
                       pcurve.IsNull() ? " (no curve on the face)" : "");
        }
      }
    }
  }
  std::fflush(stderr);
}

// The trace of a try that threw.
void trace_try_error(const char* what, const std::exception_ptr& error) {
  if (!tracing_corners() || !error) {
    return;
  }
  std::string message = "an unknown error";
  try {
    std::rethrow_exception(error);
  } catch (const Standard_Failure& failure) {
    message = std::string(typeid(failure).name()) + ": " + failure.what();
  } catch (const std::exception& failure) {
    message = failure.what();
  } catch (...) {
  }
  std::fprintf(stderr, "pipe try, %s corners: threw %s\n", what, message.c_str());
  std::fflush(stderr);
}

// The loop of one closed edge on a periodic curve as two halves of it,
// their joints a quarter of the period on from its seam, each half with
// the edge's name; none for another loop.
std::optional<NamedWire> halved(const NamedWire& loop) {
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer e(loop.wire, TopAbs_EDGE); e.More(); e.Next()) {
    edges.push_back(TopoDS::Edge(e.Current()));
  }
  if (edges.size() != 1) {
    return std::nullopt;
  }
  TopLoc_Location location;
  double from = 0.0;
  double to = 0.0;
  occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edges.front(), location, from, to);
  if (curve.IsNull() || !curve->IsPeriodic() || std::abs(to - from - curve->Period()) > 1.0e-9) {
    return std::nullopt;
  }
  if (!location.IsIdentity()) {
    curve = occ::handle<Geom_Curve>::DownCast(curve->Transformed(location.Transformation()));
  }
  // Two halves from a quarter of the period on: the ends of their shared
  // vertices off the seam's line.
  const double quarter = curve->Period() / 4.0;
  BRepBuilderAPI_MakeEdge one(curve, from + quarter, from + 3.0 * quarter);
  if (!one.IsDone()) {
    return std::nullopt;
  }
  BRepBuilderAPI_MakeEdge two(curve, one.Vertex2(), one.Vertex1(), from + 3.0 * quarter, to + quarter);
  if (!two.IsDone()) {
    return std::nullopt;
  }
  BRepBuilderAPI_MakeWire wire(one.Edge(), two.Edge());
  if (!wire.IsDone()) {
    return std::nullopt;
  }
  NamedWire out;
  out.wire = wire.Wire();
  if (edges.front().Orientation() == TopAbs_REVERSED) {
    out.wire.Reverse();
  }
  for (const auto& [old, name] : loop.edges) {
    if (old.IsSame(edges.front())) {
      out.edges.emplace_back(one.Edge(), name);
      out.edges.emplace_back(two.Edge(), name);
    } else {
      out.edges.emplace_back(old, name);
    }
  }
  return out;
}

} // namespace

ShapePtr pipe_shell(const NamedWire& loop, const TopoDS_Wire& spine, const PipeMode& mode,
                    const NameList& first, const NameList& last, double tolerance, PipeCorners corners,
                    bool leaning) {
  int edges = 0;
  for (TopExp_Explorer e(spine, TopAbs_EDGE); e.More(); e.Next()) {
    ++edges;
  }
  // Corners of the spine are mitered (the sides run on until they meet) or,
  // asked for (mitcad#1448), rounded (the section turns about the corner).
  // Where that cannot be built (a slight kink, whose mitre is a sliver)
  // the other kind is tried, else the section turns through them.
  // (mitcad#1555) Turning through a corner, the section keeps the frame it
  // had before it, so along the next edge it leans from square by the
  // corner's angle. OCCT's mitres and roundings trim the two sides against
  // each other; between sides swept along curves other than lines and
  // circles this works since port patch 1661 (mitcad#1559) where their
  // intersection comes whole, and since 1663 and 1664 a mitre is cut along
  // the bisector plane where it does not; since 1666 (mitcad#1564) a
  // rounded corner's sides likewise where they overlap inside the corner.
  const bool rounded = corners == PipeCorners::Rounded;
  const BRepBuilderAPI_TransitionMode asked = rounded ? BRepBuilderAPI_RoundCorner : BRepBuilderAPI_RightCorner;
  const BRepBuilderAPI_TransitionMode instead = rounded ? BRepBuilderAPI_RightCorner : BRepBuilderAPI_RoundCorner;
  if (edges < 2) {
    return pipe_shell_with(loop, spine, mode, first, last, tolerance, asked);
  }
  ShapePtr built;
  std::exception_ptr error;
  const char* const first_try = rounded ? "rounded" : "mitered";
  try {
    built = pipe_shell_with(loop, spine, mode, first, last, tolerance, asked);
    trace_try(first_try, *built);
    if (sound(*built)) {
      return built;
    }
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    throw_if_cancelled();
    error = std::current_exception();
    trace_try_error(first_try, error);
  }
  // (mitcad#385) The mitres of a section of one closed edge can fail to
  // build from it (an ellipse whose seam vertex, at an end of its major
  // axis, lies along the normal of the path's plane): the same section as
  // two halves joined a quarter turn from that seam builds them (the
  // corners asked for, rounded ones too).
  if (const std::optional<NamedWire> other = halved(loop)) {
    const char* const halved_try = rounded ? "rounded, halved section" : "mitered, halved section";
    try {
      ShapePtr again = pipe_shell_with(*other, spine, mode, first, last, tolerance, asked);
      trace_try(halved_try, *again);
      if (sound(*again)) {
        return again;
      }
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      throw_if_cancelled();
      trace_try_error(halved_try, std::current_exception());
    }
  }
  for (const BRepBuilderAPI_TransitionMode transition : {instead, BRepBuilderAPI_Transformed}) {
    if (transition == BRepBuilderAPI_Transformed && !leaning) {
      break;
    }
    const char* const next_try = transition == BRepBuilderAPI_RoundCorner   ? "rounded"
                                 : transition == BRepBuilderAPI_RightCorner ? "mitered"
                                                                            : "turned through";
    try {
      ShapePtr other = pipe_shell_with(loop, spine, mode, first, last, tolerance, transition);
      trace_try(next_try, *other);
      if (sound(*other)) {
        return other;
      }
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      throw_if_cancelled();
      trace_try_error(next_try, std::current_exception());
    }
  }
  if (error) {
    std::rethrow_exception(error);
  }
  return built;
}

ShapePtr through_sections(const std::vector<TopoDS_Shape>& sections, const NamedWire& named,
                          const NameList& first, const NameList& last, bool ruled, bool compatible, bool solid) {
  BRepOffsetAPI_ThruSections loft(solid, ruled, 1.0e-6);
  loft.CheckCompatibility(compatible);
  loft.SetMutableInput(false);
  for (const TopoDS_Shape& section : sections) {
    if (section.ShapeType() == TopAbs_VERTEX) {
      loft.AddVertex(TopoDS::Vertex(section));
    } else {
      loft.AddWire(TopoDS::Wire(section));
    }
  }
  detail::build(loft);
  if (!loft.IsDone()) {
    throw std::runtime_error("no surface could be built through the sections");
  }
  FaceNamer namer(solid ? oriented_solid(loft.Shape(), "the loft") : loft.Shape());
  for (const auto& [edge, name] : named.edges) {
    namer.generated(loft, edge, name);
  }
  if (solid && !first.empty() && sections.front().ShapeType() != TopAbs_VERTEX) {
    name_caps(namer, loft.FirstShape(), first);
  }
  if (solid && !last.empty() && sections.back().ShapeType() != TopAbs_VERTEX) {
    name_caps(namer, loft.LastShape(), last);
  }
  return namer.shape();
}

ShapePtr with_holes(const ShapePtr& outer, const std::vector<ShapePtr>& holes, const char* what) {
  if (holes.empty()) {
    return outer;
  }
  BRepAlgoAPI_Cut cut;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(outer->occt());
  NCollection_List<TopoDS_Shape> tools;
  for (const ShapePtr& hole : holes) {
    tools.Append(hole->occt());
  }
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.SetNonDestructive(true);
  detail::build(cut);
  if (!cut.IsDone() || cut.HasErrors()) {
    throw std::runtime_error(std::string(what) + ": the holes of the profile could not be cut");
  }
  FaceNamer namer(cut.Shape());
  namer.carry(cut, *outer);
  for (const ShapePtr& hole : holes) {
    namer.carry(cut, *hole);
  }
  return namer.shape();
}

namespace {

double area_of(const TopoDS_Shape& face) { return detail::spanned_area_of(face); }

// The cap of the outer sweep with the holes' caps at the same end as its
// holes: a new face on the cap's plane, its outer wire the cap's, each
// hole cap's outer wire turned against it. Null when the face does not
// come out with the area left between them.
TopoDS_Face holed_cap(const TopoDS_Face& cap, const std::vector<TopoDS_Face>& hole_caps) {
  const TopoDS_Face forward = TopoDS::Face(cap.Oriented(TopAbs_FORWARD));
  const BRepAdaptor_Surface surface(forward);
  if (surface.GetType() != GeomAbs_Plane) {
    return {};
  }
  const gp_Dir normal = surface.Plane().Axis().Direction();
  TopoDS_Face holed = TopoDS::Face(forward.EmptyCopied());
  BRep_Builder builder;
  for (TopoDS_Iterator w(forward); w.More(); w.Next()) {
    builder.Add(holed, w.Value());
  }
  double expected = area_of(forward);
  for (const TopoDS_Face& hole_cap : hole_caps) {
    const TopoDS_Face hole_forward = TopoDS::Face(hole_cap.Oriented(TopAbs_FORWARD));
    const BRepAdaptor_Surface hole_surface(hole_forward);
    if (hole_surface.GetType() != GeomAbs_Plane) {
      return {};
    }
    expected -= area_of(hole_forward);
    // (A face's outer wire runs counter-clockwise about its surface's
    // normal, a hole's clockwise.)
    TopoDS_Wire wire = BRepTools::OuterWire(hole_forward);
    if (hole_surface.Plane().Axis().Direction().Dot(normal) > 0.0) {
      wire.Reverse();
    }
    NCollection_List<TopoDS_Shape> edges;
    for (TopExp_Explorer e(wire, TopAbs_EDGE); e.More(); e.Next()) {
      edges.Append(e.Current());
    }
    BRepLib::BuildPCurveForEdgesOnPlane(edges, holed);
    builder.Add(holed, wire);
  }
  if (std::abs(area_of(holed) - expected) > 1.0e-6 * std::max(1.0, area_of(forward))) {
    return {};
  }
  holed.Orientation(cap.Orientation());
  return holed;
}

// with_holes without the boolean: the outer sweep's sides and the holes'
// sides turned inwards closed by the outer caps with the holes' caps as
// holes in them. The sides lie apart (a wall between them), so nothing is
// cut; the boolean's intersections of the swept surfaces with each other
// took minutes (mitcad#1713). Null where the faces do not close into a
// valid solid.
ShapePtr holes_joined(const Shape& outer, const std::vector<ShapePtr>& holes, const NameList& first,
                      const NameList& last) {
  if (first.empty() || last.empty()) {
    return nullptr;
  }
  const auto named = [](const NameList& names, const std::string& name) {
    return std::find(names.begin(), names.end(), name) != names.end();
  };
  std::vector<Shape::NamedFace> faces;
  std::array<int, 2> caps{-1, -1};
  for (int i = 0; i < outer.face_count(); ++i) {
    const bool start = named(outer.face_names(i), first.front());
    const bool end = named(outer.face_names(i), last.front());
    if (start || end) {
      int& cap = caps[start ? 0 : 1];
      if (cap >= 0 || (start && end)) {
        return nullptr;
      }
      cap = i;
    } else {
      faces.push_back({outer.face(i), outer.face_names(i)});
    }
  }
  if (caps[0] < 0 || caps[1] < 0) {
    return nullptr;
  }
  std::array<gp_Pln, 2> planes;
  for (int k = 0; k < 2; ++k) {
    const BRepAdaptor_Surface surface(outer.face(caps[static_cast<std::size_t>(k)]));
    if (surface.GetType() != GeomAbs_Plane) {
      return nullptr;
    }
    planes[static_cast<std::size_t>(k)] = surface.Plane();
  }
  std::array<std::vector<TopoDS_Face>, 2> hole_caps;
  for (const ShapePtr& hole : holes) {
    // (A hole's caps are its faces without a name.)
    std::vector<TopoDS_Face> ends;
    for (int i = 0; i < hole->face_count(); ++i) {
      if (hole->face_names(i).empty()) {
        ends.push_back(hole->face(i));
      } else {
        faces.push_back({hole->face(i).Reversed(), hole->face_names(i)});
      }
    }
    if (ends.size() != 2) {
      return nullptr;
    }
    for (const TopoDS_Face& end : ends) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(end, props);
      const double to_start = planes[0].Distance(props.CentreOfMass());
      const double to_end = planes[1].Distance(props.CentreOfMass());
      const double off = std::min(to_start, to_end);
      if (off > 1.0e-5 * std::max(1.0, std::sqrt(props.Mass()))) {
        return nullptr;
      }
      hole_caps[to_start <= to_end ? 0 : 1].push_back(end);
    }
  }
  if (hole_caps[0].size() != holes.size() || hole_caps[1].size() != holes.size()) {
    return nullptr;
  }
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (const Shape::NamedFace& face : faces) {
    builder.Add(shell, face.face);
  }
  for (int k = 0; k < 2; ++k) {
    const int cap = caps[static_cast<std::size_t>(k)];
    const TopoDS_Face holed = holed_cap(outer.face(cap), hole_caps[static_cast<std::size_t>(k)]);
    if (holed.IsNull()) {
      return nullptr;
    }
    builder.Add(shell, holed);
    faces.push_back({holed, outer.face_names(cap)});
  }
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  BRepLib::OrientClosedSolid(solid);
  if (!BRepCheck_Analyzer(solid).IsValid()) {
    return nullptr;
  }
  ShapePtr joined = std::make_shared<Shape>(solid, faces);
  joined->copy_notes(outer);
  return joined;
}

} // namespace

ShapePtr with_holes_joined(const ShapePtr& outer, const std::vector<ShapePtr>& holes, const NameList& first,
                           const NameList& last, const char* what) {
  if (holes.empty()) {
    return outer;
  }
  try {
    if (ShapePtr joined = holes_joined(*outer, holes, first, last)) {
      return joined;
    }
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    // (The boolean below.)
  } catch (const std::exception&) {
    // (Likewise.)
  }
  throw_if_cancelled();
  return with_holes(outer, holes, what);
}

} // namespace mitcad::geometry::detail
