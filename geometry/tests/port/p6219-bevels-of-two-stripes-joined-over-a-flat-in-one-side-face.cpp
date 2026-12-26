// SPDX-License-Identifier: MIT
// Port patch 6219: the bevels on both sides of a flat in a shaft's end,
// deeper than the flat, are one bevel that goes on across it (mitcad#6219).
//
// A shaft of radius 15 whose end has a keyway 10 wide and 5 deep and a flat
// 1.5 deep. The arcs of the end's rim between them are two chains, bevelled
// with 2: on the end the bevel reaches radius 13, the flat lies at 13.5. The
// two bevels are one cone that goes on across the flat's end and takes that
// end's edge away. Both chains lie on the shaft's one side face; port patch
// 0241 joined two chains' ends over a notch only where the notch parts the
// side into two faces, so each bevel ended at the flat by itself and the
// body stayed open.
//
// Each result is one valid solid with the exact volume (the body's common
// with the bevel's cone). Its bevel is one face, or two of one cone where the
// side's seam parts an arc (they meet at the seam's end, not at the flat).

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopExp_Explorer.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double radius = 15.0;
constexpr double length = 80.0;

// `shape` cut by `tool`, its faces merged as MitCad's cut leaves them.
TopoDS_Shape cut(const TopoDS_Shape& shape, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Cut maker(shape, tool);
  maker.SimplifyResult();
  return maker.Shape();
}

// The axes of the shaft: from its end at x = 0 along x, the side's seam
// turned by `turn` radians about it from +y.
gp_Ax2 axes(double turn) {
  return gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DX(), gp_Dir(0.0, std::cos(turn), std::sin(turn)));
}

// The shaft with its keyway (below, y < -10) and its flat (z < -13.5).
TopoDS_Shape shaft(double turn) {
  const TopoDS_Shape whole  = BRepPrimAPI_MakeCylinder(axes(turn), radius, length).Shape();
  const TopoDS_Shape keyway = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -20.0, -5.0), 50.0, 10.0, 10.0).Shape();
  const TopoDS_Shape flat   = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -20.0, -20.0), 65.0, 40.0, 6.5).Shape();
  return cut(cut(whole, keyway), flat);
}

// The arcs of the shaft's radius on its end at x = 0.
std::vector<TopoDS_Edge> arcs_of(const TopoDS_Shape& body) {
  std::vector<TopoDS_Edge> arcs;
  for (const TopoDS_Edge& edge :
       port::edges_where(body, [](const gp_Pnt& m) { return std::abs(m.X()) < 1e-6; })) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - radius) < 1e-9) {
      arcs.push_back(edge);
    }
  }
  return arcs;
}

// The arcs bevelled with `d` both ways, tangent chains as MitCad takes them.
TopoDS_Shape bevelled(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& arcs, double d) {
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& arc : arcs) {
    if (chamfer.Contour(arc) == 0) {
      chamfer.Add(d, arc);
    }
  }
  return port::built(chamfer, "chamfer");
}

int cones_of(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    n += BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_Cone ? 1 : 0;
  }
  return n;
}

void check_shaft(double turn, double d, std::size_t arc_count, const char* where) {
  const TopoDS_Shape body = shaft(turn);
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> arcs = arcs_of(body);
  CHECK(arcs.size() == arc_count);
  const double       before = port::volume_of(body);
  const TopoDS_Shape cone   = BRepPrimAPI_MakeCone(axes(turn), radius - d, radius - d + length, length).Shape();
  const double       exact  = port::volume_of(BRepAlgoAPI_Common(body, cone).Shape());
  const TopoDS_Shape result = bevelled(body, arcs, d);
  const bool ok = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("bevelled %.1f, the seam %s: %s\n", d, where, ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
  if (!ok) {
    return;
  }
  const double taken = before - port::volume_of(result);
  const double want  = before - exact;
  std::printf("  took %.9g, exact %.9g, %d cone faces\n", taken, want, cones_of(result));
  CHECK(want > 0.0);
  CHECK(std::abs(taken - want) <= 1e-5 * want);
  CHECK(cones_of(result) == static_cast<int>(arc_count) - 1);
  // The input as it was.
  CHECK(port::valid(body));
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

// The reported size, the side's seam in the longer arc.
void test_bevel_across_the_flat() { check_shaft(0.0, 2.0, 3, "in the longer arc"); }

// The seam in the shorter arc, between the keyway and the flat.
void test_bevel_across_the_flat_seam_in_the_shorter_arc() { check_shaft(3.88, 2.0, 3, "in the shorter arc"); }

// The seam on the flat, which cuts it away at the shaft's end: two arcs.
void test_bevel_across_the_flat_seam_on_the_flat() { check_shaft(4.71238898038469, 2.0, 2, "on the flat"); }

// A deeper bevel.
void test_deeper_bevel_across_the_flat() { check_shaft(0.0, 3.0, 3, "in the longer arc"); }

} // namespace

MITCAD_PORT_TEST("6219", test_bevel_across_the_flat);
MITCAD_PORT_TEST("6219", test_bevel_across_the_flat_seam_in_the_shorter_arc);
MITCAD_PORT_TEST("6219", test_bevel_across_the_flat_seam_on_the_flat);
MITCAD_PORT_TEST("6219", test_deeper_bevel_across_the_flat);
