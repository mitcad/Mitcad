// SPDX-License-Identifier: MIT
#include "mitcad/geometry/exact_body.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <map>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepLib.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Precision.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>

#include "history.hpp"
#include "spine.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr const char* kWhat = "exact body";
// The points along an edge its distance from its faces is read at.
constexpr int kSteps = 24;
// Where two smooth faces meet at less than this angle (radians) their edge
// is marked smooth: a plane running tangentially into a cone.
constexpr double kSmooth = 1.0e-6;

[[noreturn]] void refuse(const std::string& message) { throw std::invalid_argument(std::string(kWhat) + ": " + message); }

std::string millimetres(double value) {
  char buffer[32];
  std::snprintf(buffer, sizeof buffer, "%.3g mm", value);
  return buffer;
}

// The poles of cubic pieces through points with tangents, once
// differentiable at the knots between them: both ends, and a third of the
// tangent before and after every point.
template <typename Point, typename Vector>
std::vector<Point> cubic_poles(const std::vector<double>& params, const std::vector<Point>& points,
                               const std::vector<Vector>& tangents) {
  if (params.size() < 2 || points.size() != params.size() || tangents.size() != params.size()) {
    refuse("a curve's points do not match its parameters");
  }
  std::vector<Point> poles{points.front()};
  for (std::size_t i = 0; i < params.size(); ++i) {
    if (i > 0) {
      const double before = params[i] - params[i - 1];
      if (!(before > 0)) refuse("a curve's parameters do not rise");
      poles.push_back(points[i].Translated(tangents[i] * (-before / 3)));
    }
    if (i + 1 < params.size()) poles.push_back(points[i].Translated(tangents[i] * ((params[i + 1] - params[i]) / 3)));
  }
  poles.push_back(points.back());
  return poles;
}

NCollection_Array1<double> knots_of(const std::vector<double>& params) {
  NCollection_Array1<double> knots(1, static_cast<int>(params.size()));
  for (std::size_t i = 0; i < params.size(); ++i) knots.SetValue(static_cast<int>(i) + 1, params[i]);
  return knots;
}

NCollection_Array1<int> cubic_multiplicities(std::size_t count) {
  NCollection_Array1<int> result(1, static_cast<int>(count));
  for (int i = 1; i <= static_cast<int>(count); ++i) result.SetValue(i, 2);
  result.SetValue(1, 4);
  result.SetValue(static_cast<int>(count), 4);
  return result;
}

occ::handle<Geom_Curve> curve_of(const ExactCurve& curve) {
  switch (curve.kind) {
  case ExactCurveKind::Line: return new Geom_Line(curve.origin, curve.direction);
  case ExactCurveKind::Circle:
    if (!(curve.radius > 0)) refuse("a circle has no radius");
    return new Geom_Circle(gp_Ax2(curve.origin, curve.direction, curve.x_axis), curve.radius);
  case ExactCurveKind::Cubic: {
    const std::vector<gp_Pnt> poles = cubic_poles(curve.params, curve.points, curve.tangents);
    NCollection_Array1<gp_Pnt> array(1, static_cast<int>(poles.size()));
    for (std::size_t i = 0; i < poles.size(); ++i) array.SetValue(static_cast<int>(i) + 1, poles[i]);
    return new Geom_BSplineCurve(array, knots_of(curve.params), cubic_multiplicities(curve.params.size()), 3);
  }
  }
  refuse("an unknown kind of curve");
}

