// SPDX-License-Identifier: MIT
// Port patch 6340: the floor of a groove narrower than the rounding's ball
// is rounded also where the groove's wall leans (a cone).
//
// A cylinder of radius 8 (z 1..30) with a crescent groove cut from z = 20
// up, its axis 12 from the cylinder's: the floor is a lens at most 1.5 wide.
// Its edge with the wall is rounded with 2, the ball resting on the floor's
// rim, the edge with the cylinder's side. With the wall a cylinder of 5.5
// no ball touches both the wall and that side, and the search for the
// walk's start (ChFi3d_Builder::StartSolOverflow) rolled on the rim. With
// the wall a cone one does, where the slope brings the two a ball apart,
// some 20 below the floor or above it: the search went on past the side and
// rolled on the cylinder's bottom edge, or rested on the wall's top edge
// too, and the fillet failed with one faulty contour (the walk).
//
// Past the groove's lips the ball rolls on on the rim (RolledCutToEnd). With
// a wall widening upwards its contact there turns back before the ball
// touches the cylinder's side; walked on up to that, the piece folded: a
// valid body holding 0.036 too much, tolerances of hundredths of a
// millimetre with a slight slope (built before the patch too), an open body
// with a steep one.
//
// The volume added is compared with an integral made without OCCT: over the
// floor and the wall up to the contact on it, to the lowest of the balls that
// roll on the rim and touch the wall.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kFloor = 20.0;

// The grooved cylinder: the wall's radius is 5.5 at the floor and `above` at
// 15 over it.
TopoDS_Shape grooved(double above) {
  const gp_Dir       up(0.0, 0.0, 1.0);
  const TopoDS_Shape body = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 1.0), up), 8.0, 29.0).Shape();
  const gp_Ax2       axis(gp_Pnt(0.0, 12.0, kFloor), up);
  const TopoDS_Shape groove = above == 5.5 ? BRepPrimAPI_MakeCylinder(axis, 5.5, 15.0).Shape()
                                           : BRepPrimAPI_MakeCone(axis, 5.5, above, 15.0).Shape();
  return BRepAlgoAPI_Cut(body, groove).Shape();
}

// Whether a plane face of the shape lies at the floor's height.
bool has_floor(const TopoDS_Shape& shape) {
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(ex.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - kFloor) < 1e-6) {
      return true;
    }
  }
  return false;
}

// The volume of the part near the floor (the whole body's integral errs by
// hundredths, as much as a fold holds).
double volume_near_floor(const TopoDS_Shape& shape) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, 4.0, kFloor - 1.0), gp_Pnt(5.0, 9.0, kFloor + 4.0)).Shape();
  return port::volume_of(BRepAlgoAPI_Common(shape, box).Shape());
}

// Rounds the floor's edge with the wall; `added` is the volume expected and
// `loosest` the largest tolerance allowed.
void check_rounded(const char* what, double above, double radius, double added, double loosest = 1e-3) {
  const TopoDS_Shape body = grooved(above);
  CHECK(port::valid(body));
  CHECK(has_floor(body));
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [](const gp_Pnt& mid) {
    return std::abs(mid.X()) < 1e-4 && std::abs(mid.Y() - 6.5) < 1e-4 && std::abs(mid.Z() - kFloor) < 1e-4;
  });
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, edges, radius);
  const bool         ok     = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  CHECK(ok);
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
    return;
  }
  // From tip to tip: nothing is left of the floor.
  CHECK(!has_floor(result));
  // The rounding and a piece past each lip, with the four faces of the body
  // left; no fold in them.
  const int    faces     = port::count_of(result, TopAbs_FACE);
  const double tolerance = port::max_tolerance(result);
  const double volume    = volume_near_floor(result) - volume_near_floor(body);
  std::printf("%s: one valid solid, %d faces (expected 7), tolerance %.2g, %.5f added (expected %.5f)\n", what, faces,
              tolerance, volume, added);
  CHECK(faces == 7);
  CHECK(tolerance < loosest);
  CHECK(std::abs(volume - added) < 1.5e-3);
}

// The reported body.
void test_wall_widening_upwards() { check_rounded("a wall of 5.5 widening to 6.49", 6.49, 2.0, 3.1853); }

// A steeper wall, and one leaning over the floor.
void test_other_slopes() {
  check_rounded("a wall of 5.5 widening to 9", 9.0, 2.0, 2.4488);
  check_rounded("a wall of 5.5 narrowing to 5", 5.0, 2.0, 3.5951);
}

// The wall square to the floor (as before the patch), and nearly so (built
// before too, the pieces past the lips folded: tolerances of 0.014 to 0.026).
// The square one's edges have a tolerance of 0.00177 with the patch and
// without it, the same body: its limit only keeps it from growing.
void test_wall_square_to_the_floor() {
  check_rounded("a wall of 5.5 throughout", 5.5, 2.0, 3.4624, 2.5e-3);
  check_rounded("a wall of 5.5 widening to 5.6", 5.6, 2.0, 3.4352);
}

} // namespace

MITCAD_PORT_TEST("6340", test_wall_widening_upwards);
MITCAD_PORT_TEST("6340", test_other_slopes);
MITCAD_PORT_TEST("6340", test_wall_square_to_the_floor);
