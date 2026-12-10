// SPDX-License-Identifier: MIT
// Setback distances per corner (mitcad#3952, GitHub mitcad/Mitcad#1364): a
// fillet's setback and curvature continuous (G2) corners and a chamfer's
// blend corners take the setback asked for at a listed vertex in place of
// the worked-out one there.
//
// A 40 x 30 x 20 box from the origin, its corner V at (40, 30, 20):
// - all twelve edges rounded 3 mm with setback corners: every corner is
//   listed at 4.5 mm; V at 8 ends V's three roundings in planes 8 mm from V
//   (within 1e-6 mm), the other corners stay at 4.5 mm, one valid closed
//   solid whose patch is tangent to what is around it; V listed at 4.5
//   changes nothing; V at 2 (the roundings meet 3 mm from it) is refused
//   naming V, V at 12 with (40, 30, 0) at 10 naming their 20 mm edge; 0,
//   -1, a NaN, V twice and a vertex of no body are refused;
// - V's three edges rounded 2, 3 and 4 mm (x, y, z) with setback corners:
//   worked out 6 mm, V at 7 trims all three 7 mm from V; (0, 0, 0) listed
//   is refused, no corner being set back there;
// - all twelve edges rounded 3 mm G2 with rolling ball corners: V listed at
//   its worked-out setback changes nothing, V at 8 moves its roundings' end
//   planes to 8 mm and the patch stays curvature continuous;
// - V's three edges bevelled 2 mm with blend corners: the cuts end 4 mm
//   from V in the plane x + y + z = 84, and at V at 6 mm in x + y + z = 82,
//   the corner face through the six ends of the cuts (within 1e-6 mm).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Curve2d.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

constexpr double kWidth = 40.0;
constexpr double kDepth = 30.0;
constexpr double kHeight = 20.0;
// How exactly a rounding or a cut ends where it is asked to (mm).
constexpr double kExact = 1e-6;
// The setback patch's tangency as setback_corners builds it: 10 times its
// angle (corner.cpp, kPatchAngle).
constexpr double kTangent = 0.1;
// What the G2 patch keeps to along its boundary (as
// test_fillet_g2_corners): the normals within 0.01 degree, the normal
// curvature across within 1 %.
constexpr double kNormalAngle = 0.01 * kPi / 180.0;
constexpr double kCurvatureShare = 0.01;
constexpr double kG2Radius = 3.0;

const gp_Pnt kV(kWidth, kDepth, kHeight);

void check_within(double value, double expected, double tolerance, const char* what, int line) {
  if (!(std::abs(value - expected) <= tolerance)) {
    std::fprintf(stderr, "test_fillet_setback_distances.cpp:%d: check failed: %s: %.12g != %.12g\n", line, what,
                 value, expected);
    ++failures;
  }
}

#define CHECK_WITHIN(value, expected, tolerance) check_within((value), (expected), (tolerance), #value, __LINE__)

Bnd_Box bounds_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  return box;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

// The box from the origin, its faces named B:x0, B:x1, B:y0, B:y1, B:z0,
// B:z1 by the side they lie on.
ShapePtr box() {
  const TopoDS_Shape solid = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), kWidth, kDepth, kHeight).Shape();
  std::vector<Shape::NamedFace> named;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
    bounds_of(f.Current()).Get(x1, y1, z1, x2, y2, z2);
    const auto flat = [](double a, double b) { return std::abs(a - b) < 1e-3; };
    std::string name = "B:";
    if (flat(x1, x2)) {
      name += x1 < 1.0 ? "x0" : "x1";
    } else if (flat(y1, y2)) {
      name += y1 < 1.0 ? "y0" : "y1";
    } else {
      name += z1 < 1.0 ? "z0" : "z1";
    }
    named.push_back({f.Current(), {name}});
  }
  return std::make_shared<Shape>(solid, named);
}