occ::handle<Geom_Surface> surface_of(const ExactSurface& surface) {
  const auto axes = [&] { return gp_Ax3(surface.origin, surface.axis, surface.x_axis); };
  switch (surface.kind) {
  case ExactSurfaceKind::Plane: return new Geom_Plane(axes());
  case ExactSurfaceKind::Cylinder:
    if (!(surface.radius > 0)) refuse("a cylinder has no radius");
    return new Geom_CylindricalSurface(axes(), surface.radius);
  case ExactSurfaceKind::Cone:
    if (!(surface.radius > 0)) refuse("a cone has no radius");
    return new Geom_ConicalSurface(axes(), surface.half_angle, surface.radius);
  case ExactSurfaceKind::Ruled: {
    const std::vector<gp_Pnt> first = cubic_poles(surface.params, surface.points[0], surface.tangents[0]);
    const std::vector<gp_Pnt> second = cubic_poles(surface.params, surface.points[1], surface.tangents[1]);
    if (!(surface.last > surface.first)) refuse("a ruled surface has no width");
    NCollection_Array2<gp_Pnt> poles(1, static_cast<int>(first.size()), 1, 2);
    for (std::size_t i = 0; i < first.size(); ++i) {
      poles.SetValue(static_cast<int>(i) + 1, 1, first[i]);
      poles.SetValue(static_cast<int>(i) + 1, 2, second[i]);
    }
    NCollection_Array1<double> across(1, 2);
    across.SetValue(1, surface.first);
    across.SetValue(2, surface.last);
    NCollection_Array1<int> ends(1, 2);
    ends.SetValue(1, 2);
    ends.SetValue(2, 2);
    return new Geom_BSplineSurface(poles, knots_of(surface.params), across,
                                   cubic_multiplicities(surface.params.size()), ends, 3, 1);
  }
  }
  refuse("an unknown kind of surface");
}

// An edge's curve on a surface; null for one a plane gives itself.
occ::handle<Geom2d_Curve> pcurve_of(const ExactUse& use) {
  if (use.params.empty()) return nullptr;
  if (use.params.size() == 2 && use.tangents.empty()) {
    if (use.points.size() != 2 || !(use.params[1] > use.params[0])) refuse("an edge's line on a face has no length");
    const double range = use.params[1] - use.params[0];
    const gp_Vec2d along(use.points[0], use.points[1]);
    const double speed = along.Magnitude() / range;
    // At the edge's own parameter a line of the surface runs at unit speed
    // where that is its length or its angle.
    if (std::abs(speed - 1) * range <= 1.0e-12 * std::max(1.0, range)) {
      const gp_Dir2d direction(along);
      return new Geom2d_Line(use.points[0].Translated(gp_Vec2d(direction) * -use.params[0]), direction);
    }
    NCollection_Array1<gp_Pnt2d> poles(1, 2);
    poles.SetValue(1, use.points[0]);
    poles.SetValue(2, use.points[1]);
    NCollection_Array1<int> ends(1, 2);
    ends.SetValue(1, 2);
    ends.SetValue(2, 2);
    return new Geom2d_BSplineCurve(poles, knots_of(use.params), ends, 1);
  }
  const std::vector<gp_Pnt2d> poles = cubic_poles(use.params, use.points, use.tangents);
  NCollection_Array1<gp_Pnt2d> array(1, static_cast<int>(poles.size()));
  for (std::size_t i = 0; i < poles.size(); ++i) array.SetValue(static_cast<int>(i) + 1, poles[i]);
  return new Geom2d_BSplineCurve(array, knots_of(use.params), cubic_multiplicities(use.params.size()), 3);
}

// How far an edge lies from a surface: from its curve on it at the same
// parameters, or from the plane.
double distance(const ExactEdge& edge, const occ::handle<Geom_Curve>& curve, const occ::handle<Geom2d_Curve>& on,
                const occ::handle<Geom_Surface>& surface) {
  double worst = 0;
  const occ::handle<Geom_Plane> plane = occ::down_cast<Geom_Plane>(surface);
  if (on.IsNull() && plane.IsNull()) refuse("an edge has no curve on a curved face");
  for (int i = 0; i <= kSteps; ++i) {
    const double t = edge.first + (edge.last - edge.first) * i / kSteps;
    const gp_Pnt at = curve->Value(t);
    if (on.IsNull()) {
      worst = std::max(worst, plane->Pln().Distance(at));
    } else {
      const gp_Pnt2d uv = on->Value(t);
      worst = std::max(worst, at.Distance(surface->Value(uv.X(), uv.Y())));
    }
  }
  return worst;
}

