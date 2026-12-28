// SPDX-License-Identifier: MIT
// Port patch 1804: the polygons of two edges of a wire untangled at a cusp
// (BRepMesh_ModelHealer's untangleCusp, mitcad#2022), and what is no cusp
// (mitcad#7291, MitCad Cloud report #2577: the opening of a letter "o" on a
// robot's arm, half filled).
//
// The letter's faces lie on a cylinder of 2142.661 mm, each loop of two
// edges. In the cylinder's parameters (u an angle, v a length) all of it is
// thin across: the two sides of the opening leave its smooth ends within a
// degree of each other, which the patch took for a cusp. The parameter
// curves' ends at the loop's other vertex were 2e-9 mm apart, so that the
// last segments of the two polygons crossed there, and the patch took the
// points of one edge out one by one down to its two ends: the opening was
// filled from that side up to the chord. Which gaps make the segments cross
// depends on their direction, so the holes here have gaps of three sizes in
// twelve directions, at one end or at both.
//  - An oval hole as the letter's: no cusp in space.
//  - A pointed hole, its sides 23 degrees apart at its ends: a cusp in
//    space, but the crossing is its other end's.
// Every triangulation leaves both halves of the hole open, covers the
// material beside both sides and has the ring's area. Without the change of
// mitcad#7291 holes of both kinds are filled, up to a chord or whole.
//
// The untangling itself (mitcad#2022) has cli.fcstd_bend_reported.

#include <cmath>
#include <cstdio>
#include <utility>

#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <gp_XY.hxx>

#include "../letter_ring.hpp"
#include "port_test.hpp"

namespace {

// Whether a triangle of the face covers a point of it (x, z).
bool covered(const Poly_Triangulation& triangulation, const gp_XY& point) {
  const gp_XY p = letter::parameters(point).XY();
  for (int t = 1; t <= triangulation.NbTriangles(); ++t) {
    int a = 0;
    int b = 0;
    int c = 0;
    triangulation.Triangle(t).Get(a, b, c);
    const gp_XY pa = triangulation.UVNode(a).XY();
    const gp_XY pb = triangulation.UVNode(b).XY();
    const gp_XY pc = triangulation.UVNode(c).XY();
    const double ab = (pb - pa) ^ (p - pa);
    const double bc = (pc - pb) ^ (p - pb);
    const double ca = (pa - pc) ^ (p - pc);
    if ((ab >= 0.0 && bc >= 0.0 && ca >= 0.0) || (ab <= 0.0 && bc <= 0.0 && ca <= 0.0)) {
      return true;
    }
  }
  return false;
}

// The area the triangles cover, mm².
double triangles_area(const Poly_Triangulation& triangulation) {
  double twice = 0.0;
  for (int t = 1; t <= triangulation.NbTriangles(); ++t) {
    int a = 0;
    int b = 0;
    int c = 0;
    triangulation.Triangle(t).Get(a, b, c);
    const gp_XY pa = triangulation.UVNode(a).XY();
    twice += std::abs((triangulation.UVNode(b).XY() - pa) ^ (triangulation.UVNode(c).XY() - pa));
  }
  return 0.5 * twice * letter::kRadius;
}

// Whether the letter's face with this hole, its sides' ends apart by `top`
// and `bottom`, is meshed as the view meshes it (0.01 mm, 12 degrees) with
// the hole open and the ring whole.
bool open_ring(const letter::Loop& hole, const gp_XY& top, const gp_XY& bottom) {
  const TopoDS_Face face = letter::face_of(hole, top, bottom);
  BRepMesh_IncrementalMesh mesh(face, 0.01, false, 12.0 * test::kPi / 180.0, false);
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation>& triangulation = BRep_Tool::Triangulation(face, location);
  if (triangulation.IsNull() || !triangulation->HasUVNodes()) {
    return false;
  }
  const double half = 0.5 * hole.halfWidth;
  const double beside = hole.halfWidth + 0.5;
  const double ring = letter::outer_loop().area() - hole.area();
  return !covered(*triangulation, gp_XY(half, 0.1)) && !covered(*triangulation, gp_XY(-half, 0.1)) &&
         covered(*triangulation, gp_XY(beside, 0.1)) && covered(*triangulation, gp_XY(-beside, 0.1)) &&
         std::abs(triangles_area(*triangulation) - ring) <= 0.02 * ring;
}

// The hole with no gap, and with gaps at its bottom, at its top and at both.
void check_hole(const letter::Loop& hole, const char* what) {
  const gp_XY none(0.0, 0.0);
  CHECK(open_ring(hole, none, none));
  int filled = 0;
  int tried = 0;
  for (const double gap : {2e-9, 1e-6, 5e-4}) {
    for (int direction = 0; direction < 12; ++direction) {
      const double angle = test::kPi * direction / 6.0;
      const gp_XY apart(gap * std::cos(angle), gap * std::sin(angle));
      for (const auto& [top, bottom] :
           {std::make_pair(none, apart), std::make_pair(apart, none), std::make_pair(apart, apart)}) {
        ++tried;
        if (!open_ring(hole, top, bottom)) {
          ++filled;
          std::printf("%s: not an open ring with gaps of %g mm at %d degrees (top %g, bottom %g)\n", what, gap,
                      30 * direction, top.Modulus(), bottom.Modulus());
        }
      }
    }
  }
  std::printf("%s: %d of %d holes with gaps not open\n", what, filled, tried);
  CHECK(tried == 108);
  CHECK(filled == 0);
}

void test_oval_hole_open() { check_hole(letter::opening(), "oval hole"); }

void test_pointed_hole_open() { check_hole(letter::Loop{0.3, 3.0, true}, "pointed hole"); }

} // namespace

MITCAD_PORT_TEST("1804", test_oval_hole_open);
MITCAD_PORT_TEST("1804", test_pointed_hole_open);