// The name of the body's edge from a to b (either way round); empty for none.
std::string edge_named(const Shape& body, const gp_Pnt& a, const gp_Pnt& b) {
  for (int e = 0; e < body.edge_count(); ++e) {
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(body.edge(e), first, last);
    const gp_Pnt p = BRep_Tool::Pnt(first);
    const gp_Pnt q = BRep_Tool::Pnt(last);
    if ((p.Distance(a) < 1e-6 && q.Distance(b) < 1e-6) || (p.Distance(b) < 1e-6 && q.Distance(a) < 1e-6)) {
      return body.edge_name(e);
    }
  }
  return std::string();
}

// The name of the body's vertex at p; empty for none.
std::string vertex_named(const Shape& body, const gp_Pnt& p) {
  for (int v = 0; v < body.vertex_count(); ++v) {
    if (BRep_Tool::Pnt(body.vertex(v)).Distance(p) < 1e-6) {
      return body.vertex_name(v);
    }
  }
  return std::string();
}

// V's edges: along x (to (0, 30, 20)), along y (to (40, 0, 20)) and along z
// (to (40, 30, 0)).
std::string x_edge(const Shape& body) { return edge_named(body, kV, gp_Pnt(0, kDepth, kHeight)); }
std::string y_edge(const Shape& body) { return edge_named(body, kV, gp_Pnt(kWidth, 0, kHeight)); }
std::string z_edge(const Shape& body) { return edge_named(body, kV, gp_Pnt(kWidth, kDepth, 0)); }

std::vector<std::string> all_edges(const Shape& body) {
  std::vector<std::string> edges;
  for (int e = 0; e < body.edge_count(); ++e) {
    edges.push_back(body.edge_name(e));
  }
  return edges;
}

FilletSet constant_set(const std::vector<std::string>& edges, double radius, bool curvature = false) {
  FilletSet set;
  set.edges = edges;
  set.radius = radius;
  set.curvature = curvature;
  return set;
}

// One closed valid solid.
bool closed_valid_solid(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  Ancestors faces;
  TopExp::MapShapesAndAncestors(shape.occt(), TopAbs_EDGE, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    if (!BRep_Tool::Degenerated(TopoDS::Edge(faces.FindKey(i))) && faces(i).Extent() != 2) {
      std::fprintf(stderr, "an edge with %d faces\n", faces(i).Extent());
      return false;
    }
  }
  const bool valid = BRepCheck_Analyzer(shape.occt()).IsValid();
  if (solids != 1 || !valid) {
    std::fprintf(stderr, "%d solids, %s\n", solids, valid ? "valid" : "not valid");
  }
  return solids == 1 && valid;
}

// The least and the largest coordinate (0 x, 1 y, 2 z) of the vertices of
// the faces named `name`; NaN for none.
std::pair<double, double> vertex_range(const Shape& shape, const std::string& name, int axis) {
  double least = std::numeric_limits<double>::infinity();
  double most = -std::numeric_limits<double>::infinity();
  for (const int f : shape.find_faces(name)) {
    for (TopExp_Explorer it(shape.face(f), TopAbs_VERTEX); it.More(); it.Next()) {
      const double value = BRep_Tool::Pnt(TopoDS::Vertex(it.Current())).Coord(axis + 1);
      least = std::min(least, value);
      most = std::max(most, value);
    }
  }
  if (!(least <= most)) {
    const double none = std::numeric_limits<double>::quiet_NaN();
    return {none, none};
  }
  return {least, most};
}

std::string rounding(const std::string& edge) { return face_name("F5", "fillet", edge); }

bool named_with(const Shape& shape, int face, const std::string& prefix) {
  if (face < 0) {
    return false;
  }
  for (const std::string& name : shape.face_names(face)) {
    if (name.rfind(prefix, 0) == 0) {
      return true;
    }
  }
  return false;
}

