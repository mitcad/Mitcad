// SPDX-License-Identifier: MIT
// Port patch 3680: the corner of two roundings at a convex vertex whose
// contacts on their common face cross on the piece before the last of one
// of them, its last piece running along an edge shorter than the radius's
// set-back (mitcad#3680, MitCad Cloud report #1324, GitHub #995).
//
// The bundled font's t raised 5 on a rod of radius 50 as MitCad's wrapped
// emboss builds it (its outline laid on the rod and on the cylinder of
// radius 55, the walls ruled between them), the top cap's whole rim
// rounded as MitCad rounds an end face (the contours stopped where their
// edges turn, carried across notches). The t's foot corner turns by 73
// degrees from the end of its hook, a chain of curve pieces whose last is
// 0.29 long on the cap (text height 20) or 0.22 (height 15), into the
// straight foot. The two roundings meeting there are set back 1.38 times
// the radius from the corner, past the last piece from 0.22 (height 20,
// 0.16 at height 15): the hook's rounding has to be cut on its last two
// pieces. From 0.22 at height 15 the foot's rounding also starts by rolling
// on the hook's edges (its ball cannot reach the cap past the short piece):
// the corner continues its regular piece to the corner instead. Before the
// patch the corner cut the last piece only, extended past its start: at
// height 20 the radius 0.24 failed (the roundings left overlapping) and 0.25
// gave a body that is not valid; at height 15 the radius 0.2 gave a body
// that is not valid and larger than the letter, and 0.25 failed.
//
// The material a rim's rounding takes away grows with the square of the
// radius (the rim's length times (1 - pi / 4) r^2, the corners adding less
// than a hundredth here): each rounding past the short piece is checked
// against the one below it, whose corner was cut on the last piece alone.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BOPAlgo_MakerVolume.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_BezierCurve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

// The t's outline in the font's units (2048 to the text height), each
// piece a Bezier curve's poles (x along the rod's circumference, y along
// its axis), from the hook's start round the foot, the stem and the bar.
const std::vector<std::vector<std::pair<double, double>>>& t_outline() {
  static const std::vector<std::vector<std::pair<double, double>>> outline = {
    {{162, 129}, {180, 129}, {202.5, 131}},
    {{202.5, 131}, {225, 133}, {246, 136}},
    {{246, 136}, {267, 139}, {284.5, 143}},
    {{284.5, 143}, {302, 147}, {311, 150}},
    {{311, 150}, {311, 12}},
    {{311, 12}, {298, 6}, {278, 0}},
    {{278, 0}, {258, -6}, {234, -10.5}},
    {{234, -10.5}, {210, -15}, {184, -17.5}},
    {{184, -17.5}, {158, -20}, {133, -20}},
    {{133, -20}, {71, -20}, {18, -4}},
    {{18, -4}, {-35, 12}, {-73.5, 51}},
    {{-73.5, 51}, {-112, 90}, {-134, 156.5}},
    {{-134, 156.5}, {-156, 223}, {-156, 324}},
    {{-156, 324}, {-156, 961}},
    {{-156, 961}, {-311, 961}},
    {{-311, 961}, {-311, 1042}},
    {{-311, 1042}, {-156, 1120}},
    {{-156, 1120}, {-78, 1350}},
    {{-78, 1350}, {27, 1350}},
    {{27, 1350}, {27, 1098}},
    {{27, 1098}, {303, 1098}},
    {{303, 1098}, {303, 961}},
    {{303, 961}, {27, 961}},
    {{27, 961}, {27, 324}},
    {{27, 324}, {27, 227}, {58.5, 178}},
    {{58.5, 178}, {90, 129}, {162, 129}},
  };
  return outline;
}

// The outline laid on the cylinder of radius r about z: angle pi + x / 50
// (the length along the rod's surface of radius 50), height y.
TopoDS_Wire outline_on(const occ::handle<Geom_CylindricalSurface>& cylinder, double height) {
  const double            k = height / 2048.0;
  BRepBuilderAPI_MakeWire wire;
  for (const auto& piece : t_outline()) {
    NCollection_Array1<gp_Pnt2d> poles(1, static_cast<int>(piece.size()));
    for (std::size_t i = 0; i < piece.size(); ++i) {
      poles(static_cast<int>(i) + 1) = gp_Pnt2d(kPi + piece[i].first * k / 50.0, piece[i].second * k);
    }
    TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(new Geom2d_BezierCurve(poles), cylinder, 0.0, 1.0).Edge();
    BRepLib::BuildCurve3d(edge, 1e-7);
    wire.Add(edge);
  }
  return wire.Wire();
}