struct Built {
  const ExactBodySpec& spec;
  std::vector<occ::handle<Geom_Curve>> curves{};
  std::vector<TopoDS_Vertex> vertices{};
  std::vector<TopoDS_Edge> edges{};
  // The tolerance each edge's own distances ask for.
  std::vector<double> edge_tolerance{};
  // How the loops run each edge: forward, reversed.
  std::vector<std::array<int, 2>> uses{};
};

// The tolerance for something `off` its place: OCCT's confusion where it is
// nearer, else a little more than it lies off.
double tolerance_for(double off) { return std::max(Precision::Confusion(), off * 1.05); }

void check(const ExactBodySpec& spec) {
  if (spec.faces.empty()) refuse("there are no faces");
  if (!(spec.tolerance > 0) || !std::isfinite(spec.tolerance)) refuse("the tolerance must be greater than zero");
  const int vertices = static_cast<int>(spec.vertices.size());
  const int edges = static_cast<int>(spec.edges.size());
  for (const ExactEdge& edge : spec.edges) {
    if (!(edge.last > edge.first)) refuse("an edge has no length");
    for (const int v : edge.vertices) {
      if (v < 0 || v >= vertices) refuse("an edge names a vertex that is not there");
    }
  }
  for (const ExactFace& face : spec.faces) {
    if (face.loops.empty()) refuse("a face has no boundary");
    for (const auto& loop : face.loops) {
      if (loop.empty()) refuse("a face has an empty loop");
      for (const ExactUse& use : loop) {
        if (use.edge < 0 || use.edge >= edges) refuse("a face names an edge that is not there");
      }
    }
  }
}

void make_edges(Built& built) {
  const ExactBodySpec& spec = built.spec;
  std::vector<double> vertex_off(spec.vertices.size(), 0);
  for (const ExactEdge& edge : spec.edges) {
    const occ::handle<Geom_Curve> curve = curve_of(edge.curve);
    built.curves.push_back(curve);
    for (int end = 0; end < 2; ++end) {
      const auto v = static_cast<std::size_t>(edge.vertices[static_cast<std::size_t>(end)]);
      const double off = curve->Value(end == 0 ? edge.first : edge.last).Distance(spec.vertices[v]);
      if (off > spec.tolerance) refuse("an edge ends " + millimetres(off) + " off its vertex");
      vertex_off[v] = std::max(vertex_off[v], off);
    }
  }
  BRep_Builder builder;
  for (std::size_t v = 0; v < spec.vertices.size(); ++v) {
    TopoDS_Vertex vertex;
    builder.MakeVertex(vertex, spec.vertices[v], tolerance_for(vertex_off[v]));
    built.vertices.push_back(vertex);
  }
  for (std::size_t e = 0; e < spec.edges.size(); ++e) {
    const ExactEdge& edge = spec.edges[e];
    TopoDS_Edge made;
    builder.MakeEdge(made, built.curves[e], Precision::Confusion());
    builder.Add(made, built.vertices[static_cast<std::size_t>(edge.vertices[0])].Oriented(TopAbs_FORWARD));
    builder.Add(made, built.vertices[static_cast<std::size_t>(edge.vertices[1])].Oriented(TopAbs_REVERSED));
    builder.Range(made, edge.first, edge.last);
    built.edges.push_back(made);
  }
  built.edge_tolerance.assign(spec.edges.size(), Precision::Confusion());
  built.uses.assign(spec.edges.size(), std::array<int, 2>{0, 0});
}