// The face's normal out of the material at (u, v), and its normal
// curvature along `direction`.
std::pair<gp_Dir, double> normal_and_curvature(const TopoDS_Face& face, const gp_Pnt2d& uv, const gp_Vec& direction) {
  const BRepAdaptor_Surface surface(face, false);
  BRepLProp_SLProps props(surface, uv.X(), uv.Y(), 2, 1e-9);
  const bool reversed = face.Orientation() == TopAbs_REVERSED;
  const gp_Dir normal = reversed ? props.Normal().Reversed() : props.Normal();
  const gp_Vec su = props.D1U();
  const gp_Vec sv = props.D1V();
  const double e = su.Dot(su);
  const double f = su.Dot(sv);
  const double g = sv.Dot(sv);
  const double tu = direction.Dot(su);
  const double tv = direction.Dot(sv);
  const double det = e * g - f * f;
  const double a = (g * tu - f * tv) / det;
  const double b = (e * tv - f * tu) / det;
  const gp_Vec n(props.Normal());
  const double l = props.D2U().Dot(n);
  const double m = props.DUV().Dot(n);
  const double nn = props.D2V().Dot(n);
  const double first = e * a * a + 2 * f * a * b + g * b * b;
  const double k = (l * a * a + 2 * m * a * b + nn * b * b) / first;
  return {normal, reversed ? -k : k};
}

// Along the boundary of the faces named with `prefix` (the corner's patch):
// the largest angle between the normals, and the largest difference of the
// normal curvatures across as a share of the larger or 1 / kG2Radius. The
// patch's own seams (both faces in it) count apart.
struct Smoothness {
  double angle = 0.0;
  double curvature = 0.0;
  double seam_angle = 0.0;
  int boundary_edges = 0;
};

Smoothness smoothness(const Shape& shape, const std::string& prefix) {
  Smoothness found;
  Ancestors faces;
  TopExp::MapShapesAndAncestors(shape.occt(), TopAbs_EDGE, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces.FindKey(i));
    if (faces(i).Extent() != 2) {
      continue;
    }
    const TopoDS_Face a = TopoDS::Face(faces(i).First());
    const TopoDS_Face b = TopoDS::Face(faces(i).Last());
    const bool corner_a = named_with(shape, shape.face_index(a), prefix);
    const bool corner_b = named_with(shape, shape.face_index(b), prefix);
    if (!corner_a && !corner_b) {
      continue;
    }
    const bool seam = corner_a && corner_b;
    found.boundary_edges += seam ? 0 : 1;
    const BRepAdaptor_Curve curve(edge);
    for (int k = 1; k < 10; ++k) {
      const double t = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 10.0;
      gp_Pnt point;
      gp_Vec tangent;
      curve.D1(t, point, tangent);
      const gp_Pnt2d on_a = BRepAdaptor_Curve2d(edge, a).Value(t);
      const gp_Pnt2d on_b = BRepAdaptor_Curve2d(edge, b).Value(t);
      const gp_Dir normal_a = normal_and_curvature(a, on_a, tangent).first;
      const gp_Vec across = gp_Vec(normal_a).Crossed(tangent).Normalized();
      const auto [na, ka] = normal_and_curvature(a, on_a, across);
      const auto [nb, kb] = normal_and_curvature(b, on_b, across);
      // (The pieces come with either orientation.)
      const double angle = std::min(na.Angle(nb), kPi - na.Angle(nb));
      if (seam) {
        found.seam_angle = std::max(found.seam_angle, angle);
        continue;
      }
      found.angle = std::max(found.angle, angle);
      const double scale = std::max({std::abs(ka), std::abs(kb), 1.0 / kG2Radius});
      found.curvature = std::max(found.curvature, std::abs(std::abs(ka) - std::abs(kb)) / scale);
    }
  }
  return found;
}

bool same_shape(const Shape& a, const Shape& b) {
  const double va = volume_of(a.occt());
  const double vb = volume_of(b.occt());
  if (a.face_count() != b.face_count() || std::abs(va - vb) > 1e-9 * std::max(1.0, std::abs(vb))) {
    std::fprintf(stderr, "not the same shape: %d / %d faces, volume %.12g / %.12g\n", a.face_count(),
                 b.face_count(), va, vb);
    return false;
  }
  for (int f = 0; f < b.face_count(); ++f) {
    for (const std::string& name : b.face_names(f)) {
      if (a.find_faces(name).empty()) {
        std::fprintf(stderr, "not the same shape: no face %s\n", name.c_str());
        return false;
      }
    }
  }
  return true;
}

