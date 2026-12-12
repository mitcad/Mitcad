// SPDX-License-Identifier: MIT
// Port patch 4448 (mitcad#4448, follow-up of mitcad#4369): the arc join's
// offset of two faces meeting along several edges apart.
//
// Half a torus (centre circle 3000 across, tube 800, the part above z = 0):
// its flat face meets the torus along two circles, radius 1100 and 1900.
// With a ball 160 across centred on the flat face on the centre circle (half
// of it hanging below the flat), the closed offset 48 inside with the arc
// join: BRepOffset_Inter3d::ConnexIntByArc intersected the moved flat face
// and the moved torus once, with the first circle as the reference, and kept
// only the piece nearest to it; the moved flat face had no loop along the
// other circle, the moved torus ended at its old inner rim, and the offset
// was invalid (an unorientable shell with a wire that does not close).
// Expected: one valid solid of four faces (the ball's sphere moved in, the
// rolling ball's tube round its foot, the flat face moved up, the torus moved
// in), the set of points 48 or more inside the body:
// - above z = 48, the tube 704 across (Pappus: the circle's segment above
//   the chord 48 over its centre, turned round the z axis at radius 1500);
// - the ball 32 in radius below the flat;
// - between, round the ball's vertical axis, the points 48 or more from the
//   circle where the ball meets the flat: the radius 80 - sqrt(48^2 - z^2)
//   at height z.
// The same 1000 times smaller, and the half torus alone (its offset two
// faces, the tube's part above z = 48 alone).

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>

#include "port_test.hpp"

namespace {

// The first solid of a shape (a boolean's result is a compound; the closed
// offset gives a solid only of a solid, as MitCad's shell passes it).
TopoDS_Shape solid_of(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return TopoDS_Shape();
  }
  TopExp_Explorer solids(shape, TopAbs_SOLID);
  return solids.More() ? solids.Current() : TopoDS_Shape();
}

// Half a torus scaled by k, with the ball below its flat face or not.
TopoDS_Shape half_torus(double k, bool ball) {
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(1500.0 * k, 400.0 * k).Shape();
  const TopoDS_Shape above =
      BRepPrimAPI_MakeBox(gp_Pnt(-2000.0 * k, -2000.0 * k, 0.0), 4000.0 * k, 4000.0 * k, 1000.0 * k).Shape();
  const TopoDS_Shape half = BRepAlgoAPI_Common(torus, above).Shape();
  if (!ball) {
    return solid_of(half);
  }
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(gp_Pnt(1500.0 * k, 0.0, 0.0), 80.0 * k).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(half, sphere).Shape(), true, true, true);
  unify.Build();
  return solid_of(unify.Shape());
}

void check_offset(double k, bool ball) {
  const double kPi = std::acos(-1.0);
  const char* what = ball ? "with the ball" : "alone";
  const TopoDS_Shape body = half_torus(k, ball);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  CHECK(body.ShapeType() == TopAbs_SOLID);
  const double big = 1500.0 * k;
  const double wall = 48.0 * k;
  const double a = 352.0 * k;
  const double radius = 80.0 * k;
  BRepOffsetAPI_MakeOffsetShape maker;
  try {
    OCC_CATCH_SIGNALS
    maker.PerformByJoin(body, -wall, 1e-6 * k, BRepOffset_Skin, false, false, GeomAbs_Arc, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "scale %g, %s: the offset raised '%s'\n", k, what, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const TopoDS_Shape inner = maker.Shape();
  CHECK(port::valid(inner));
  CHECK(port::count_of(inner, TopAbs_SOLID) == 1);
  CHECK(port::count_of(inner, TopAbs_FACE) == (ball ? 4 : 2));
  const double segment = a * a * std::acos(wall / a) - wall * std::sqrt(a * a - wall * wall);
  double expected = 2.0 * kPi * big * segment;
  if (ball) {
    const double small = radius - wall;
    const double foot = radius * radius * wall + wall * wall * wall - wall * wall * wall / 3.0 -
                        2.0 * radius * (0.25 * kPi * wall * wall);
    expected += 2.0 / 3.0 * kPi * small * small * small + kPi * foot;
  }
  const double volume = std::abs(port::volume_of(inner));
  std::printf("scale %g, %s: the arc join's offset %.6g (expected %.6g)\n", k, what, volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-5 * expected);
  // In the tube beside both circles, not in the wall beside them.
  CHECK(BRepClass3d_SolidClassifier(inner, gp_Pnt(big - 330.0 * k, 0.0, 60.0 * k), 1e-7 * k).State() ==
        TopAbs_IN);
  CHECK(BRepClass3d_SolidClassifier(inner, gp_Pnt(big + 330.0 * k, 0.0, 60.0 * k), 1e-7 * k).State() ==
        TopAbs_IN);
  CHECK(BRepClass3d_SolidClassifier(inner, gp_Pnt(big - 370.0 * k, 0.0, 60.0 * k), 1e-7 * k).State() ==
        TopAbs_OUT);
  CHECK(BRepClass3d_SolidClassifier(inner, gp_Pnt(big + 370.0 * k, 0.0, 60.0 * k), 1e-7 * k).State() ==
        TopAbs_OUT);
  if (ball) {
    CHECK(BRepClass3d_SolidClassifier(inner, gp_Pnt(big, 0.0, -10.0 * k), 1e-7 * k).State() == TopAbs_IN);
    CHECK(BRepClass3d_SolidClassifier(inner, gp_Pnt(big, 0.0, 24.0 * k), 1e-7 * k).State() == TopAbs_IN);
    CHECK(BRepClass3d_SolidClassifier(inner, gp_Pnt(big + 60.0 * k, 0.0, 24.0 * k), 1e-7 * k).State() ==
          TopAbs_OUT);
  }
}

void test_half_torus_arc_join() {
  for (const double k : {1.0, 0.001}) {
    check_offset(k, true);
    check_offset(k, false);
  }
}

} // namespace

MITCAD_PORT_TEST("4448", test_half_torus_arc_join);
