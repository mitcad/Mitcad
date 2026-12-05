// SPDX-License-Identifier: MIT
// Port patch 3425: a variable radius run on past its spine's end at a corner
// keeps the radius at that end, and its walk may leave a face narrower than
// the radius by a few radii (mitcad#3425, follow-up of mitcad#3305).
//
// A block of 4 x 3 x 2, a square notch of 0.36 by 0.36 and 1 deep centred
// on the top's edge at +y (its side walls 0.18 long, its back edge 0.36),
// and the top's outer loop (eight edges) rounded with a variable radius from
// R at each edge's ends to 2 R at its middle, as MitCad gives a set's law to
// each contour of a chain that turns at every corner. At the notch's back
// corners (reflex vertices) the side wall's and the back edge's roundings
// meet on the top about R past the vertex. Without the patch it failed from
// 0.18 to 0.36 on: the law past the edge's end was an interpolation run on
// through the corner's extension, through zero there, and the side wall's
// walk stopped 0.18 (the wall's width) past the vertex, short of the meeting
// point. Where OCCT's law run past the ends stays a radius it is kept, as
// other applications' fillets built with OCCT have it.
//
// Each result is one valid solid with 18 faces and tolerances within 1e-4;
// the volume it takes is the OCCT lab's (case 3425-variable-square-notch),
// and with a constant law the mitred rounding's exactly: the edges' sections
// (R^2 (1 - pi/4)) times their lengths (14.36 in all), less the overlap of
// the two roundings at each of the six convex corners and plus it at each
// of the two reflex ones (R^3 (5/3 - pi/2) each).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <NCollection_Array1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The volume the rounding of the top's outer loop takes away with R at each
// edge's ends and M at its middle, or -1 when it is not one valid solid
// with 18 faces and small tolerances.
double taken_by_rounding(double r, double m) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-2.0, -1.5, 0.0), 4.0, 3.0, 2.0).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-0.18, 1.32, 1.0), 0.36, 0.36, 1.5).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Cut(block, notch).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> top =
    port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z() - 2.0) < 1e-9; });
  CHECK(top.size() == 8);
  BRepFilletAPI_MakeFillet fillet(body);
  for (const TopoDS_Edge& edge : top) {
    NCollection_Array1<gp_Pnt2d> law(1, 3);
    law(1) = gp_Pnt2d(0.0, r);
    law(2) = gp_Pnt2d(0.5, m);
    law(3) = gp_Pnt2d(1.0, r);
    fillet.Add(law, edge);
  }
  const TopoDS_Shape result = port::built(fillet, "fillet");
  if (result.IsNull() || !port::valid(result) || port::count_of(result, TopAbs_SOLID) != 1
      || port::count_of(result, TopAbs_FACE) != 18 || port::max_tolerance(result) > 1e-4) {
    std::printf("rounded %.2f to %.2f: not one valid solid of 18 faces within 1e-4\n", r, m);
    return -1.0;
  }
  const double taken = port::volume_of(body) - port::volume_of(result);
  std::printf("rounded %.2f to %.2f: took %.8f\n", r, m, taken);
  return taken;
}

void check_rounding(double r, double m, double expected) {
  const double taken = taken_by_rounding(r, m);
  CHECK(taken > 0.0);
  CHECK(std::abs(taken - expected) <= 1e-5 * expected);
}

// (As before the patch: a constant law, the mitred rounding.)
void test_constant_law_is_mitred() {
  const double r       = 0.21;
  const double section = r * r * (1.0 - kPi / 4.0);
  const double overlap = r * r * r * (5.0 / 3.0 - kPi / 2.0);
  const double taken   = taken_by_rounding(r, r);
  CHECK(taken > 0.0);
  CHECK(std::abs(taken - (14.36 * section - 4.0 * overlap)) <= 1e-6 * taken);
}

void test_law_from_wall_length_to_twice_it() {
  check_rounding(0.18, 0.36, 0.24726032);
}

// The stress corpus' law: 0.21 at the ends, more than the side walls.
void test_law_past_the_walls() {
  check_rounding(0.21, 0.42, 0.33537065);
}

void test_law_far_past_the_walls() {
  check_rounding(0.25, 0.5, 0.4739053);
}

// OCCT's law kept where its run past the ends stays a radius: a box of 40 x
// 20 x 10, three parallel edges rounded from end to end (1 to 3, 3 to 1.5,
// 2), each stripe ending on an end face, takes the volume another
// application built with OCCT stores (7882.294333).
void test_law_of_other_applications_kept() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(40.0, 20.0, 10.0).Shape();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(box, TopAbs_EDGE, edges);
  CHECK(edges.Extent() == 12);
  BRepFilletAPI_MakeFillet fillet(box);
  const struct {
    int    index;
    double r1, r2;
  } laws[] = {{10, 1.0, 3.0}, {12, 3.0, 1.5}, {9, 2.0, 2.0}};
  for (const auto& law : laws) {
    NCollection_Array1<gp_Pnt2d> radii(1, 2);
    radii(1) = gp_Pnt2d(0.0, law.r1);
    radii(2) = gp_Pnt2d(1.0, law.r2);
    fillet.Add(radii, TopoDS::Edge(edges(law.index)));
  }
  const TopoDS_Shape result = port::built(fillet, "fillet");
  CHECK(port::valid(result));
  const double volume = port::volume_of(result);
  std::printf("box rounded: %.8f\n", volume);
  CHECK(std::abs(volume - 7882.294333) <= 1e-7 * 7882.294333);
}

} // namespace

MITCAD_PORT_TEST("3425", test_constant_law_is_mitred);
MITCAD_PORT_TEST("3425", test_law_from_wall_length_to_twice_it);
MITCAD_PORT_TEST("3425", test_law_past_the_walls);
MITCAD_PORT_TEST("3425", test_law_far_past_the_walls);
MITCAD_PORT_TEST("3425", test_law_of_other_applications_kept);
