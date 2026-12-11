// SPDX-License-Identifier: MIT
// Points inside and boundary distances of a body that carries display
// meshes (`analysis_display_meshes`, mitcad#4310).
//
// The window meshes the bodies it shows into their own faces
// (io::mesh_all_in_place); mitcad-cli makes no display meshes. A face's box
// taken from its triangulation ends at the mesh's nodes, which OCCT widens
// by the deviation it measured over the triangles: zero on a plane, so a
// plane's box ends up to the display deviation inside a circular rim.
// analysis_points_inside and analysis_boundary_distances must answer the
// same for the body with and without such meshes.
//
// Parts (one ctest each):
//   cylinder: a 100 mm cylinder 10 mm high, its seam turned off the axes so
//     that the rim's mesh nodes miss the sides of the box, meshed as the
//     window meshes at its Low refinement (0.1 mm). On the side where the
//     top face's mesh box falls shortest of the rim: a point on the top face
//     1 µm inside the rim (distance 0), 1 µm inside the rim 0.5 µm under the
//     top (inside, 0.5 µm), 1 µm inside the rim at mid-height (inside,
//     1 µm), 1 µm outside it at mid-height (outside, 1 µm). Before the fix
//     the meshed body gave 1 µm for the first and the second.
//   frustum: a cone 100 mm across at its top, 60 mm at its bottom, 10 mm
//     high, meshed alike: a point on the top face 1 µm inside the rim
//     (distance 0), 3 µm inside it 0.5 µm under the top (inside, 0.5 µm to
//     the top face, nearer than the cone).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Poly_Triangulation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bridge/analysis.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad/io/mesh.hpp"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_analysis_display_meshes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The rim's radius (a 100 mm rim) and the body's height (mm).
constexpr double kRadius = 50.0;
constexpr double kHeight = 10.0;
// How far inside or outside the rim the points are (mm).
constexpr double kInset = 0.001;

// The body's axis: z, its seam turned 1 rad off the x axis, so that the
// rim's mesh nodes (evenly spaced from the seam) miss the sides of the box.
gp_Ax2 axis() { return gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ(), gp_Dir(std::cos(1.0), std::sin(1.0), 0.0)); }

TopoDS_Shape cylinder() { return BRepPrimAPI_MakeCylinder(axis(), kRadius, kHeight).Shape(); }

// Narrowing downwards: the top rim is the body's widest.
TopoDS_Shape frustum() { return BRepPrimAPI_MakeCone(axis(), 30.0, kRadius, kHeight).Shape(); }

// The planar face at the top (z = kHeight).
TopoDS_Face top_face(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::Add(face, box, false);
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 > kHeight - 1e-3) {
      return face;
    }
  }
  return TopoDS_Face();
}

// The side (+x, -x, +y or -y) where the top face's box from its display
// mesh falls shortest of its exact box, and by how much (mm).
struct Side {
  gp_Dir direction = gp::DX();
  double shortfall = 0.0;
};

Side shortest_side(const TopoDS_Face& face) {
  Bnd_Box meshed;
  BRepBndLib::Add(face, meshed);
  Bnd_Box exact;
  BRepBndLib::Add(face, exact, false);
  std::array<double, 6> m{};
  std::array<double, 6> e{};
  meshed.Get(m[0], m[1], m[2], m[3], m[4], m[5]);
  exact.Get(e[0], e[1], e[2], e[3], e[4], e[5]);
  const std::array<Side, 4> sides{{
      {gp::DX(), e[3] - m[3]},
      {gp_Dir(-1.0, 0.0, 0.0), m[0] - e[0]},
      {gp::DY(), e[4] - m[4]},
      {gp_Dir(0.0, -1.0, 0.0), m[1] - e[1]},
  }};
  return *std::max_element(sides.begin(), sides.end(),
                           [](const Side& a, const Side& b) { return a.shortfall < b.shortfall; });
}

bool all_faces_meshed(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    if (BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location).IsNull()) {
      return false;
    }
  }
  return true;
}

void add(std::vector<double>& points, const gp_Pnt& p) { points.insert(points.end(), {p.X(), p.Y(), p.Z()}); }

// The point `radial` from the axis towards `side`, at height `z`.
gp_Pnt at(const gp_Dir& side, double radial, double z) {
  return gp_Pnt(radial * side.X(), radial * side.Y(), z);
}

// One body made twice, one copy meshed as the window meshes: the probe
// points (`distances` expected of analysis_boundary_distances, `inside` of
// analysis_points_inside) asked of both, on the side where the meshed top
// face's mesh box falls shortest of the rim.
struct Case {
  std::vector<gp_Pnt> distance_points;
  std::vector<double> distances;
  std::vector<gp_Pnt> inside_points;
  std::vector<bool> inside;
};