double distance_of(const std::vector<CornerSetback>& corners, const std::string& vertex) {
  for (const CornerSetback& corner : corners) {
    if (corner.vertex == vertex) {
      return corner.distance;
    }
  }
  return std::numeric_limits<double>::quiet_NaN();
}

// All twelve edges rounded 3 mm with setback corners; V listed.
void test_setback_corners() {
  const ShapePtr body = box();
  const std::string v = vertex_named(*body, kV);
  CHECK(!v.empty());
  const std::vector<FilletSet> sets{constant_set(all_edges(*body), 3.0)};

  // Every corner listed at its worked-out 4.5 mm.
  const std::vector<CornerSetback> corners = fillet_setback_corners(*body, sets, false);
  CHECK(corners.size() == 8);
  for (const CornerSetback& corner : corners) {
    CHECK_WITHIN(corner.distance, 4.5, kExact);
  }
  CHECK(fillet_setback_corners(*body, sets, true).empty());

  const ShapePtr baseline = fillet("F5", *body, sets, false);
  CHECK(closed_valid_solid(*baseline));
  // The z edge's rounding at the worked-out setbacks: 4.5 mm from both ends.
  CHECK_WITHIN(vertex_range(*baseline, rounding(z_edge(*body)), 2).second, kHeight - 4.5, kExact);

  // V at 8: V's roundings end 8 mm from V, the other ends at 4.5 mm.
  const ShapePtr moved = fillet("F5", *body, sets, false, {{v, 8.0}});
  CHECK(closed_valid_solid(*moved));
  const auto x = vertex_range(*moved, rounding(x_edge(*body)), 0);
  const auto y = vertex_range(*moved, rounding(y_edge(*body)), 1);
  const auto z = vertex_range(*moved, rounding(z_edge(*body)), 2);
  CHECK_WITHIN(x.second, kWidth - 8.0, kExact);
  CHECK_WITHIN(y.second, kDepth - 8.0, kExact);
  CHECK_WITHIN(z.second, kHeight - 8.0, kExact);
  CHECK_WITHIN(x.first, 4.5, kExact);
  CHECK_WITHIN(y.first, 4.5, kExact);
  CHECK_WITHIN(z.first, 4.5, kExact);
  // An edge away from V keeps 4.5 mm at both ends.
  const std::string far = edge_named(*body, gp_Pnt(0, 0, 0), gp_Pnt(0, 0, kHeight));
  const auto upright = vertex_range(*moved, rounding(far), 2);
  CHECK_WITHIN(upright.first, 4.5, kExact);
  CHECK_WITHIN(upright.second, kHeight - 4.5, kExact);
  // The patch at V tangent to the roundings and faces around it.
  const Smoothness smooth = smoothness(*moved, face_name("F5", "corner", v));
  CHECK(smooth.boundary_edges >= 3);
  if (smooth.angle > kTangent) {
    std::fprintf(stderr, "setback patch at 8 mm: normals within %g rad\n", smooth.angle);
  }
  CHECK(smooth.angle <= kTangent);

  // V listed at its worked-out 4.5 mm changes nothing; without the list
  // the result is the baseline's again.
  CHECK(same_shape(*fillet("F5", *body, sets, false, {{v, 4.5}}), *baseline));
  CHECK(same_shape(*fillet("F5", *body, sets, false), *baseline));
}

