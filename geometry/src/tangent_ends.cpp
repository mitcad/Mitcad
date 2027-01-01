// SPDX-License-Identifier: MIT
#include "tangent_ends.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepLProp_CLProps.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Tool.hxx>
#include <ChFi3d.hxx>
#include <ChFiDS_TypeOfConcavity.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "face_join.hpp"
#include "face_select.hpp"
#include "history.hpp"
#include "measured_distance.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using ShapeList = NCollection_List<TopoDS_Shape>;

// The most edges a rounding runs on into past a selected edge's end.
constexpr std::size_t kMostEdges = 4;
// Directions square to each other, or parallel, within this (the sine).
constexpr double kSquare = 1.0e-6;
// The least the edge climbs, at its end, across the line along which the two
// faces are tangent (the sine of its angle with that line): an edge along
// that line never leaves the round face.
constexpr double kLeastClimb = 0.05;
// Of the round face's radius: how far beyond the tangent line, at most, the
// space filled may reach (a quarter circle on, the cylinder turns back).
constexpr double kMostAcross = 0.95;
constexpr double kTwoPi = 6.283185307179586;

bool holds(const std::vector<int>& list, int item) { return std::find(list.begin(), list.end(), item) != list.end(); }

gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

std::array<gp_Pnt, 2> ends_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return {curve.Value(curve.FirstParameter()), curve.Value(curve.LastParameter())};
}

double distance_to(const gp_Pnt& p, DistanceTo& shape) { return shape.distance(p).value_or(Precision::Infinite()); }

double distance_to(const gp_Pnt& p, const TopoDS_Shape& shape) {
  DistanceTo to_shape(shape);
  return distance_to(p, to_shape);
}

int solid_count(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
    ++solids;
  }
  return solids;
}

// Whether the vertex is the edge's first (its curve's first parameter).
bool at_first(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  return TopExp::FirstVertex(edge).IsSame(vertex);
}

// The unit direction in which the edge leaves its vertex.
std::optional<gp_Vec> leaving(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  const BRepAdaptor_Curve curve(edge);
  const bool first = at_first(edge, vertex);
  gp_Pnt p;
  gp_Vec d;
  curve.D1(first ? curve.FirstParameter() : curve.LastParameter(), p, d);
  if (d.Magnitude() <= gp::Resolution()) {
    return std::nullopt;
  }
  d.Normalize();
  return first ? d : d.Reversed();
}

// A vertex where the rounding of `edge` ends so.
struct End {
  int edge = -1;        // the edge that ends there
  int from = -1;        // the selected edge the rounding comes from
  std::vector<int> run; // the edges not selected it ran on into, in order
  TopoDS_Vertex vertex;
  int round = -1;  // the concave cylinder beside the edge
  int beside = -1; // the edge's other face
  int beyond = -1; // the plane the cylinder runs into
};

class Search {
public:
  Search(const Shape& body, const std::vector<int>& owner)
      : m_body(body), m_owner(owner), m_faces(body), m_continuations(body) {
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, m_edges_at);
  }

  // The vertices where the roundings of the edges `wanted` end so.
  std::vector<End> ends(const std::vector<char>& wanted) const {
    std::vector<End> found;
    for (int e = 0; e < m_body.edge_count() && e < static_cast<int>(wanted.size()); ++e) {
      if (wanted[static_cast<std::size_t>(e)] == 0 || BRep_Tool::Degenerated(edge(e))) {
        continue;
      }
      const TopoDS_Vertex first = TopExp::FirstVertex(edge(e));
      const TopoDS_Vertex last = TopExp::LastVertex(edge(e));
      if (first.IsNull() || last.IsNull() || first.IsSame(last)) {
        continue;
      }
      for (const TopoDS_Vertex& vertex : {first, last}) {
        const std::optional<End> end = from(e, vertex);
        if (end && std::none_of(found.begin(), found.end(),
                                [&](const End& other) { return other.vertex.IsSame(end->vertex); })) {
          found.push_back(*end);
        }
      }
    }
    return found;
  }

