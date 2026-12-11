// SPDX-License-Identifier: MIT
// Port patch 3686: a rounding that ends at the mitre of a chamfer runs on
// through it as a cone (mitcad#3686, six designs of the .sldprt
// import).
//
// A square block whose outline at one end is chamfered, its four upright
// edges then rounded: each rounding ends at a vertex of four edges, where
// its two side faces end at the two chamfer planes that meet in the mitre.
// OCCT cut each rounding by the faces at the end and filled the corner with
// a patch whose boundary crossed itself: an invalid solid. The rounding now
// runs on through the mitre as the cone about its axis tangent to both
// chamfer planes, cut by the end face in a circle: the chamfer carried round
// the rounding, the body the same as when the edges are rounded first and
// the outline chamfered after.
//
// With OCCT's fillet alone: a block 67.58 x 67.58 x 20.5 built as a box
// (its upright edges running up) and as a square pulled down from z = 20.5
// (running down), the outline chamfered with 0.5 or 2 at the top or the
// bottom, the upright edges rounded with 15. Each result is one valid solid
// of 18 faces: the six of the block, four chamfer planes, four cylinders of
// 15 and four cones of 45 degrees on the cylinders' axes, 15 - d across at
// the end face; its volume the rounded block's less the chamfer's triangle
// swept along the rounded outline (Pappus round the arcs), within 1e-7
// relative. Before the patch every result was invalid.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Cone.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

constexpr double kHalf = 33.788306696067814; // half the block's side
constexpr double kHeight = 20.5;
constexpr double kRadius = 15.0;

// The block from z = 0 to 20.5: a box, or the square at the top pulled
// down (its upright edges running the other way).
TopoDS_Shape block(bool pulled_down) {
  if (!pulled_down) {
    return BRepPrimAPI_MakeBox(gp_Pnt(-kHalf, -kHalf, 0.0), 2.0 * kHalf, 2.0 * kHalf, kHeight).Shape();
  }
  BRepBuilderAPI_MakePolygon square(gp_Pnt(-kHalf, -kHalf, kHeight), gp_Pnt(kHalf, -kHalf, kHeight),
                                    gp_Pnt(kHalf, kHalf, kHeight), gp_Pnt(-kHalf, kHalf, kHeight), true);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(square.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, -kHeight)).Shape();
}

// The volume of the block rounded with r and its outline at one end
// chamfered with d: the chamfer's triangle (legs d) along the four sides
// between the roundings and, by Pappus, round the arcs (its centroid
// r - d / 3 from their axes).
double expected_volume(double d) {
  const double side = 2.0 * kHalf;
  const double rounded = kHeight * (side * side - (4.0 - kPi) * kRadius * kRadius);
  const double triangle = d * d / 2.0;
  return rounded - 4.0 * (side - 2.0 * kRadius) * triangle - 2.0 * kPi * (kRadius - d / 3.0) * triangle;
}

void check_block(bool pulled_down, bool at_top, double d) {
  const char* what = pulled_down ? "the pulled-down block" : "the box";
  const double z_end = at_top ? kHeight : 0.0;
  const TopoDS_Shape body = block(pulled_down);
  const TopoDS_Shape chamfered = port::chamfered(
      body, port::edges_where(body, [&](const gp_Pnt& p) { return std::abs(p.Z() - z_end) < 1e-7; }), d);
  CHECK(!chamfered.IsNull());
  if (chamfered.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> upright = port::edges_where(chamfered, [](const gp_Pnt& p) {
    return std::abs(std::abs(p.X()) - kHalf) < 1e-7 && std::abs(std::abs(p.Y()) - kHalf) < 1e-7;
  });
  CHECK(upright.size() == 4);
  const TopoDS_Shape result = port::rounded(chamfered, upright, kRadius);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  const double volume = port::volume_of(result);
  int cones = 0;
  int cones_as_expected = 0;
  int others = 0;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Cone) {
      ++cones;
      // At 45 degrees about an upright axis, 15 - d across at the end face.
      const gp_Cone cone = surface.Cone();
      const gp_Pnt apex = cone.Apex();
      const double across = kRadius - d;
      if (cone.Axis().Direction().IsParallel(gp::DZ(), 1e-9) && std::abs(std::abs(cone.SemiAngle()) - kPi / 4.0) < 1e-9
          && std::abs(std::abs(apex.Z() - z_end) - across) < 1e-7) {
        ++cones_as_expected;
      }
    } else if (surface.GetType() != GeomAbs_Plane && surface.GetType() != GeomAbs_Cylinder) {
      ++others;
    }
  }
  std::printf("%s chamfered with %g at the %s, rounded with %g: valid %d, %d faces (%d cones, %d others), "
              "volume %.9f (exact %.9f)\n",
              what, d, at_top ? "top" : "bottom", kRadius, port::valid(result) ? 1 : 0,
              port::count_of(result, TopAbs_FACE), cones, others, volume, expected_volume(d));
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == 18);
  CHECK(cones == 4);
  CHECK(cones_as_expected == 4);
  CHECK(others == 0);
  CHECK(test::near(volume, expected_volume(d), 1e-7));
}

void test_box_chamfered_at_the_top() {
  check_block(false, true, 0.5);
  check_block(false, true, 2.0);
}

void test_box_chamfered_at_the_bottom() {
  check_block(false, false, 0.5);
}

void test_pulled_down_block_chamfered_at_either_end() {
  check_block(true, true, 0.5);
  check_block(true, false, 0.5);
}

MITCAD_PORT_TEST("3686", test_box_chamfered_at_the_top);
MITCAD_PORT_TEST("3686", test_box_chamfered_at_the_bottom);
MITCAD_PORT_TEST("3686", test_pulled_down_block_chamfered_at_either_end);

} // namespace
