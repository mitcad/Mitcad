// SPDX-License-Identifier: MIT
// Port patch 7140 on another body (mitcad#7115, mitcad#6826): the 2D curve of
// a cut that comes to the end of a rounding's surface stays within the surface.
//
// A round groove along an arc in a block's top ends in a flat cap; the cap's
// edge with the groove is rounded. The top cuts the rounding down to a point
// at either end, where its surface ends in spans of 1.5e-8 to 3e-8 of degree
// 11 since port patch 7115. With that patch and without 7070, 7105 and 7140
// the cut's 2D curve ran up to 3.9e-5 past that end, where the surface's last
// polynomial is thousands of mm away: with 5, half the groove's radius, the end
// piece's area was -1.5e16 mm2, with 7 -2.6e9.
//
// The same on a groove of other sizes and on the crescent groove of port test
// 7115.
//
// The rounding ends where the ball touches the block's top, and there the last
// digits of the sizes decided whether the cut's line ended at that point, ran
// past it and folded, or was not found (mitcad#7762: the wider groove with 2.4
// was not valid on Windows). Port patch 7816 makes such a cut section by section.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

// The groove: a tube along an arc about the vertical axis at (path, 0), from
// 0.1 before the X axis to 0.6 past it, the block's top (z = 10) at 0.85 of
// the tube's radius below its centre.
struct ArcGroove {
  double path;
  double tube;
};

TopoDS_Shape grooved(const ArcGroove& groove) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -40.0, 0.0), gp_Pnt(40.0, 0.0, 10.0)).Shape();
  const gp_Pnt       centre(groove.path, 0.0, 10.0 + 0.85 * groove.tube);
  const gp_Ax2       about(centre, gp::DZ(), gp::DX().Reversed());
  const TopoDS_Shape ring = BRepPrimAPI_MakeTorus(about, groove.path, groove.tube, 0.7).Shape();
  gp_Trsf            turn;
  turn.SetRotation(gp_Ax1(centre, gp::DZ()), -0.1);
  return BRepAlgoAPI_Cut(block, BRepBuilderAPI_Transform(ring, turn, true).Shape()).Shape();
}

// How far the 2D curves of the body's spline faces leave their surfaces.
double farthest_beyond(const TopoDS_Shape& shape) {
  double farthest = 0.0;
  for (TopExp_Explorer at(shape, TopAbs_FACE); at.More(); at.Next()) {
    const TopoDS_Face                      face = TopoDS::Face(at.Current());
    const occ::handle<Geom_BSplineSurface> spline =
        occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(face));
    if (spline.IsNull()) {
      continue;
    }
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    spline->Bounds(u0, u1, v0, v1);
    for (TopExp_Explorer edge(face, TopAbs_EDGE); edge.More(); edge.Next()) {
      double                          first = 0.0, last = 0.0;
      const occ::handle<Geom2d_Curve> curve =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Current()), face, first, last);
      for (int i = 0; !curve.IsNull() && i <= 2000; ++i) {
        const gp_Pnt2d point = curve->Value(first + (last - first) * i / 2000.0);
        farthest = std::max({farthest, u0 - point.X(), point.X() - u1, v0 - point.Y(), point.Y() - v1});
      }
    }
  }
  return farthest;
}

// Rounds the edge at the point `on`; `smallest` is the area of the smallest
// face, by the OCCT lab to 1e-6. By the default rule, which reads crowded faces
// a little off, no area may be out of all proportion.
void check_rounded(const char* what, const TopoDS_Shape& body, const gp_Pnt& on, double radius, double smallest) {
  const std::vector<TopoDS_Edge> edges =
      port::edges_where(body, [&](const gp_Pnt& middle) { return middle.Distance(on) < 1.0e-4; });
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, edges, radius);
  const bool         ok     = !result.IsNull() && port::valid(result);
  CHECK(ok);
  if (!ok) {
    return;
  }
  const double beyond = farthest_beyond(result);
  double       least  = 1.0e300;
  double       most   = 0.0;
  for (TopExp_Explorer face(result, TopAbs_FACE); face.More(); face.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face.Current(), props);
    most = std::max(most, std::abs(props.Mass()));
    GProp_GProps fine;
    BRepGProp::SurfaceProperties(face.Current(), fine, 1.0e-6);
    least = std::min(least, fine.Mass());
  }
  std::printf("%s rounded with %g: 2D curves %.2g past their surfaces, smallest face %.4f mm2 (%.4f), largest area %.6g\n",
              what, radius, beyond, least, smallest, most);
  CHECK(beyond < 1.0e-9);
  CHECK(std::abs(least - smallest) < 0.02);
  CHECK(most < 1.0e4);
}

void check_arc_groove(const char* what, const ArcGroove& groove, double radius, double smallest) {
  const gp_Pnt lowest(groove.path * (1.0 - std::cos(0.6)), -groove.path * std::sin(0.6), 10.0 - 0.15 * groove.tube);
  check_rounded(what, grooved(groove), lowest, radius, smallest);
}

void test_arc_groove_end_rounded() {
  check_arc_groove("arc groove", {40.0, 10.0}, 4.5, 1.5794);
  check_arc_groove("arc groove", {40.0, 10.0}, 5.0, 1.9018);
  check_arc_groove("arc groove", {40.0, 10.0}, 7.0, 3.3552);
  check_arc_groove("arc groove", {40.0, 10.0}, 8.0, 4.1325);
}

void test_wider_arc_groove_end_rounded() {
  check_arc_groove("wider arc groove", {60.0, 8.0}, 2.4, 0.5043);
  check_arc_groove("wider arc groove", {60.0, 8.0}, 4.0, 1.3093);
  check_arc_groove("wider arc groove", {60.0, 8.0}, 5.6, 2.3691);
  check_arc_groove("wider arc groove", {60.0, 8.0}, 6.4, 2.9502);
}

// The radius moved by a few of its last digits: without port patch 7816 each of
// these came out not valid in the OCCT lab, that moved by 1e-14 by the exact
// check only.
void test_wider_arc_groove_end_whatever_the_last_digits() {
  for (const double moved : {1.0e-15, -1.0e-15, 7.7e-15, -7.7e-15, 1.0e-14, -1.0e-14, 7.7e-14, 1.0e-13, 2.3e-13,
                             -4.1e-13, -7.7e-13, -1.0e-12}) {
    char what[64];
    std::snprintf(what, sizeof what, "wider arc groove, radius moved by %g of it,", moved);
    check_arc_groove(what, {60.0, 8.0}, 2.4 * (1.0 + moved), 0.5043);
  }
}

void test_crescent_groove_floor_cut_within_its_rounding() {
  const TopoDS_Shape post = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 1.0), gp::DZ()), 8.0, 29.0).Shape();
  const TopoDS_Shape cut = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 12.0, 20.0), gp::DZ()), 5.5, 15.0).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(post, cut).Shape();
  check_rounded("crescent groove", body, gp_Pnt(0.0, 6.5, 20.0), 2.6, 0.9281);
  check_rounded("crescent groove", body, gp_Pnt(0.0, 6.5, 20.0), 2.8, 1.0540);
  check_rounded("crescent groove", body, gp_Pnt(0.0, 6.5, 20.0), 3.0, 1.1841);
}

} // namespace

MITCAD_PORT_TEST("7140", test_arc_groove_end_rounded);
MITCAD_PORT_TEST("7140", test_wider_arc_groove_end_rounded);
MITCAD_PORT_TEST("7140", test_wider_arc_groove_end_whatever_the_last_digits);
MITCAD_PORT_TEST("7140", test_crescent_groove_floor_cut_within_its_rounding);