private:
  const TopoDS_Edge& edge(int e) const { return TopoDS::Edge(m_body.edge(e)); }
  const TopoDS_Face& face(int f) const { return m_body.face(f); }

  // The edges at a vertex; none where a face narrows to a point there.
  std::vector<int> edges_at(const TopoDS_Vertex& vertex) const {
    std::vector<int> found;
    if (!m_edges_at.Contains(vertex)) {
      return found;
    }
    for (const TopoDS_Shape& other : m_edges_at.FindFromKey(vertex)) {
      const int e = m_body.edge_index(other);
      if (e < 0 || BRep_Tool::Degenerated(TopoDS::Edge(other))) {
        return {};
      }
      if (!holds(found, e)) {
        found.push_back(e);
      }
    }
    return found;
  }

  bool selected(int e) const {
    return e < static_cast<int>(m_owner.size()) && m_owner[static_cast<std::size_t>(e)] >= 0;
  }

  bool convex(int e) const {
    const std::vector<int> pair = m_faces.at(e);
    return pair.size() == 2 && pair[0] != pair[1] &&
           ChFi3d::DefineConnectType(edge(e), face(pair[0]), face(pair[1]), 1.0e-4, false) == ChFiDS_Convex;
  }

  // From the selected edge `e` over its end `vertex`, edge by edge.
  std::optional<End> from(int e, TopoDS_Vertex vertex) const {
    End end;
    end.from = e;
    int current = e;
    for (std::size_t step = 0; step <= kMostEdges; ++step) {
      const std::vector<int> here = edges_at(vertex);
      if (here.empty() ||
          std::any_of(here.begin(), here.end(), [&](int other) { return other != current && selected(other); })) {
        return std::nullopt;
      }
      if (closes(end, current, vertex, here)) {
        return end;
      }
      int next = -1;
      for (const int other : m_continuations.next(current)) {
        if (!holds(here, other)) {
          continue; // (at the edge's other end)
        }
        if (next >= 0) {
          return std::nullopt;
        }
        next = other;
      }
      if (next < 0 || next == e || holds(end.run, next) || !rises(current, next, vertex)) {
        return std::nullopt;
      }
      const TopoDS_Vertex far = at_first(edge(next), vertex) ? TopExp::LastVertex(edge(next))
                                                             : TopExp::FirstVertex(edge(next));
      if (far.IsNull() || far.IsSame(vertex)) {
        return std::nullopt;
      }
      end.run.push_back(next);
      current = next;
      vertex = far;
    }
    return std::nullopt;
  }

  // Whether the edge `next`, which continues `current` tangentially at
  // `vertex`, bends towards the open side of a face beside `current` that it
  // does not border: the material rises there before a rounding of `current`
  // carried straight on, which can therefore not end at the vertex.
  bool rises(int current, int next, const TopoDS_Vertex& vertex) const {
    const BRepAdaptor_Curve curve(edge(next));
    BRepLProp_CLProps props(curve, BRep_Tool::Parameter(vertex, edge(next)), 2, Precision::Confusion());
    if (!props.IsTangentDefined() || props.Curvature() < Precision::Confusion()) {
      return false;
    }
    gp_Pnt centre;
    props.CentreOfCurvature(centre);
    const gp_Vec to_centre(BRep_Tool::Pnt(vertex), centre);
    const std::vector<int> bordered = m_faces.at(next);
    for (const int f : m_faces.at(current)) {
      if (!holds(bordered, f)) {
        const gp_Dir out = normal_on_edge(face(f), edge(current), at_first(edge(current), vertex) ? 0.0 : 1.0);
        if (to_centre.Dot(gp_Vec(out)) > 0.5 * to_centre.Magnitude()) {
          return true;
        }
      }
    }
    return false;
  }

  // Whether the edge `current` ends at `vertex`, with the edges `here`, where
  // a cylinder beside it runs tangentially into a plane: then `end` holds
  // the vertex and its faces.
  bool closes(End& end, int current, const TopoDS_Vertex& vertex, const std::vector<int>& here) const {
    const std::vector<int> pair = m_faces.at(current);
    if (here.size() != 3 || pair.size() != 2 || pair[0] == pair[1]) {
      return false;
    }
    const auto across = [&](int e, int f) {
      const std::vector<int> two = m_faces.at(e);
      if (two.size() != 2 || two[0] == two[1]) {
        return -1;
      }
      return two[0] == f ? two[1] : two[1] == f ? two[0] : -1;
    };
    for (const std::size_t k : {std::size_t{0}, std::size_t{1}}) {
      const int round = pair[k];
      const int beside = pair[1 - k];
      int smooth = -1;
      int on = -1;
      for (const int e : here) {
        if (e != current) {
          smooth = across(e, round) >= 0 ? e : smooth;
          on = across(e, beside) >= 0 ? e : on;
        }
      }
      if (smooth < 0 || on < 0 || smooth == on) {
        continue;
      }
      const int beyond = across(smooth, round);
      if (beyond == beside || beyond != across(on, beside) ||
          BRepAdaptor_Surface(face(round), false).GetType() != GeomAbs_Cylinder ||
          BRepAdaptor_Surface(face(beyond), false).GetType() != GeomAbs_Plane ||
          !is_smooth(edge(smooth), face(round), face(beyond)) || !convex(current) || !convex(on)) {
        continue;
      }
      const std::optional<gp_Vec> back = leaving(edge(current), vertex);
      const std::optional<gp_Vec> ahead = leaving(edge(on), vertex);
      if (!back || !ahead || back->Angle(ahead->Reversed()) > kTangentChainAngle) {
        continue;
      }
      end.edge = current;
      end.vertex = vertex;
      end.round = round;
      end.beside = beside;
      end.beyond = beyond;
      return true;
    }
    return false;
  }

  const Shape& m_body;
  const std::vector<int>& m_owner;
  EdgeFaces m_faces;
  EdgeContinuations m_continuations;
  NCollection_IndexedDataMap<TopoDS_Shape, ShapeList, TopTools_ShapeMapHasher> m_edges_at;
};

