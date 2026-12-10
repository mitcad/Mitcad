// SPDX-License-Identifier: MIT
// Port patch 3689: a rounding's ball rolls on the sharp far edge of the
// narrow face beside its edge (a cliff) where the faces past that edge go
// on tangentially to a face the ball would touch (mitcad#3689).
//
// A knob revolved about z: a tube (radius 2.25 to 5, z 0 to 6), a flange
// out to radius 7.5 up to z = 16 whose foot is chamfered 2.5 and whose top
// rim is chamfered 3, a counterbore of radius 4 from the top down to
// z = 12. The flange's side is rounded with 10 into the top chamfer (a
// strip of the chamfer 0.07 wide left beside the top, the earlier rounding
// going on from it tangentially) and with 1 into the foot chamfer. The
// counterbore's rim (radius 4 at z = 16) is then rounded with 1: the top
// is a ring 0.5 wide, narrower than the rounding reaches on it (1), and its
// outer edge meets the chamfer's strip at 45 degrees. The ball rolls on
// that edge: the ring is taken away, the strip and the earlier rounding
// stay, and the section taken away lies between the counterbore's wall, the
// ring's plane and the ball of radius 1 whose centre is at radius 5, 0.866
// below the ring (through the ring's outer edge): 3.2757274 mm3 (the stored
// design's rounding takes away 3.2757). Before the patch the ball ran over
// the ring and the strip onto the earlier rounding and took away 41.75 mm3,
// the strip and part of that rounding with the ring.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Cylinder.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

// The knob before its roundings: the section in the xz plane revolved
// about z.
TopoDS_Shape knob() {
  BRepBuilderAPI_MakePolygon section;
  for (const auto& [r, z] : std::vector<std::pair<double, double>>{
           {2.25, 0.0}, {5.0, 0.0}, {5.0, 6.0}, {7.5, 8.5}, {7.5, 13.0}, {4.5, 16.0}, {4.0, 16.0}, {4.0, 12.0},
           {2.25, 12.0}}) {
    section.Add(gp_Pnt(r, 0.0, z));
  }
  section.Close();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(section.Wire(), true).Face();
  return BRepPrimAPI_MakeRevol(face, gp_Ax1(gp::Origin(), gp::DZ()), 2.0 * kPi).Shape();
}

// The circular edges of radius r at height z.
std::vector<TopoDS_Edge> circle(const TopoDS_Shape& shape, double r, double z) {
  return port::edges_where(shape, [r, z](const gp_Pnt& p) {
    return std::abs(std::hypot(p.X(), p.Y()) - r) < 1e-6 && std::abs(p.Z() - z) < 1e-6;
  });
}

// The faces of the shape whose surface is of the given type.
int faces_of_type(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  int n = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == type) {
      ++n;
    }
  }
  return n;
}

// Whether a planar face of the shape lies in the plane z = 16 (the ring).
bool ring_left(const TopoDS_Shape& shape) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Plane && surface.Plane().Axis().Direction().IsParallel(gp::DZ(), 1e-9) &&
        std::abs(surface.Plane().Location().Z() - 16.0) < 1e-6) {
      return true;
    }
  }
  return false;
}

// The section taken away by the ball rolling on the ring's outer edge,
// revolved: between r = 4 and 4.5, from the ball's upper arc up to z = 16.
double rolled_on_edge_volume() {
  const double below = std::sqrt(0.75);
  const int    n     = 20000;
  double       sum   = 0.0;
  for (int i = 0; i < n; ++i) {
    const double r   = 4.0 + 0.5 * (i + 0.5) / n;
    const double arc = 16.0 - below + std::sqrt(std::max(0.0, 1.0 - (r - 5.0) * (r - 5.0)));
    sum += (16.0 - arc) * r * (0.5 / n);
  }
  return 2.0 * kPi * sum;
}

void test_rim_rolls_on_the_cliff() {
  const TopoDS_Shape             start   = knob();
  const std::vector<TopoDS_Edge> top_rim = circle(start, 7.5, 13.0);
  CHECK(top_rim.size() == 1);
  const TopoDS_Shape side = port::rounded(start, top_rim, 10.0);
  CHECK(!side.IsNull());
  if (side.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> foot = circle(side, 7.5, 8.5);
  CHECK(foot.size() == 1);
  const TopoDS_Shape body = port::rounded(side, foot, 1.0);
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> rim = circle(body, 4.0, 16.0);
  CHECK(rim.size() == 1);
  const TopoDS_Shape result = port::rounded(body, rim, 1.0);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  const double taken    = port::volume_of(body) - port::volume_of(result);
  const double expected = rolled_on_edge_volume();
  std::printf("the knob's rim rounded with 1: valid %d, %d faces (before %d), taken away %.7f (the ball on the "
              "ring's edge %.7f)\n",
              port::valid(result) ? 1 : 0, port::count_of(result, TopAbs_FACE), port::count_of(body, TopAbs_FACE),
              taken, expected);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // The ring replaced by the rounding, the chamfers' cones (the foot's and
  // the top's strip) kept.
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE));
  CHECK(!ring_left(result));
  CHECK(faces_of_type(result, GeomAbs_Cone) == faces_of_type(body, GeomAbs_Cone));
  // (Within 1 %: the walked blend approximates the ball's torus; the ball
  // resting on the earlier rounding took away more than twelve times as
  // much.)
  CHECK(test::near(taken, expected, 1e-2));
}