void test_refusals() {
  const ShapePtr body = box();
  const std::string v = vertex_named(*body, kV);
  const std::string below = vertex_named(*body, gp_Pnt(kWidth, kDepth, 0));
  const std::vector<FilletSet> sets{constant_set(all_edges(*body), 3.0)};
  const auto with = [&](const std::vector<CornerSetback>& setbacks) {
    return [&body, &sets, setbacks] { fillet("F5", *body, sets, false, setbacks); };
  };
  // The roundings meet 3 mm from V: 2 mm is too small, V named.
  CHECK(throws_with(with({{v, 2.0}}), "the setback at a corner is too small"));
  CHECK(throws_with(with({{v, 2.0}}), v.c_str()));
  // 12 and 10 mm at the two ends of the 20 mm edge: the edge named.
  CHECK(throws_with(with({{v, 12.0}, {below, 10.0}}), "leave none of it between them"));
  CHECK(throws_with(with({{v, 12.0}, {below, 10.0}}), z_edge(*body).c_str()));
  // Distances that are no setback.
  CHECK(throws_with(with({{v, 0.0}}), "must be a distance greater than zero"));
  CHECK(throws_with(with({{v, -1.0}}), "must be a distance greater than zero"));
  CHECK(throws_with(with({{v, std::numeric_limits<double>::quiet_NaN()}}), "must be a distance greater than zero"));
  // V twice; a vertex of no body.
  CHECK(throws_with(with({{v, 8.0}, {v, 6.0}}), "listed twice"));
  CHECK(throws_with(with({{"V{C:a|C:b|C:c}", 8.0}}), "is not a vertex of the body"));
}

// V's three edges rounded 2, 3 and 4 mm (x, y, z): worked out 6 mm.
void test_mixed_radii() {
  const ShapePtr body = box();
  const std::string v = vertex_named(*body, kV);
  const std::vector<FilletSet> sets{constant_set({x_edge(*body)}, 2.0), constant_set({y_edge(*body)}, 3.0),
                                    constant_set({z_edge(*body)}, 4.0)};
  const std::vector<CornerSetback> corners = fillet_setback_corners(*body, sets, false);
  CHECK(corners.size() == 1);
  CHECK_WITHIN(distance_of(corners, v), 6.0, kExact);
  const ShapePtr trimmed = fillet("F5", *body, sets, false, {{v, 7.0}});
  CHECK(closed_valid_solid(*trimmed));
  CHECK_WITHIN(vertex_range(*trimmed, rounding(x_edge(*body)), 0).second, kWidth - 7.0, kExact);
  CHECK_WITHIN(vertex_range(*trimmed, rounding(y_edge(*body)), 1).second, kDepth - 7.0, kExact);
  CHECK_WITHIN(vertex_range(*trimmed, rounding(z_edge(*body)), 2).second, kHeight - 7.0, kExact);
  // No corner is set back at the origin.
  const std::string origin = vertex_named(*body, gp_Pnt(0, 0, 0));
  CHECK(throws_with([&] { fillet("F5", *body, sets, false, {{origin, 5.0}}); }, "sets no corner back"));
}

// All twelve edges rounded 3 mm G2 with rolling ball corners.
void test_g2_corners() {
  const ShapePtr body = box();
  const std::string v = vertex_named(*body, kV);
  const std::vector<FilletSet> sets{constant_set(all_edges(*body), kG2Radius, true)};
  const std::vector<CornerSetback> corners = fillet_setback_corners(*body, sets, true);
  CHECK(corners.size() == 8);
  const double worked_out = distance_of(corners, v);
  CHECK(worked_out > 3.0 && worked_out < 10.0);

  const ShapePtr baseline = fillet("F5", *body, sets, true);
  CHECK(closed_valid_solid(*baseline));
  // V listed at its worked-out setback: as without the list.
  CHECK(same_shape(*fillet("F5", *body, sets, true, {{v, worked_out}}), *baseline));

  // V at 8: its roundings' end planes 8 mm from V, curvature continuous.
  const ShapePtr moved = fillet("F5", *body, sets, true, {{v, 8.0}});
  CHECK(closed_valid_solid(*moved));
  CHECK_WITHIN(vertex_range(*moved, rounding(x_edge(*body)), 0).second, kWidth - 8.0, kExact);
  CHECK_WITHIN(vertex_range(*moved, rounding(y_edge(*body)), 1).second, kDepth - 8.0, kExact);
  CHECK_WITHIN(vertex_range(*moved, rounding(z_edge(*body)), 2).second, kHeight - 8.0, kExact);
  CHECK_WITHIN(vertex_range(*moved, rounding(z_edge(*body)), 2).first, worked_out, kExact);
  const Smoothness smooth = smoothness(*moved, face_name("F5", "corner", v));
  if (smooth.angle > kNormalAngle || smooth.curvature > kCurvatureShare || smooth.seam_angle > kNormalAngle) {
    std::fprintf(stderr, "G2 corner at 8 mm: normals %g rad, curvature %g, seams %g rad\n", smooth.angle,
                 smooth.curvature, smooth.seam_angle);
  }
  CHECK(smooth.boundary_edges >= 9);
  CHECK(smooth.angle <= kNormalAngle);
  CHECK(smooth.curvature <= kCurvatureShare);
  CHECK(smooth.seam_angle <= kNormalAngle);
  // Without the list: the baseline again.
  CHECK(same_shape(*fillet("F5", *body, sets, true), *baseline));
}