TopoDS_Face make_face(Built& built, std::size_t index) {
  const ExactFace& input = built.spec.faces[index];
  BRep_Builder builder;
  const occ::handle<Geom_Surface> surface = surface_of(input.surface);
  TopoDS_Face face;
  builder.MakeFace(face, surface, Precision::Confusion());
  for (const auto& loop : input.loops) {
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    for (std::size_t k = 0; k < loop.size(); ++k) {
      const ExactUse& use = loop[k];
      const auto e = static_cast<std::size_t>(use.edge);
      const ExactEdge& edge = built.spec.edges[e];
      const occ::handle<Geom2d_Curve> on = pcurve_of(use);
      const double off = distance(edge, built.curves[e], on, surface);
      if (off > built.spec.tolerance) {
        refuse("an edge lies " + millimetres(off) + " off its face (" + std::to_string(index + 1) + " of " +
               std::to_string(built.spec.faces.size()) + ")");
      }
      built.edge_tolerance[e] = std::max(built.edge_tolerance[e], tolerance_for(off));
      // An edge the loop runs along twice is the seam of a closed face: its
      // curve with the edge forward first.
      const ExactUse* other = nullptr;
      for (std::size_t l = 0; l < loop.size(); ++l) {
        if (l != k && loop[l].edge == use.edge) other = &loop[l];
      }
      if (!on.IsNull()) {
        // (A seam's two curves are given once, with its forward run.)
        const bool given = other == nullptr || !use.reversed;
        if (other == nullptr) {
          builder.UpdateEdge(built.edges[e], on, face, Precision::Confusion());
        } else if (given) {
          builder.UpdateEdge(built.edges[e], on, pcurve_of(*other), face, Precision::Confusion());
        }
        if (given) builder.Range(built.edges[e], face, edge.first, edge.last);
      }
      builder.Add(wire, built.edges[e].Oriented(use.reversed ? TopAbs_REVERSED : TopAbs_FORWARD));
      ++built.uses[e][use.reversed != input.reversed ? 1 : 0];
    }
    wire.Closed(true);
    builder.Add(face, wire);
  }
  if (input.reversed) face.Reverse();
  return face;
}

} // namespace

ShapePtr exact_body(const ExactBodySpec& spec) {
  return detail::run(kWhat, [&] {
    check(spec);
    Built built{spec};
    make_edges(built);
    BRep_Builder builder;
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    // Each face is found again in the solid by its surface.
    std::map<const Geom_Surface*, std::string> names;
    for (std::size_t f = 0; f < spec.faces.size(); ++f) {
      throw_if_cancelled();
      const TopoDS_Face face = make_face(built, f);
      TopLoc_Location location;
      names[BRep_Tool::Surface(face, location).get()] = spec.faces[f].name;
      builder.Add(shell, face);
    }
    for (std::size_t e = 0; e < built.edges.size(); ++e) {
      if (built.uses[e][0] != 1 || built.uses[e][1] != 1) refuse("its faces do not close: an edge is not shared by two");
      const double tolerance = built.edge_tolerance[e];
      if (tolerance > Precision::Confusion()) {
        builder.UpdateEdge(built.edges[e], tolerance);
        // A vertex is never nearer than its edges.
        for (const int v : spec.edges[e].vertices) {
          builder.UpdateVertex(built.vertices[static_cast<std::size_t>(v)], tolerance);
        }
      }
      builder.SameRange(built.edges[e], true);
      builder.SameParameter(built.edges[e], true);
    }
    shell.Closed(true);
    const TopoDS_Shape solid = detail::oriented_solid(shell, kWhat);
    BRepLib::EncodeRegularity(solid, kSmooth);
    detail::require_valid(solid, kWhat);
    detail::FaceNamer namer(solid);
    for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
      TopLoc_Location location;
      const auto found = names.find(BRep_Tool::Surface(TopoDS::Face(it.Current()), location).get());
      if (found != names.end()) namer.add(it.Current(), found->second);
    }
    namer.finish();
    return namer.shape();
  });
}

} // namespace mitcad::geometry
