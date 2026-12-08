// SPDX-License-Identifier: MIT
// Port patch 3749: a rounding's walk past its face's end runs on along the
// tangents of the face's B-spline surface, not on that surface's polynomial
// evaluated outside its domain (mitcad#3749, GitHub #995).
//
// The bundled font's w raised 5 on a rod of radius 50 as MitCad's wrapped
// emboss builds it (its outline laid on the rod and on the cylinder of
// radius 55 at text height 15, the walls ruled between them), the top cap's
// whole rim rounded as MitCad rounds an end face. The w's two lower notches
// end in flats 0.044 long, between walls that meet them at concave corners
// of 76 degrees. There the rounding along the next wall is prolonged past
// its vertex, onto that wall's surface beyond the face, to be cut by the
// flat's rounding. The wall is ruled between quadratic Bezier pieces; the
// walk may run a span past its end, where the polynomial has curled back,
// and the prolonged rounding's contact on the cap ended 0.237 below the
// flat whatever the radius. From 0.24 that is short of the flat rounding's
// contact (the radius below the flat): the two did not cross, the corner
// was filled instead of cut, and the walls beside the right-hand flat came
// out open (BRepCheck_NotClosed, a wall left with one edge). With the patch
// that walk is made again on the wall's surface run on along its tangents,
// as ChFi3d runs a face's surface on in a corner.
//
// The material a rim's rounding takes away grows with the square of the
// radius (the rim's length times (1 - pi / 4) r^2, the corners adding
// little): each rounding is checked against 0.22, whose prolonged rounding
// reached the flat's before the bend.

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

// The w's outline in the font's units (2048 to the text height), each piece
// a Bezier curve's poles (x along the rod's circumference, y along its
// axis), from the right foot's inner corner up the middle stroke, round the
// left half and back down the right half.
const std::vector<std::vector<std::pair<double, double>>>& w_outline() {
  static const std::vector<std::vector<std::pair<double, double>>> outline = {
    {{244.5, 0}, {76.5, 616}},
    {{76.5, 616}, {72.5, 634}, {66.5, 656.5}},
    {{66.5, 656.5}, {60.5, 679}, {54.5, 704}},
    {{54.5, 704}, {48.5, 729}, {42, 755}},
    {{42, 755}, {35.5, 781}, {29.5, 806}},
    {{29.5, 806}, {15.5, 864}, {0.5, 926}},
    {{0.5, 926}, {-5.5, 926}},
    {{-5.5, 926}, {-19.5, 863}, {-32.5, 805}},
    {{-32.5, 805}, {-43.5, 755}, {-56, 702}},
    {{-56, 702}, {-68.5, 649}, {-79.5, 612}},
    {{-79.5, 612}, {-251.5, 0}},
    {{-251.5, 0}, {-462.5, 0}},
    {{-462.5, 0}, {-743.5, 1098}},
    {{-743.5, 1098}, {-552.5, 1098}},
    {{-552.5, 1098}, {-421.5, 514}},
    {{-421.5, 514}, {-411.5, 469}, {-401.5, 416.5}},
    {{-401.5, 416.5}, {-391.5, 364}, {-382.5, 312.5}},
    {{-382.5, 312.5}, {-373.5, 261}, {-366.5, 215.5}},
    {{-366.5, 215.5}, {-359.5, 170}, {-355.5, 141}},
    {{-355.5, 141}, {-349.5, 141}},
    {{-349.5, 141}, {-344.5, 167}, {-336, 210.5}},
    {{-336, 210.5}, {-327.5, 254}, {-317, 302.5}},
    {{-317, 302.5}, {-306.5, 351}, {-295.5, 398.5}},
    {{-295.5, 398.5}, {-284.5, 446}, {-274.5, 479}},
    {{-274.5, 479}, {-95.5, 1098}},
    {{-95.5, 1098}, {100.5, 1098}},
    {{100.5, 1098}, {272.5, 479}},
    {{272.5, 479}, {281.5, 445}, {293, 399}},
    {{293, 399}, {304.5, 353}, {315.5, 305.5}},
    {{315.5, 305.5}, {326.5, 258}, {335.5, 214}},
    {{335.5, 214}, {344.5, 170}, {348.5, 141}},
    {{348.5, 141}, {354.5, 141}},
    {{354.5, 141}, {357.5, 167}, {364, 210.5}},
    {{364, 210.5}, {370.5, 254}, {379.5, 306}},
    {{379.5, 306}, {388.5, 358}, {399, 412.5}},
    {{399, 412.5}, {409.5, 467}, {420.5, 514}},
    {{420.5, 514}, {557.5, 1098}},
    {{557.5, 1098}, {743.5, 1098}},
    {{743.5, 1098}, {459.5, 0}},
    {{459.5, 0}, {244.5, 0}},
  };
  return outline;
}

// The outline laid on the cylinder of radius r about z: angle pi + x / 50
// (the length along the rod's surface of radius 50), height y.
TopoDS_Wire outline_on(const occ::handle<Geom_CylindricalSurface>& cylinder, double height) {
  const double            k = height / 2048.0;
  BRepBuilderAPI_MakeWire wire;
  for (const auto& piece : w_outline()) {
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

// The w of the given text height raised from radius 50 to 55: the walls
// ruled between the two outlines, the caps on the cylinders, sewn and made
// a solid.
TopoDS_Shape raised_w(double height) {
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
  BOPAlgo_MakerVolume            maker;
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
      cap      = TopoDS::Face(f.Current());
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
double taken(const TopoDS_Shape& body, double r) {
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
  std::printf("the w rounded with %.2f: %s, taken away %.5f (%.4f r^2)\n", r, ok ? "one valid solid" : "not valid", away,
              away / (r * r));
  return away;
}

void test_w_of_height_15() {
  const TopoDS_Shape body = raised_w(15.0);
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  // 0.22: the prolonged rounding meets the flat's before the bend. 0.24,
  // 0.25 (the reported radius) and 0.3: past it.
  const double below = taken(body, 0.22);
  const double r24   = taken(body, 0.24);
  const double r25   = taken(body, 0.25);
  const double r30   = taken(body, 0.3);
  CHECK(below > 0.0 && r24 > 0.0 && r25 > 0.0 && r30 > 0.0);
  CHECK(test::near(r24 / (0.24 * 0.24), below / (0.22 * 0.22), 5e-3));
  CHECK(test::near(r25 / (0.25 * 0.25), below / (0.22 * 0.22), 5e-3));
  CHECK(test::near(r30 / (0.3 * 0.3), below / (0.22 * 0.22), 5e-3));
}

MITCAD_PORT_TEST("3749", test_w_of_height_15);

} // namespace
