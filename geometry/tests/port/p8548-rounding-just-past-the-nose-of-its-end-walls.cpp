// SPDX-License-Identifier: MIT
// Port patch 8548 (W-548): a rounding a little wider than the end wall beside it, whose contact
// runs past the corner of that wall onto the next one, at an angle to it. The construction for
// an end whose walls run into each other tangentially (3375) took the corner for such a one, as
// all of it lay within its 0.005, and the result crossed itself.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// A bar 20 deep behind the plane x = 0, 2 `half` high, with a front of two walls that meet in a
// nose at y = 0, each leaning back by `front`.
TopoDS_Shape bar(double half, double front) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(0, 0, 0));
  outline.Add(gp_Pnt(0, front, half));
  outline.Add(gp_Pnt(0, 30, half));
  outline.Add(gp_Pnt(0, 30, -half));
  outline.Add(gp_Pnt(0, front, -half));
  outline.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(-20, 0, 0)).Shape();
}

// Its upper edge on the plane rounded from r at the nose to 0.3 at the far end: one valid solid
// with the rounding for a face more, cut by the walls themselves. Gives what it takes.
double check(double half, double front, double r) {
  const TopoDS_Shape             body = bar(half, front);
  const std::vector<TopoDS_Edge> top  = port::edges_where(body, [half](const gp_Pnt& p) {
    return p.X() > -1e-9 && std::abs(p.Z() - half) < 1e-9;
  });
  CHECK(top.size() == 1);
  if (top.size() != 1) {
    return 0.0;
  }
  BRepFilletAPI_MakeFillet fillet(body);
  fillet.Add(r, 0.3, top.front());
  if (BRep_Tool::Pnt(fillet.FirstVertex(1)).Y() > 15.0) {
    fillet.Remove(top.front());
    fillet.Add(0.3, r, top.front());
  }
  const TopoDS_Shape made      = port::built(fillet, "fillet");
  const double       taken     = made.IsNull() ? 0.0 : port::volume_of(body) - port::volume_of(made);
  const double       tolerance = made.IsNull() ? 0.0 : port::max_tolerance(made);
  std::printf("half %g, front %g, r %g: %s, takes %.6f, tolerance %.4g\n", half, front, r,
              port::valid(made) ? "valid" : "not valid", taken, tolerance);
  CHECK(port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1 && port::count_of(made, TopAbs_FACE) == 8);
  CHECK(tolerance < 1e-3);
  return taken;
}

// The wall is 1.15 high. The contact ends on the first wall, just past the nose, and well past it.
void test_contact_just_past_the_nose() {
  double before = 0.0;
  for (const double r : {1.0, 1.12, 1.16, 1.2, 1.24, 1.3}) {
    const double taken = check(1.11, 0.31, r);
    CHECK(taken > before);
    before = taken;
  }
}

// Walls that turn by 0.2 degrees to 107, and a larger bar.
void test_other_noses() {
  for (const double front : {0.002, 0.01, 0.1, 0.6, 1.5}) {
    check(1.11, front, 1.2);
  }
  check(4.0, 1.1, 4.15);
}

MITCAD_PORT_TEST("8548", test_contact_just_past_the_nose);
MITCAD_PORT_TEST("8548", test_other_noses);

} // namespace