// One boolean of solids that leaves them as they are; none where it fails.
std::optional<TopoDS_Shape> joined(BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& argument,
                                   const std::vector<TopoDS_Shape>& with) {
  ShapeList arguments;
  ShapeList tools;
  arguments.Append(argument);
  for (const TopoDS_Shape& tool : with) {
    tools.Append(tool);
  }
  operation.SetArguments(arguments);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.SetRunParallel(false);
  build(operation);
  if (!operation.IsDone() || operation.HasErrors()) {
    return std::nullopt;
  }
  return operation.Shape();
}

// The space past one end: between the plane (`beyond`) and the cylinder
// (`round`) continued past it, beside the face `beside`.
//
// Everything is told in the plane, as the other face is square to it: a
// place by its length `s` along that face from the vertex (forward, the way
// the edge runs) and by its distance `off` from the face into the material.
// `across` is how far a place lies beyond the line along which the two faces
// are tangent; there the cylinder is R - sqrt(R^2 - across^2) above the
// plane, on the open side.
class Space {
public:
  // `why` says what does not fit; empty where all does.
  Space(const Shape& body, const End& end, double radius, double tolerance, std::string& why)
      : m_radius(radius) {
    const double near = 10.0 * tolerance;
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(end.edge));
    const gp_Pnt at = BRep_Tool::Pnt(end.vertex);
    const TopoDS_Face& beyond = body.face(end.beyond);
    m_out = gp_Vec(planar_normal(beyond, BRepAdaptor_Surface(beyond, false).Plane()));
    const gp_Cylinder cylinder = BRepAdaptor_Surface(body.face(end.round), false).Cylinder();
    m_round = cylinder.Radius();
    m_line = gp_Vec(cylinder.Axis().Direction());
    if (std::abs(m_line.Dot(m_out)) > kSquare) {
      why = "the round face's axis is not parallel to the plane";
      return;
    }
    // (The cylinder's axis lies in front of the plane by its radius,
    // straight over the vertex: the cylinder curves away from the body on
    // both sides of the line where it touches the plane.)
    const gp_Pnt origin = cylinder.Axis().Location();
    m_centre = origin.Translated(m_line * gp_Vec(origin, at).Dot(m_line));
    m_touch = m_centre.Translated(m_out * -m_round);
    if (m_touch.Distance(at) > near) {
      why = "the round face, continued, does not lie outside the body beyond the plane";
      return;
    }
    const std::optional<gp_Vec> back = leaving(edge, end.vertex);
    if (!back) {
      why = "the edge has no direction at its end";
      return;
    }
    const gp_Vec ahead = back->Reversed();
    m_up = m_out.Crossed(m_line);
    m_up.Normalize();
    if (m_up.Dot(ahead) < 0.0) {
      m_up.Reverse();
    }
    if (m_up.Dot(ahead) < kLeastClimb) {
      why = "the edge runs along the line where the faces are tangent";
      return;
    }
    // The other face: a plane, or a cylinder, square to the plane.
    const TopoDS_Face& beside = body.face(end.beside);
    const gp_Vec into =
        gp_Vec(normal_on_edge(beside, edge, at_first(edge, end.vertex) ? 0.0 : 1.0)).Reversed();
    if (std::abs(into.Dot(m_out)) > kSquare) {
      why = "the edge's other face is not square to the plane";
      return;
    }
    const BRepAdaptor_Surface surface(beside, false);
    if (surface.GetType() == GeomAbs_Plane) {
      m_into = into;
      m_forward = m_out.Crossed(into);
    } else if (surface.GetType() == GeomAbs_Cylinder) {
      const gp_Cylinder wall = surface.Cylinder();
      const gp_Vec axis(wall.Axis().Direction());
      if (axis.Crossed(m_out).Magnitude() > kSquare) {
        why = "the edge's other face is not square to the plane";
        return;
      }
      m_wall = wall.Radius();
      const gp_Pnt location = wall.Axis().Location();
      m_middle = location.Translated(axis * (gp_Vec(location, m_touch).Dot(m_out) / axis.Dot(m_out)));
      m_into = gp_Vec(m_middle, m_touch);
      if (std::abs(m_into.Magnitude() - m_wall) > near) {
        why = "the edge's end is off its other face";
        return;
      }
      m_into.Normalize();
      m_side = m_into.Dot(into) > 0.0 ? 1.0 : -1.0;
      m_forward = m_out.Crossed(m_into);
    } else {
      why = "the edge's other face is no plane or cylinder";
      return;
    }
    m_forward.Normalize();
    if (m_forward.Dot(ahead) < 0.0) {
      m_forward.Reverse();
    }
    // Where the ball thins out: its centre is a radius off both faces, and
    // its contact on the other face is as high as its centre. That comes
    // back to the plane where the centre is this far across.
    const double gone = std::sqrt(m_radius * (2.0 * m_round + m_radius));
    // (The contact on the cylinder lies towards its axis from the centre,
    // the space reaches a quarter of the radius farther.)
    m_width = m_radius * (1.25 + gone / (m_round + m_radius));
    if (m_wall > 0.0 && m_side < 0.0 && m_width > 0.9 * m_wall) {
      why = "the edge's other face bends more tightly than the rounding is wide";
      return;
    }
    const double turn = m_wall > 0.0 ? kTwoPi * m_wall : 2.0 * (gone + m_radius) / kLeastClimb;
    const double step = std::max(0.01 * m_radius, turn / 20000.0);
    double out = 0.0;
    while (std::abs(across(out, m_radius)) < gone) {
      out += step;
      if (out > turn) {
        why = "the rounding never leaves the body behind the plane";
        return;
      }
    }
    m_to = out + m_radius;
    // Back from the vertex to where the whole width lies on the round face's
    // own side, so that the space begins along the tangent line.
    m_from = -0.05 * m_radius;
    while (across(m_from, 0.0) > -10.0 * tolerance || across(m_from, m_width) > -0.05 * m_radius) {
      m_from -= 0.05 * m_radius;
      if (m_from < -0.25 * turn) {
        why = "the space beside the edge does not begin at the tangent line";
        return;
      }
    }
    if (m_wall > 0.0 && m_to - m_from > 0.95 * turn) {
      why = "the rounding runs round the whole of the edge's other face";
      return;
    }
    // How far the space reaches across on the one side of the tangent line,
    // and, where the other face brings it back over the line, on the other.
    constexpr int kSamples = 400;
    double top = 0.0;
    for (int i = 0; i <= kSamples; ++i) {
      const double s = m_from + (m_to - m_from) * i / kSamples;
      if (across(s, 0.0) > across(top, 0.0)) {
        top = s;
      }
      for (const double off : {0.0, m_width}) {
        m_ahead = std::max(m_ahead, across(s, off));
        const double along = gp_Vec(m_touch, place(s, off)).Dot(m_line);
        m_low = std::min(m_low, along);
        m_high = std::max(m_high, along);
      }
    }
    m_top = top;
    for (int i = 0; i <= kSamples; ++i) {
      const double s = m_top + (m_to - m_top) * i / kSamples;
      for (const double off : {0.0, m_width}) {
        m_behind = std::max(m_behind, -across(s, off));
      }
    }
    if (std::max(m_ahead, m_behind) + 0.25 * m_radius > kMostAcross * m_round) {
      why = "the rounding is too wide for the round face beside it";
    }
  }

  // The space's solids: one, or two that touch along the tangent line. Empty
  // where a boolean fails.
  std::vector<TopoDS_Shape> solids(double tolerance) const {
    std::vector<TopoDS_Shape> found;
    const auto add = [&](double side, double reach, double from) {
      BRepAlgoAPI_Common common;
      const std::optional<TopoDS_Shape> part =
          joined(common, wedge(side, reach + 0.25 * m_radius), {strip(from, m_to)});
      if (part) {
        for (TopExp_Explorer ex(*part, TopAbs_SOLID); ex.More(); ex.Next()) {
          found.push_back(ex.Current());
        }
      }
      return part.has_value();
    };
    if (!add(1.0, m_ahead, m_from) || (m_behind > 10.0 * tolerance && !add(-1.0, m_behind, m_top))) {
      return {};
    }
    return found;
  }

  // Where the edge between the other face and the cylinder continued leaves
  // the space.
  gp_Pnt tip() const { return place(m_to, 0.0).Translated(m_out * height(across(m_to, 0.0))); }