// The t of the given text height raised from radius 50 to 55: the walls
// ruled between the two outlines, the caps on the cylinders, sewn and made
// a solid.
TopoDS_Shape raised_t(double height) {
  const occ::handle<Geom_CylindricalSurface> rod  = new Geom_CylindricalSurface(gp_Ax3(gp::XOY()), 50.0);
  const occ::handle<Geom_CylindricalSurface> over = new Geom_CylindricalSurface(gp_Ax3(gp::XOY()), 55.0);
  const TopoDS_Wire                          foot = outline_on(rod, height);
  const TopoDS_Wire                          top  = outline_on(over, height);
  BRepOffsetAPI_ThruSections                 walls(false, true);
  walls.CheckCompatibility(false);
  walls.AddWire(foot);
  walls.AddWire(top);
  walls.Build();
  BRepBuilderAPI_Sewing sewing(1e-6);
  sewing.Add(BRepBuilderAPI_MakeFace(rod, foot).Face());
  sewing.Add(BRepBuilderAPI_MakeFace(over, top).Face());
  sewing.Add(walls.Shape());
  sewing.Perform();
  BOPAlgo_MakerVolume          maker;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(sewing.SewedShape());
  maker.SetArguments(arguments);
  maker.SetAvoidInternalShapes(true);
  maker.Perform();
  for (TopExp_Explorer solid(maker.Shape(), TopAbs_SOLID); solid.More(); solid.Next()) {
    return solid.Current();
  }
  return TopoDS_Shape();
}

// The edges of the top cap, the face farthest from the rod's axis.
std::vector<TopoDS_Edge> top_rim(const TopoDS_Shape& body) {
  TopoDS_Face cap;
  double      farthest = -1.0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(f.Current(), props);
    const double r = std::hypot(props.CentreOfMass().X(), props.CentreOfMass().Y());
    if (r > farthest) {
      farthest = r;
      cap = TopoDS::Face(f.Current());
    }
  }
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer e(cap, TopAbs_EDGE); e.More(); e.Next()) {
    edges.push_back(TopoDS::Edge(e.Current()));
  }
  return edges;
}

// The rim rounded as MitCad rounds an end face; the volume taken away, or
// -1 when the result is not one valid solid.
double taken(const TopoDS_Shape& body, double r, const char* what) {
  const std::vector<TopoDS_Edge> rim = top_rim(body);
  CHECK(!rim.empty());
  BRepFilletAPI_MakeFillet                               fillet(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : rim) {
    given.Add(edge);
  }
  fillet.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : rim) {
    if (fillet.Contour(edge) == 0) {
      fillet.Add(r, edge);
    }
  }
  fillet.CarryChainsAcrossNotches();
  const TopoDS_Shape result = port::built(fillet, "fillet");
  const bool ok = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  const double away = ok ? port::volume_of(body) - port::volume_of(result) : -1.0;
  std::printf("%s rounded with %.2f: %s, taken away %.5f (%.4f r^2)\n", what, r, ok ? "one valid solid" : "not valid",
              away, away / (r * r));
  return away;
}

void test_t_of_height_20() {
  const TopoDS_Shape body = raised_t(20.0);
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  // 0.23: the set-back ends on the last piece. 0.24 and 0.25: past it.
  const double below = taken(body, 0.23, "the t of height 20");
  const double r24   = taken(body, 0.24, "the t of height 20");
  const double r25   = taken(body, 0.25, "the t of height 20");
  CHECK(below > 0.0 && r24 > 0.0 && r25 > 0.0);
  CHECK(test::near(r24 / (0.24 * 0.24), below / (0.23 * 0.23), 5e-3));
  CHECK(test::near(r25 / (0.25 * 0.25), below / (0.23 * 0.23), 5e-3));
}

void test_t_of_height_15() {
  const TopoDS_Shape body = raised_t(15.0);
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  // 0.1: the set-back ends on the last piece. 0.2: past it. 0.25: past it,
  // the foot's rounding starting by rolling on the hook's edges.
  const double below = taken(body, 0.1, "the t of height 15");
  const double r20   = taken(body, 0.2, "the t of height 15");
  const double r25   = taken(body, 0.25, "the t of height 15");
  CHECK(below > 0.0 && r20 > 0.0 && r25 > 0.0);
  CHECK(test::near(r20 / (0.2 * 0.2), below / (0.1 * 0.1), 1e-2));
  CHECK(test::near(r25 / (0.25 * 0.25), below / (0.1 * 0.1), 1e-2));
}

MITCAD_PORT_TEST("3680", test_t_of_height_20);
MITCAD_PORT_TEST("3680", test_t_of_height_15);

} // namespace
