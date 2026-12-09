// SPDX-License-Identifier: MIT
// Port patch 3814: the corner of two roundings whose ends on the pivot, the
// edge between their other faces at the corner, lie a little apart: their
// walls meet a curved common face at different angles (mitcad#3814, after
// mitcad#3680 and mitcad#3749; MitCad Cloud report #1324).
//
// The bundled font's t raised 5 on a rod of radius 50 as MitCad's wrapped
// emboss builds it (its outline laid on the rod and on the cylinder of
// radius 55 at text height 20, the walls ruled between them), the top cap's
// whole rim rounded as MitCad rounds an end face. A ball touching the cap
// (radius 55 about the rod's axis) and a wall across the axis touches the
// wall at 55 - r from the axis; a ball touching the cap and a wall along the
// axis touches it at sqrt((55 - r)^2 - r^2): at a corner between two such
// walls the two roundings' contacts on the walls reach the pivot r^2 / 109
// apart, 1.12e-3 at r = 0.35, over the ten tolerances (1e-3) within which
// the corner took them for one point.
// - The t's three right-angled convex corners (the stem's top, the bar's
//   right end): the mitre corner cut the small blend by the big one and
//   added an edge that short on the wall; from 0.35 the corners' faces came
//   out unorientable (BRepCheck_UnorientableShape), the body not valid.
// - The foot corner (patch 3680's corner across the hook's last piece, the
//   foot's rounding continued to the pivot by its surface's extension): the
//   extension's contact crosses the pivot 1.03e-3 from the hook rounding's
//   end there at 0.35, and the corner was left to the corner of more than
//   three blends, which failed ("Failed to get p-curve of edge").
// With the patch both meet at one point of the pivot whose tolerance covers
// the gap, where the gap is within a hundred tolerances.
// (The stem's top right corner's two edges rounded alone with 0.35 are not
// checked: that rounding's other end, stopped at the concave vertex where the
// stem meets the bar, gets an end vertex whose tolerance does not cover its
// end section, with and without the patch.)
//
// The material a rim's rounding takes away grows with the square of the
// radius (the rim's length times (1 - pi / 4) r^2): each rounding is checked
// against 0.3, whose ends on the pivot were within ten tolerances.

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

constexpr double kHeight = 20.0;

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
TopoDS_Wire outline_on(const occ::handle<Geom_CylindricalSurface>& cylinder) {
  const double            k = kHeight / 2048.0;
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

// The t raised from radius 50 to 55: the walls ruled between the two
// outlines, the caps on the cylinders, sewn and made a solid.
TopoDS_Shape raised_t() {
  const occ::handle<Geom_CylindricalSurface> rod  = new Geom_CylindricalSurface(gp_Ax3(gp::XOY()), 50.0);
  const occ::handle<Geom_CylindricalSurface> over = new Geom_CylindricalSurface(gp_Ax3(gp::XOY()), 55.0);
  const TopoDS_Wire                          foot = outline_on(rod);
  const TopoDS_Wire                          top  = outline_on(over);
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

// The edges rounded as MitCad rounds an end face; the volume taken away,
// or -1 when the result is not one valid solid.
double taken(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& rim, double r, const char* what) {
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

void test_whole_rim_from_035() {
  const TopoDS_Shape body = raised_t();
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> rim = top_rim(body);
  // 0.3: the ends on the pivot within ten tolerances. 0.35, 0.4, 0.45:
  // apart by 1.12e-3, 1.47e-3, 1.86e-3 at the right-angled corners, and the
  // foot corner's by 1.03e-3, 1.34e-3, 1.70e-3.
  const double below = taken(body, rim, 0.3, "the t's rim");
  CHECK(below > 0.0);
  for (const double r : {0.35, 0.4, 0.45}) {
    const double away = taken(body, rim, r, "the t's rim");
    CHECK(away > 0.0);
    CHECK(test::near(away / (r * r), below / (0.3 * 0.3), 1e-2));
  }
}

MITCAD_PORT_TEST("3814", test_whole_rim_from_035);

} // namespace