private:
  gp_Pnt place(double s, double off) const {
    if (m_wall > 0.0) {
      const double angle = s / m_wall;
      const double r = m_wall + m_side * off;
      return m_middle.Translated(m_into * (r * std::cos(angle)) + m_forward * (r * std::sin(angle)));
    }
    return m_touch.Translated(m_forward * s + m_into * off);
  }

  double across(double s, double off) const { return gp_Vec(m_touch, place(s, off)).Dot(m_up); }

  double height(double away) const { return m_round - std::sqrt(m_round * m_round - away * away); }

  // Between the plane and the cylinder on one side of the tangent line, up
  // to `reach` from it, along all of the space.
  TopoDS_Shape wedge(double side, double reach) const {
    const gp_Vec back = m_line * (m_low - m_radius);
    const gp_Vec away = m_up * side;
    const gp_Pnt a = m_touch.Translated(back);
    const gp_Pnt b = a.Translated(away * reach);
    const gp_Pnt c = b.Translated(m_out * height(reach));
    const gp_Vec down = m_out.Reversed();
    const gp_Circ circle(gp_Ax2(m_centre.Translated(back), gp_Dir(down.Crossed(away)), gp_Dir(down)), m_round);
    const TopoDS_Edge flat = BRepBuilderAPI_MakeEdge(a, b).Edge();
    const TopoDS_Edge rise = BRepBuilderAPI_MakeEdge(b, c).Edge();
    const TopoDS_Edge arc = BRepBuilderAPI_MakeEdge(circle, 0.0, std::asin(reach / m_round)).Edge();
    return prism(BRepBuilderAPI_MakeWire(flat, rise, arc).Wire(), m_line * (m_high - m_low + 2.0 * m_radius));
  }

  // The strip of the plane beside the other face from `from` to `to`, raised
  // from a little behind the plane to past the cylinder.
  TopoDS_Shape strip(double from, double to) const {
    const gp_Vec behind = m_out * -m_radius;
    const gp_Pnt a = place(from, 0.0).Translated(behind);
    const gp_Pnt b = place(to, 0.0).Translated(behind);
    const gp_Pnt c = place(to, m_width).Translated(behind);
    const gp_Pnt d = place(from, m_width).Translated(behind);
    const auto between = [&](const gp_Pnt& p, const gp_Pnt& q, double off) -> TopoDS_Edge {
      if (m_wall > 0.0) {
        const gp_Circ circle(
            gp_Ax2(m_middle.Translated(behind), gp_Dir(m_into.Crossed(m_forward)), gp_Dir(m_into)),
            m_wall + m_side * off);
        return BRepBuilderAPI_MakeEdge(circle, from / m_wall, to / m_wall).Edge();
      }
      return BRepBuilderAPI_MakeEdge(p, q).Edge();
    };
    const TopoDS_Edge inner = between(a, b, 0.0);
    const TopoDS_Edge outer = between(d, c, m_width);
    const TopoDS_Edge far = BRepBuilderAPI_MakeEdge(b, c).Edge();
    const TopoDS_Edge close = BRepBuilderAPI_MakeEdge(d, a).Edge();
    return prism(BRepBuilderAPI_MakeWire(inner, far, outer, close).Wire(), m_out * (m_round + 2.0 * m_radius));
  }

  static TopoDS_Shape prism(const TopoDS_Wire& outline, const gp_Vec& along) {
    return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline, true).Face(), along).Shape();
  }

  double m_radius = 0.0; // the rounding's
  double m_round = 0.0;  // the round face's
  double m_wall = 0.0;   // the other face's; 0 for a plane
  double m_side = 1.0;   // 1: the material lies outside the other face, -1: inside
  double m_width = 0.0;
  double m_from = 0.0;
  double m_to = 0.0;
  double m_top = 0.0;    // where the other face is farthest across
  double m_ahead = 0.0;  // how far across the space reaches
  double m_behind = 0.0; // the same on the tangent line's other side
  double m_low = 0.0;    // along the tangent line, from the vertex
  double m_high = 0.0;
  gp_Vec m_out;     // out of the plane's material
  gp_Vec m_line;    // along the tangent line
  gp_Vec m_up;      // across it, the way the edge runs
  gp_Vec m_into;    // into the material from the other face (a cylinder: away from its axis)
  gp_Vec m_forward; // along the other face at the vertex
  gp_Pnt m_centre;  // on the round face's axis, over the vertex
  gp_Pnt m_touch;   // on the tangent line, the vertex
  gp_Pnt m_middle;  // on the other face's axis, in the plane
};

