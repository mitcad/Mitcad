// SPDX-License-Identifier: MIT
// A tooth's tip rounded wider than both faces beside its edge (mitcad#4124).
//
// A tooth 3 high whose section is the triangle (-4, -32.4827), (-1, -35),
// (-1, -37): its sides leave the tip at 40 and at 56.4 degrees to the x axis.
// Its top is a plane rising 2 in 31.5 along y; its tip is cut by a slanted
// facet that runs down from the top to the tip's corner at z = 0.5, 140
// degrees to the top. The edge between the top and the facet, 0.66 long,
// crosses the tooth obliquely from one side to the other, and is rounded with
// 4, which touches both planes 1.456 from the edge (4 tan 20 degrees). In
// every section across the edge the facet is at most 0.7 wide (it narrows to
// the side it meets at an acute angle), and the top ends in a point with the
// other side at the edge's other end: the ball touches neither face within
// the edge's length, and the geometry kernel's rolling ball finds no start.
//
// The design's stored body has the rounding as a cylinder of radius 4 tangent
// to both planes, cut by the tooth's two sides, the facet left as a sliver at
// the tip's corner: the rounding of the edge running on past its ends, which
// the sides then cut. The dressup builds it so on the body with the space past
// the sides filled between the two faces continued (fill_overflow's space past
// the rims the chain ends on, where the faces end in a point at the edge's
// ends). The reference here is the same rounding made another way: a wedge
// between the two planes, long along the edge, rounded by OCCT alone, and the
// material that rounding takes away cut from the tooth.

#include <cmath>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 4.0;

// The edge's ends on the tooth's sides, and the tip's corner the facet runs
// down to.
const gp_Pnt kUpper(-2.89798, -33.40740, 1.41835);
const gp_Pnt kLower(-2.94817, -34.06651, 1.37652);
const gp_Pnt kCorner(-4.0, -32.4827, 0.5);

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return props.Mass();
}

// The top's plane (through the edge, level across x) and the facet's
// (through the edge and the corner), each with a point above it, on the side
// cut away.
gp_Pln top_plane() {
  const gp_Vec along(kUpper, kLower);
  const gp_Vec normal = gp_Vec(1, 0, 0).Crossed(along);
  return gp_Pln(kUpper, gp_Dir(normal.Z() < 0.0 ? normal.Reversed() : normal));
}

gp_Pln facet_plane() {
  const gp_Vec normal = gp_Vec(kUpper, kLower).Crossed(gp_Vec(kUpper, kCorner));
  return gp_Pln(kUpper, gp_Dir(normal.Z() < 0.0 ? normal.Reversed() : normal));
}

// The half-space under a plane whose normal points up, within a box.
TopoDS_Shape under(const gp_Pln& plane) {
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(plane, -100, 100, -100, 100).Face();
  const gp_Pnt below = plane.Location().Translated(gp_Vec(plane.Axis().Direction()) * -1.0);
  return BRepPrimAPI_MakeHalfSpace(face, below).Solid();
}

// The tooth: the triangle 3 high, under its top and its facet.
TopoDS_Shape tooth() {
  BRepBuilderAPI_MakePolygon triangle(gp_Pnt(-4, -32.4827, 0), gp_Pnt(-1, -35, 0), gp_Pnt(-1, -37, 0), true);
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(triangle.Wire()).Face();
  TopoDS_Shape shape = BRepPrimAPI_MakePrism(section, gp_Vec(0, 0, 3)).Shape();
  shape = BRepAlgoAPI_Common(shape, under(top_plane())).Shape();
  shape = BRepAlgoAPI_Common(shape, under(facet_plane())).Shape();
  return shape;
}