// The plane x + y + z = sum through every vertex of the faces named `name`
// (within kExact), and how many vertices there are (each once).
int vertices_in_plane(const Shape& shape, const std::string& name, double sum) {
  std::vector<gp_Pnt> found;
  for (const int f : shape.find_faces(name)) {
    for (TopExp_Explorer it(shape.face(f), TopAbs_VERTEX); it.More(); it.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(it.Current()));
      if (std::none_of(found.begin(), found.end(), [&p](const gp_Pnt& q) { return q.Distance(p) < 1e-7; })) {
        found.push_back(p);
        CHECK_WITHIN(p.X() + p.Y() + p.Z(), sum, kExact);
      }
    }
  }
  return static_cast<int>(found.size());
}

// V's three edges bevelled 2 mm with blend corners.
void test_chamfer_blend() {
  const ShapePtr body = box();
  const std::string v = vertex_named(*body, kV);
  ChamferSet set;
  set.edges = {x_edge(*body), y_edge(*body), z_edge(*body)};
  set.spec.distance = 2.0;
  const std::vector<ChamferSet> sets{set};
  const std::vector<CornerSetback> corners = chamfer_setback_corners(*body, sets, ChamferCorner::Blend);
  CHECK(corners.size() == 1);
  CHECK_WITHIN(distance_of(corners, v), 4.0, kExact);
  CHECK(chamfer_setback_corners(*body, sets, ChamferCorner::Chamfer).empty());

  const std::string patch = face_name("F5", "corner", v);
  const ShapePtr worked = chamfer("F5", *body, sets, ChamferCorner::Blend);
  CHECK(closed_valid_solid(*worked));
  CHECK(vertices_in_plane(*worked, patch, 84.0) >= 6);

  const ShapePtr moved = chamfer("F5", *body, sets, ChamferCorner::Blend, {{v, 6.0}});
  CHECK(closed_valid_solid(*moved));
  // The six ends of the cuts, 6 mm from V on the bevels' contact lines.
  CHECK(vertices_in_plane(*moved, patch, 82.0) == 6);
  const std::string bevel = face_name("F5", "chamfer", x_edge(*body));
  CHECK_WITHIN(vertex_range(*moved, bevel, 0).second, kWidth - 6.0, kExact);
  CHECK(same_shape(*chamfer("F5", *body, sets, ChamferCorner::Blend, {{v, 4.0}}), *worked));
  // Listed with another corner type, or where no corner is set back.
  const std::string origin = vertex_named(*body, gp_Pnt(0, 0, 0));
  CHECK(throws_with([&] { chamfer("F5", *body, sets, ChamferCorner::Blend, {{origin, 5.0}}); },
                    "has no blend corner at a listed vertex"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_setback_distances) {
  test::guarded("test_setback_corners", test::test_setback_corners);
  test::guarded("test_refusals", test::test_refusals);
  test::guarded("test_mixed_radii", test::test_mixed_radii);
  test::guarded("test_g2_corners", test::test_g2_corners);
  test::guarded("test_chamfer_blend", test::test_chamfer_blend);
  if (test::failures == 0) {
    std::puts("test_fillet_setback_distances: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
