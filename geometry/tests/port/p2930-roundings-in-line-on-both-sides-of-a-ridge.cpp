// SPDX-License-Identifier: MIT
// Port patch 2930: two roundings whose edges lie in line along one face, a
// ridge between them, taken for one riding on the other (mitcad#2930).
//
// A plate with a ridge across its middle, the ridge's ends flush with the
// plate's: on each end face the plate's two top edges lie in line, one on
// each side of the ridge. Rounded with 1 in one go: those edges, the ridge's
// upright edges and the two concave edges at the ridge's foot. Every corner
// at the foot has two convex edges and a concave one, and the ball rolls
// round it on a torus of radii 2 and 1.
//
// The contact lines of the two edges in line run on along the end face
// before the corners cut them, and were one line there. Taken for a ride,
// the later rounding's corner on each end face was filled with a plate
// 0.2 mm off the torus, its area 1.06 in place of 3.36; the earlier one's
// was rolled. With the patch all four corners are rolled, and the volume is
// that of the sections: at the depth where the ball has come in by d, the
// outline of the plate and the ridge moved in by d, its foot an arc of
// radius 1 + d.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPlate = 70.0; // half the plate's length, along x
constexpr double kRidge = 62.5; // half the ridge's
constexpr double kTop   = 8.0;  // the plate's thickness, along y
constexpr double kCrest = 23.0; // the ridge's top
constexpr double kDepth = 75.0; // both, along z
constexpr double kPi    = 3.14159265358979323846;

bool at(double value, double wanted) {
  return std::abs(value - wanted) < 1.0e-6;
}

TopoDS_Shape plate_with_ridge() {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-kPlate, 0.0, 0.0));
  outline.Add(gp_Pnt(kPlate, 0.0, 0.0));
  outline.Add(gp_Pnt(kPlate, kTop, 0.0));
  outline.Add(gp_Pnt(kRidge, kTop, 0.0));
  outline.Add(gp_Pnt(kRidge, kCrest, 0.0));
  outline.Add(gp_Pnt(-kRidge, kCrest, 0.0));
  outline.Add(gp_Pnt(-kRidge, kTop, 0.0));
  outline.Add(gp_Pnt(-kPlate, kTop, 0.0));
  outline.Close();
  if (!outline.IsDone()) {
    return TopoDS_Shape();
  }
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0.0, 0.0, kDepth))
    .Shape();
}

// Whether an edge with this middle point is rounded.
bool is_rounded(const gp_Pnt& p) {
  const bool   on_end  = at(p.Z(), 0.0) || at(p.Z(), kDepth);
  const double x       = std::abs(p.X());
  const bool   in_line = on_end && at(p.Y(), kTop);
  const bool   upright = on_end && at(x, kRidge) && at(p.Y(), 0.5 * (kTop + kCrest));
  const bool   foot    = at(x, kRidge) && at(p.Y(), kTop) && at(p.Z(), 0.5 * kDepth);
  return in_line || upright || foot;
}

double expected_volume() {
  const double k       = 1.0 - 0.25 * kPi;      // a square of side 1 less its quarter circle; the mean of d
  const double d2      = 5.0 / 3.0 - 0.5 * kPi; // the mean of d squared over the ball's radius
  const double height  = kCrest - kTop;
  const double section = 2.0 * kPlate * kTop + 2.0 * kRidge * height + 2.0 * k;
  const double by_d    = 2.0 * kRidge - 2.0 * kPlate - 2.0 * height + 4.0 * k;
  const double by_d2   = 2.0 * k - 2.0;
  return kDepth * section + 2.0 * (by_d * k + by_d2 * d2);
}

void test_roundings_in_line_on_both_sides_of_a_ridge() {
  const TopoDS_Shape body = plate_with_ridge();
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double                   before = port::volume_of(body);
  const std::vector<TopoDS_Edge> edges  = port::edges_where(body, is_rounded);
  CHECK(edges.size() == 10);

  const TopoDS_Shape result = port::rounded(body, edges, 1.0);
  CHECK(port::valid(result));
  if (result.IsNull()) {
    return;
  }
  // The corners: a quarter of the torus, from the foot's rounding to the end
  // face.
  const double corner = 0.5 * kPi * (kPi - 1.0);
  int          rolled = 0;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() != GeomAbs_Torus) {
      continue;
    }
    const gp_Torus torus = surface.Torus();
    const double   area  = port::area_of(f.Current());
    std::printf("torus %.6f %.6f, area %.6f\n", torus.MajorRadius(), torus.MinorRadius(), area);
    if (at(torus.MajorRadius(), 2.0) && at(torus.MinorRadius(), 1.0) && test::near(area, corner, 1.0e-4)) {
      ++rolled;
    }
  }
  const double volume = port::volume_of(result);
  std::printf("%d faces, %d corners rolled, volume %.6f of %.6f\n", port::count_of(result, TopAbs_FACE), rolled,
              volume, expected_volume());
  CHECK(rolled == 4);
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // The body's 10 faces, 10 roundings, 4 corners.
  CHECK(port::count_of(result, TopAbs_FACE) == 24);
  CHECK(std::abs(volume - expected_volume()) <= 0.01);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1.0e-9 * before);
}

} // namespace

MITCAD_PORT_TEST("2930", test_roundings_in_line_on_both_sides_of_a_ridge);