// The edge of `on` that runs where `edge` runs, or holds it as a part of its
// length; -1 where there is none.
int edge_holding(const Shape& on, const TopoDS_Edge& edge, double tolerance) {
  const std::array<gp_Pnt, 2> own = ends_of(edge);
  const gp_Pnt middle = middle_of(edge);
  for (int i = 0; i < on.edge_count(); ++i) {
    const TopoDS_Edge& candidate = TopoDS::Edge(on.edge(i));
    if (BRep_Tool::Degenerated(candidate)) {
      continue;
    }
    const double near = tolerance + BRep_Tool::Tolerance(candidate);
    if (distance_to(middle, candidate) <= near && distance_to(own[0], candidate) <= near &&
        distance_to(own[1], candidate) <= near) {
      return i;
    }
  }
  return -1;
}

std::optional<TangentEnds> filled(const Shape& body, const std::vector<int>& owner, const std::vector<double>& radii,
                                  bool before_run_out, std::string& why) {
  std::vector<char> wanted(owner.size(), 0);
  bool any = false;
  for (std::size_t e = 0; e < owner.size(); ++e) {
    const int s = owner[e];
    if (s >= 0 && s < static_cast<int>(radii.size()) && radii[static_cast<std::size_t>(s)] > 0.0) {
      wanted[e] = 1;
      any = true;
    }
  }
  if (!any || solid_count(body.occt()) != 1) {
    return std::nullopt;
  }
  const std::vector<End> ends = Search(body, owner).ends(wanted);
  if (ends.empty()) {
    return std::nullopt;
  }
  if (before_run_out && std::any_of(ends.begin(), ends.end(), [&](const End& end) {
        return end.run.empty() ||
               BRepAdaptor_Surface(body.face(end.beside), false).GetType() != GeomAbs_Cylinder;
      })) {
    return std::nullopt;
  }
  throw_if_cancelled();
  const std::string found = std::to_string(ends.size()) + " end(s) where a round face runs into a plane: ";
  const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(body.occt(), TopAbs_VERTEX));
  const double before = std::abs(closed_volume_of(body.occt()));
  const double least = 1.0e-9 * std::max(1.0, before);
  std::vector<TopoDS_Shape> spaces;
  std::vector<gp_Pnt> tips;
  double added = 0.0;
  for (const End& end : ends) {
    why = found + "failed laying out the space past one";
    std::string misfit;
    const Space space(body, end, radii[static_cast<std::size_t>(owner[static_cast<std::size_t>(end.from)])],
                      tolerance, misfit);
    if (!misfit.empty()) {
      why = found + misfit;
      return std::nullopt;
    }
    const std::vector<TopoDS_Shape> parts = space.solids(tolerance);
    if (parts.empty()) {
      why = found + "the space past one is not built";
      return std::nullopt;
    }
    for (const TopoDS_Shape& part : parts) {
      const double volume = std::abs(closed_volume_of(part));
      if (!(volume > least)) {
        continue;
      }
      BRepAlgoAPI_Common common;
      const std::optional<TopoDS_Shape> taken = joined(common, part, {body.occt()});
      const double held = taken ? std::abs(volume_of(*taken)) : Precision::Infinite();
      if (held > least + 1.0e-6 * volume) {
        why = found + "the body stands in the space past one: " + std::to_string(held) + " of " +
              std::to_string(volume);
        return std::nullopt;
      }
      spaces.push_back(part);
      added += volume;
    }
    tips.push_back(space.tip());
  }
  if (spaces.empty()) {
    why = found + "no space past them";
    return std::nullopt;
  }
  throw_if_cancelled();
  // The body with the spaces filled, the cylinders' faces going on into them
  // and the edges with them: one face and one edge each.
  why = found + "failed filling the spaces";
  BRepAlgoAPI_Fuse fuse;
  fuse.SetToFillHistory(true);
  const std::optional<TopoDS_Shape> fused = joined(fuse, body.occt(), spaces);
  if (!fused) {
    return std::nullopt;
  }
  FaceNamer namer(*fused);
  namer.carry(*fuse.History(), body);
  namer.finish();
  ShapePtr whole = join_same_surfaces(namer.shape());
  if (whole) {
    if (const ShapePtr one = joined_at_points_left(*whole, body)) {
      whole = one;
    }
  }
  if (!whole || solid_count(whole->occt()) != 1 || !BRepCheck_Analyzer(whole->occt()).IsValid() ||
      std::abs(std::abs(closed_volume_of(whole->occt())) - before - added) > 1.0e-6 * std::max(1.0, before)) {
    why = found + "with the spaces filled no valid solid of the right volume: " +
          (whole ? std::to_string(solid_count(whole->occt())) + " solid(s), volume " +
                       std::to_string(std::abs(closed_volume_of(whole->occt())))
                 : std::string("none")) +
          ", expected " + std::to_string(before + added);
    return std::nullopt;
  }
  why = found + "failed finding the edges on the body filled";
  TangentEnds out;
  const Shape& on = *whole;
  const double near = 10.0 * tolerance;
  std::vector<int>& sets = out.cutouts.owner;
  sets.assign(static_cast<std::size_t>(on.edge_count()), -1);
  out.images.assign(static_cast<std::size_t>(body.edge_count()), -1);
  const auto place = [&](int e, int set) {
    const int image = edge_holding(on, TopoDS::Edge(body.edge(e)), near);
    if (image < 0) {
      return false;
    }
    sets[static_cast<std::size_t>(image)] = set;
    out.images[static_cast<std::size_t>(e)] = image;
    return true;
  };
  for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    const int set = owner[static_cast<std::size_t>(e)];
    if (set >= 0 && !BRep_Tool::Degenerated(TopoDS::Edge(body.edge(e))) && !place(e, set)) {
      why = found + "a selected edge is not on the body filled";
      return std::nullopt;
    }
  }
  const EdgeContinuations continuations(on);
  DistanceTo to_body(body.occt());
  for (std::size_t k = 0; k < ends.size(); ++k) {
    const End& end = ends[k];
    const int set = owner[static_cast<std::size_t>(end.from)];
    if (end.run.empty()) {
      out.run_on.emplace_back(out.images[static_cast<std::size_t>(end.edge)], end.from);
    }
    for (const int e : end.run) {
      if (!place(e, set)) {
        why = found + "an edge the rounding runs on into is not on the body filled";
        return std::nullopt;
      }
      out.run_into.emplace_back(e, end.from);
      out.run_on.emplace_back(out.images[static_cast<std::size_t>(e)], end.from);
    }
    // On through the space, where the edge is in pieces there.
    std::vector<int> run = {out.images[static_cast<std::size_t>(end.edge)]};
    bool through = false;
    for (std::size_t i = 0; i < run.size(); ++i) {
      const std::array<gp_Pnt, 2> tail = ends_of(TopoDS::Edge(on.edge(run[i])));
      through = through || std::min(tail[0].Distance(tips[k]), tail[1].Distance(tips[k])) <= 10.0 * near;
      for (const int next : continuations.next(run[i])) {
        if (sets[static_cast<std::size_t>(next)] >= 0 ||
            distance_to(middle_of(TopoDS::Edge(on.edge(next))), to_body) <= tolerance) {
          continue;
        }
        sets[static_cast<std::size_t>(next)] = set;
        out.run_on.emplace_back(next, end.from);
        run.push_back(next);
      }
    }
    if (!through) {
      why = found + "the edge does not go on through the space filled";
      return std::nullopt;
    }
    for (const int f : {end.round, end.beyond, end.beside}) {
      if (!holds(out.cutouts.faces, f)) {
        out.cutouts.faces.push_back(f);
      }
    }
  }
  out.cutouts.body = whole;
  // (Copies: the body filled may share the spaces' own faces.)
  std::vector<TopoDS_Shape> tools;
  for (const TopoDS_Shape& space : spaces) {
    tools.push_back(BRepBuilderAPI_Copy(space).Shape());
  }
  out.cutouts.recut = compound_of(tools);
  // (The two solids of a space touch along the tangent line: one after the
  // other, and what of no volume that leaves there dropped.)
  out.cutouts.one_by_one = true;
  out.cutouts.past_pointed_ends = true;
  why.clear();
  return out;
}

} // namespace

std::optional<TangentEnds> fill_tangent_ends(const Shape& body, const std::vector<int>& owner,
                                             const std::vector<double>& radii, bool before_run_out,
                                             std::string& why) {
  why.clear();
  throw_if_cancelled();
  try {
    OCC_CATCH_SIGNALS
    return filled(body, owner, radii, before_run_out, why);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure& failure) {
    if (!why.empty()) {
      why += std::string(": ") + failure.what();
    }
    return std::nullopt;
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const std::exception& error) {
    if (!why.empty()) {
      why += std::string(": ") + error.what();
    }
    return std::nullopt;
  }
}

} // namespace mitcad::geometry::detail