MITCAD_PORT_TEST("3689", test_rim_rolls_on_the_cliff);

// A post revolved about z (mitcad#3990): a flange 1 thick (radius 6.95,
// z 30.9 to 31.9) under a post of radius 5.95 that widens to a disc of
// radius 7.5 at z = 34 (up to 37); the post's foot is chamfered 1, so the
// chamfer's cone runs from the flange's outer top edge (radius 6.95 at
// z = 31.9) up to the post (radius 5.95 at z = 32.9) and the flange keeps no
// top. The flange's bottom rim is rounded with 2: its side is 1 tall, the
// side's top edge is a sharp convex edge (a cliff) to the cone, and the
// cone's contact with the ball lies past the cone's far edge, concave, at
// the post's wall.
TopoDS_Shape flanged_post() {
  BRepBuilderAPI_MakePolygon section;
  for (const auto& [r, z] : std::vector<std::pair<double, double>>{{0.0, 30.9},
                                                                    {6.95, 30.9},
                                                                    {6.95, 31.9},
                                                                    {5.95, 32.9},
                                                                    {5.95, 34.0},
                                                                    {7.5, 34.0},
                                                                    {7.5, 37.0},
                                                                    {0.0, 37.0}}) {
    section.Add(gp_Pnt(r, 0.0, z));
  }
  section.Close();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(section.Wire(), true).Face();
  return BRepPrimAPI_MakeRevol(face, gp_Ax1(gp::Origin(), gp::DZ()), 2.0 * kPi).Shape();
}

// Whether a cylindrical face of the given radius is left.
bool cylinder_left(const TopoDS_Shape& shape, double radius) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - radius) < 1e-6) {
      return true;
    }
  }
  return false;
}

// The section taken away by the ball rolling on the side's top edge,
// revolved: the ball's centre at radius 6.95 - sqrt(3) and z = 32.9 (2 above
// the bottom, 2 from the edge at radius 6.95 and z = 31.9); between z = 30.9
// and 31.9 from the ball's arc out to the side.
double rolled_on_the_side_edge_volume() {
  const double centre = 6.95 - std::sqrt(3.0);
  const int    n      = 20000;
  double       sum    = 0.0;
  for (int i = 0; i < n; ++i) {
    const double z   = 30.9 + (i + 0.5) / n;
    const double arc = centre + std::sqrt(std::max(0.0, 4.0 - (z - 32.9) * (z - 32.9)));
    sum += (6.95 * 6.95 - arc * arc) / n;
  }
  return kPi * sum;
}

void test_flange_rim_rolls_on_the_side_edge() {
  const TopoDS_Shape             body = flanged_post();
  const std::vector<TopoDS_Edge> rim  = circle(body, 6.95, 30.9);
  CHECK(rim.size() == 1);
  if (rim.size() != 1) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, rim, 2.0);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  const double taken    = port::volume_of(body) - port::volume_of(result);
  const double expected = rolled_on_the_side_edge_volume();
  std::printf("the flange's rim rounded with 2: valid %d, %d faces (before %d), taken away %.7f (the ball on the "
              "side's top edge %.7f)\n",
              port::valid(result) ? 1 : 0, port::count_of(result, TopAbs_FACE), port::count_of(body, TopAbs_FACE),
              taken, expected);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // The side replaced by the rounding; the chamfer's cone and the post's
  // wall kept.
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE));
  CHECK(!cylinder_left(result, 6.95));
  CHECK(cylinder_left(result, 5.95));
  CHECK(faces_of_type(result, GeomAbs_Cone) == faces_of_type(body, GeomAbs_Cone));
  // (The stored design's rounding takes away 20.7021. Before, the ball
  // wedged into the corner of the post and the cone took away 89.949, the
  // side and the cone with 6 faces left.)
  CHECK(test::near(taken, expected, 1e-3));
}

MITCAD_PORT_TEST("3689", test_flange_rim_rolls_on_the_side_edge);

} // namespace