void compare(const TopoDS_Shape& plain_shape, const TopoDS_Shape& meshed_shape, const Case& wanted) {
  const mitcad::geometry::Shape plain(plain_shape);
  const mitcad::geometry::Shape meshed(meshed_shape);
  std::vector<double> distance_points;
  for (const gp_Pnt& p : wanted.distance_points) {
    add(distance_points, p);
  }
  std::vector<double> inside_points;
  for (const gp_Pnt& p : wanted.inside_points) {
    add(inside_points, p);
  }
  const rust::Slice<const double> distance_slice(distance_points.data(), distance_points.size());
  const rust::Slice<const double> inside_slice(inside_points.data(), inside_points.size());
  const rust::Vec<double> plain_distances = mitcad::bridge::analysis_boundary_distances(plain, distance_slice);
  const rust::Vec<double> meshed_distances = mitcad::bridge::analysis_boundary_distances(meshed, distance_slice);
  const rust::Vec<bool> plain_inside = mitcad::bridge::analysis_points_inside(plain, inside_slice);
  const rust::Vec<bool> meshed_inside = mitcad::bridge::analysis_points_inside(meshed, inside_slice);
  CHECK(plain_distances.size() == wanted.distances.size());
  CHECK(meshed_distances.size() == wanted.distances.size());
  CHECK(plain_inside.size() == wanted.inside.size());
  CHECK(meshed_inside.size() == wanted.inside.size());
  if (plain_distances.size() != wanted.distances.size() || meshed_distances.size() != wanted.distances.size() ||
      plain_inside.size() != wanted.inside.size() || meshed_inside.size() != wanted.inside.size()) {
    return;
  }
  for (std::size_t k = 0; k < wanted.distances.size(); ++k) {
    std::printf("analysis_display_meshes: distance %zu: %.7f without meshes, %.7f with, %.7f wanted\n", k,
                plain_distances[k], meshed_distances[k], wanted.distances[k]);
    CHECK(std::abs(plain_distances[k] - wanted.distances[k]) < 1e-5);
    CHECK(std::abs(meshed_distances[k] - wanted.distances[k]) < 1e-5);
    CHECK(std::abs(meshed_distances[k] - plain_distances[k]) < 1e-7);
  }
  for (std::size_t k = 0; k < wanted.inside.size(); ++k) {
    std::printf("analysis_display_meshes: point %zu: %s without meshes, %s with, %s wanted\n", k,
                plain_inside[k] ? "inside" : "outside", meshed_inside[k] ? "inside" : "outside",
                wanted.inside[k] ? "inside" : "outside");
    CHECK(plain_inside[k] == wanted.inside[k]);
    CHECK(meshed_inside[k] == wanted.inside[k]);
  }
}

// The meshed copy and the side its top face's mesh box falls shortest on;
// false when the mesh is not the case (a face without a mesh, or the box
// within 3 µm of the rim on every side).
bool meshed_case(const TopoDS_Shape& shape, Side& side) {
  mitcad::io::mesh_in_place(shape, mitcad::io::MeshOptions::from(mitcad::io::Refinement::Low));
  const bool meshed = all_faces_meshed(shape);
  CHECK(meshed);
  const TopoDS_Face top = top_face(shape);
  CHECK(!top.IsNull());
  if (!meshed || top.IsNull()) {
    return false;
  }
  side = shortest_side(top);
  std::printf("analysis_display_meshes: the top face's mesh box ends %.4f mm inside the rim\n", side.shortfall);
  // The case: the mesh's box ends inside the rim by more than the points'
  // distances from it.
  CHECK(side.shortfall > 3.0 * kInset);
  return side.shortfall > 3.0 * kInset;
}

void test_cylinder() {
  const TopoDS_Shape meshed = cylinder();
  Side side;
  if (!meshed_case(meshed, side)) {
    return;
  }
  Case wanted;
  wanted.distance_points = {at(side.direction, kRadius - kInset, kHeight),
                            at(side.direction, kRadius - kInset, kHeight - 0.5 * kInset),
                            at(side.direction, kRadius - kInset, 0.5 * kHeight),
                            at(side.direction, kRadius + kInset, 0.5 * kHeight)};
  wanted.distances = {0.0, 0.5 * kInset, kInset, kInset};
  wanted.inside_points = {at(side.direction, kRadius - kInset, kHeight - 0.5 * kInset),
                          at(side.direction, kRadius - kInset, 0.5 * kHeight),
                          at(side.direction, kRadius + kInset, 0.5 * kHeight)};
  wanted.inside = {true, true, false};
  compare(cylinder(), meshed, wanted);
}

void test_frustum() {
  const TopoDS_Shape meshed = frustum();
  Side side;
  if (!meshed_case(meshed, side)) {
    return;
  }
  Case wanted;
  // 3 µm inside the rim 0.5 µm under the top: the cone (its radius 1 µm
  // less there, sloping 2 in 1) is about 0.9 µm away, the top 0.5 µm.
  wanted.distance_points = {at(side.direction, kRadius - kInset, kHeight),
                            at(side.direction, kRadius - 3.0 * kInset, kHeight - 0.5 * kInset)};
  wanted.distances = {0.0, 0.5 * kInset};
  wanted.inside_points = {at(side.direction, kRadius - 3.0 * kInset, kHeight - 0.5 * kInset),
                          at(side.direction, kRadius + kInset, kHeight - 0.5 * kInset)};
  wanted.inside = {true, false};
  compare(frustum(), meshed, wanted);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(analysis_display_meshes) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (part == "cylinder") {
    test_cylinder();
  } else if (part == "frustum") {
    test_frustum();
  } else {
    std::fprintf(stderr, "usage: analysis_display_meshes cylinder|frustum\n");
    return 2;
  }
  if (failures == 0) {
    std::printf("analysis_display_meshes: %s: all checks passed\n", part.c_str());
  }
  return failures == 0 ? 0 : 1;
}