// The material a rounding of the edge with kRadius takes away, made apart: a
// wedge under both planes, 20 long along the edge, rounded along its edge by
// OCCT's fillet, and what the rounding took from it.
TopoDS_Shape taken_by_rounding() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-10, -45, -5), gp_Pnt(5, -23, 5)).Shape();
  const TopoDS_Shape wedge =
      BRepAlgoAPI_Common(BRepAlgoAPI_Common(box, under(top_plane())).Shape(), under(facet_plane())).Shape();
  // (The wedge's edge between the two planes: the one through the middle of
  // the tooth's.)
  const gp_Pnt middle(0.5 * (kUpper.XYZ() + kLower.XYZ()));
  BRepFilletAPI_MakeFillet maker(wedge);
  for (TopExp_Explorer ex(wedge, TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
    const BRepAdaptor_Curve curve(edge);
    gp_Pnt p;
    gp_Vec d;
    curve.D1(0.5 * (curve.FirstParameter() + curve.LastParameter()), p, d);
    if (gp_Vec(p, middle).Crossed(d).Magnitude() <= 1e-6 * d.Magnitude() * (1.0 + p.Distance(middle))) {
      maker.Add(kRadius, edge);
    }
  }
  maker.Build();
  if (!maker.IsDone()) {
    throw std::runtime_error("the reference wedge's rounding failed");
  }
  return BRepAlgoAPI_Cut(wedge, maker.Shape()).Shape();
}

std::string edge_through(const Shape& shape, const gp_Pnt& middle) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (BRep_Tool::Degenerated(shape.edge(i))) {
      continue;
    }
    const BRepAdaptor_Curve curve(shape.edge(i));
    if (curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(middle) < 1e-3) {
      return shape.edge_name(i);
    }
  }
  return {};
}

bool inside(const Shape& shape, const gp_Pnt& point) {
  return BRepClass3d_SolidClassifier(shape.occt(), point, 1e-7).State() == TopAbs_IN;
}

void test_tooth_tip_rounded_past_both_faces() {
  const ShapePtr body = import_body(tooth(), "F1", 0);
  CHECK(body != nullptr && body->face_count() == 6);
  if (!body) {
    return;
  }
  const std::string edge = edge_through(*body, gp_Pnt(0.5 * (kUpper.XYZ() + kLower.XYZ())));
  CHECK(!edge.empty());
  ShapePtr rounded;
  std::string error;
  try {
    rounded = fillet("F2", *body, std::vector<std::string>{edge}, kRadius);
  } catch (const std::runtime_error& failed) {
    error = failed.what();
  }
  if (!rounded) {
    std::fprintf(stderr, "tooth tip: %s\n", error.c_str());
    CHECK(rounded != nullptr);
    return;
  }
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  for (int f = 0; f < rounded->face_count(); ++f) {
    CHECK(!rounded->face_names(f).empty());
  }
  // The six faces and the rounding: the facet left as a sliver at the tip's
  // corner.
  std::printf("tooth tip: %d faces\n", rounded->face_count());
  CHECK(rounded->face_count() == 7);
  const double expected = volume_of(BRepAlgoAPI_Cut(body->occt(), taken_by_rounding()).Shape());
  const double got = volume_of(rounded->occt());
  std::printf("tooth tip: %.9f mm3 taken away, the reference %.9f\n", volume_of(body->occt()) - got,
              volume_of(body->occt()) - expected);
  CHECK(std::abs(got - expected) <= 1e-6);
  // Air where the edge was, and at the top's contact line's middle within
  // the tooth only just under the top; the material under the rounding.
  CHECK(!inside(*rounded, gp_Pnt(0.5 * (kUpper.XYZ() + kLower.XYZ())).Translated(gp_Vec(0, 0, -0.05))));
  CHECK(inside(*rounded, gp_Pnt(-2.0, -34.6, 0.5)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_tooth_tip) {
  test::guarded("test_tooth_tip_rounded_past_both_faces", test::test_tooth_tip_rounded_past_both_faces);
  if (test::failures == 0) {
    std::puts("test_fillet_tooth_tip: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
