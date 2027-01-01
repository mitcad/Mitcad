// SPDX-License-Identifier: MIT
// Port patch 8506 (W-506): the end of a splined shaft is chamfered all round alike,
// wherever the cylinder's seam lies, also in the middle of a narrow land.
//
// The seam parts the land's rim into two short edges' worth of bevel. Port patch 8074
// carried the one piece over the other up to the land's corner and split it again halfway,
// 0.30 mm from the seam: the corner at the land's other side lies 0.45 mm inside that side,
// past the split, and the chamfer failed as if two bevels crossed each other.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kDeg    = 3.14159265358979323846 / 180.0;
constexpr double kRadius = 3.8;
constexpr double kTop    = 7.0;

gp_Pnt polar(double r, double angle, double z) { return gp_Pnt(r * std::cos(angle), r * std::sin(angle), z); }

// A shaft with six grooves, 5 deep; the lands' middles at 0, 60, ... degrees, each land
// `half` radians to either side; the cylinder's seam at `seam` degrees.
TopoDS_Shape shaft(double half, double seam) {
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp::DZ(), gp_Dir(std::cos(seam * kDeg), std::sin(seam * kDeg), 0));
  TopoDS_Shape s     = BRepPrimAPI_MakeCylinder(axes, kRadius, kTop).Shape();
  const double inner = std::hypot(2.577842, 0.916770);
  const double turn  = std::atan2(0.916770, 2.577842);
  const double z     = 2.0;
  for (int i = 0; i < 6; ++i) {
    const double at = 60.0 * i * kDeg, next = 60.0 * (i + 1) * kDeg;
    const gp_Pnt a1 = polar(kRadius, at + half, z), b1 = polar(kRadius, next - half, z);
    const gp_Pnt c = polar(inner, at + turn, z), d = polar(inner, next - turn, z);
    // (The sides run on past the cylinder along their own lines.)
    const gp_Pnt            a2 = a1.Translated(gp_Vec(c, a1)), b2 = b1.Translated(gp_Vec(d, b1));
    const gp_Pnt            floor = polar(3.185836 - 0.7, 0.5 * (at + next), z);
    BRepBuilderAPI_MakeWire wire;
    wire.Add(BRepBuilderAPI_MakeEdge(a2, c).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(c, floor, d).Value()).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(d, b2).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(b2, a2).Edge());
    const TopoDS_Shape groove =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire()).Face(), gp_Vec(0, 0, 10)).Shape();
    s = BRepAlgoAPI_Cut(s, groove).Shape();
  }
  return s;
}

struct Chamfered {
  bool   valid = false;
  int    faces = 0;
  double taken = 0.0;
};

// The whole outline of the shaft's end chamfered by d.
Chamfered chamfered_end(double half, double seam, double d) {
  const TopoDS_Shape             s = shaft(half, seam);
  const std::vector<TopoDS_Edge> edges =
    port::edges_where(s, [](const gp_Pnt& p) { return std::abs(p.Z() - kTop) < 1e-6; });
  BRepFilletAPI_MakeChamfer chamfer(s);
  for (const TopoDS_Edge& e : edges) {
    if (chamfer.Contour(e) == 0) {
      chamfer.Add(d, e);
    }
  }
  const TopoDS_Shape made = port::built(chamfer, "chamfer");
  Chamfered          c;
  c.valid = port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
  if (!made.IsNull()) {
    c.faces = port::count_of(made, TopAbs_FACE);
    c.taken = port::volume_of(s) - port::volume_of(made);
  }
  std::printf("land's half %g, seam at %g, chamfer %g: %zu edges, %s, %d faces, %.6f mm3 taken, failure %d\n", half, seam,
              d, edges.size(), c.valid ? "valid" : "not valid", c.faces, c.taken, int(chamfer.Failure()));
  return c;
}

// As with the seam in a groove, where no land has it.
void same_as_in_a_groove(double half, double d, const std::vector<double>& seams) {
  const Chamfered distant = chamfered_end(half, 30.0, d);
  CHECK(distant.valid);
  CHECK(distant.taken > 0.0);
  for (const double seam : seams) {
    const Chamfered close = chamfered_end(half, seam, d);
    CHECK(close.valid);
    CHECK(close.faces == distant.faces);
    CHECK(std::abs(close.taken - distant.taken) <= 1e-4 * distant.taken);
  }
}

// The reported end: lands 1.21 mm wide, chamfered 0.6, the seam in the middle of one; and
// in that of another land, where the edges run the other way about the axes.
void test_seam_in_the_middle_of_a_land() { same_as_in_a_groove(0.159134, 0.6, {0.0, 180.0}); }

// A smaller chamfer whose corners still pass the middle of half the land, and a wider land.
void test_another_size_and_land() {
  same_as_in_a_groove(0.159134, 0.5, {0.0});
  same_as_in_a_groove(0.18, 0.6, {0.0, 60.0});
}

} // namespace

MITCAD_PORT_TEST("8506", test_seam_in_the_middle_of_a_land);
MITCAD_PORT_TEST("8506", test_another_size_and_land);
