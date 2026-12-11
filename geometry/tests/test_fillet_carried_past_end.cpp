// SPDX-License-Identifier: MIT
// A rounding carried on past its edge's ends along the face it runs along
// (mitcad#4266).
//
// A stem 2 wide (x -1..1, y -24..0) whose top falls 2 in 31.5 towards -y up
// to y = kCrease and is flat at z = 3 beyond. A tooth stands on the stem's
// side x = 1: the triangle (1, -11), (1, -13), (4, kCrease), under the same
// top, its tip cut by a slanted facet that runs from the line x = 1, z = 3
// down to the tip at z = 0.5 (140 degrees to the top). The facet's edge with
// the top crosses the tooth at a slant, from (1.18, -10.85) on the tooth's
// side nearer the flat top to (1.31, -12.54) on the other; its line runs on
// over the gap beside the tooth to the stem's corner at (1, kCrease, 3). A
// second tooth, its tip whole, stands further along at (1, -19), (1, -21),
// (4, kCrease - 8).
//
// The edge is rounded with 1, which touches both planes 0.364 from the edge
// (tan 20 degrees). The rounding's contact on the top lies over the stem at
// both of the edge's ends: the top goes on past the tooth's sides there,
// where the facet ends. The geometry kernel ends the rounding on the
// tooth's sides; the design this comes from carries it on along the edge's
// line past both ends as far as it takes material: it takes a thin sliver
// off the stem's top edge, up to where its contact leaves the stem towards
// -y and up to where it rises above the flat top towards +y, and leaves the
// second tooth whole. The dressup builds it so on the body with the space
// past the ends filled between the two faces continued
// (carried_on_past_ends). The reference here is the same rounding made
// another way: a wedge between the two planes, long along the edge (y -16
// to 1), rounded by OCCT alone, and the material that rounding takes away
// cut from the body.

#include <cmath>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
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
#include <ShapeUpgrade_UnifySameDomain.hxx>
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

constexpr double kRadius = 1.0;
// Where the top's slope ends, and the first tooth's tip.
constexpr double kCrease = -8.4827;
// The top's fall along y.
constexpr double kSlope = 2.0 / 31.5;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return props.Mass();
}

// The sloped top's plane (level across x) and the facet's (through the line
// x = 1, z = 3, falling 5 in 6 along x), each with its normal pointing up.
gp_Pln top_plane() {
  return gp_Pln(gp_Pnt(0.0, kCrease, 3.0), gp_Dir(gp_Vec(0.0, -kSlope, 1.0)));
}

gp_Pln facet_plane() { return gp_Pln(gp_Pnt(1.0, 0.0, 3.0), gp_Dir(gp_Vec(5.0 / 6.0, 0.0, 1.0))); }

// The half-space under a plane whose normal points up.
TopoDS_Shape under(const gp_Pln& plane) {
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(plane, -100, 100, -100, 100).Face();
  const gp_Pnt below = plane.Location().Translated(gp_Vec(plane.Axis().Direction()) * -1.0);
  return BRepPrimAPI_MakeHalfSpace(face, below).Solid();
}

// The region under the top: sloped up to the crease, flat beyond.
TopoDS_Shape under_top() {
  BRepBuilderAPI_MakePolygon profile;
  profile.Add(gp_Pnt(-6, -24, 0));
  profile.Add(gp_Pnt(-6, 0, 0));
  profile.Add(gp_Pnt(-6, 0, 3));
  profile.Add(gp_Pnt(-6, kCrease, 3));
  profile.Add(gp_Pnt(-6, -24, 3 + (-24 - kCrease) * kSlope));
  profile.Close();
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(profile.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(section, gp_Vec(12, 0, 0)).Shape();
}

TopoDS_Shape tooth(const gp_Pnt& a, const gp_Pnt& b, const gp_Pnt& tip) {
  BRepBuilderAPI_MakePolygon triangle(a, b, tip, true);
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(triangle.Wire()).Face();
  return BRepAlgoAPI_Common(BRepPrimAPI_MakePrism(section, gp_Vec(0, 0, 3)).Shape(), under_top()).Shape();
}

// The stem with its two teeth, the faces of one plane joined.
TopoDS_Shape stem() {
  const TopoDS_Shape bar =
      BRepAlgoAPI_Common(BRepPrimAPI_MakeBox(gp_Pnt(-1, -24, 0), gp_Pnt(1, 0, 3)).Shape(), under_top()).Shape();
  const TopoDS_Shape faceted =
      BRepAlgoAPI_Common(tooth(gp_Pnt(1, -11, 0), gp_Pnt(1, -13, 0), gp_Pnt(4, kCrease, 0)), under(facet_plane()))
          .Shape();
  const TopoDS_Shape whole = tooth(gp_Pnt(1, -19, 0), gp_Pnt(1, -21, 0), gp_Pnt(4, kCrease - 8.0, 0));
  const TopoDS_Shape joined =
      BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(bar, faceted).Shape(), whole).Shape();
  ShapeUpgrade_UnifySameDomain unify(joined, true, true, false);
  unify.Build();
  return unify.Shape();
}

// Whether a point lies on a plane.
bool on_plane(const gp_Pln& plane, const gp_Pnt& p) { return plane.Distance(p) <= 1e-6; }

// The edge between the top and the facet.
std::string facet_edge(const Shape& shape) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (BRep_Tool::Degenerated(shape.edge(i))) {
      continue;
    }
    const BRepAdaptor_Curve curve(shape.edge(i));
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    if (on_plane(top_plane(), a) && on_plane(top_plane(), b) && on_plane(facet_plane(), a) &&
        on_plane(facet_plane(), b)) {
      return shape.edge_name(i);
    }
  }
  return {};
}

// The material a rounding of the edge's line with kRadius takes away, made
// apart: a wedge under both planes, y -16 to 1, rounded along its edge by
// OCCT's fillet, and what the rounding took from it.
TopoDS_Shape taken_by_rounding() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-2, -16, -2), gp_Pnt(4, 1, 5)).Shape();
  const TopoDS_Shape wedge =
      BRepAlgoAPI_Common(BRepAlgoAPI_Common(box, under(top_plane())).Shape(), under(facet_plane())).Shape();
  BRepFilletAPI_MakeFillet maker(wedge);
  for (TopExp_Explorer ex(wedge, TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    if (on_plane(top_plane(), a) && on_plane(top_plane(), b) && on_plane(facet_plane(), a) &&
        on_plane(facet_plane(), b)) {
      maker.Add(kRadius, edge);
    }
  }
  maker.Build();
  if (!maker.IsDone()) {
    throw std::runtime_error("the reference wedge's rounding failed");
  }
  return BRepAlgoAPI_Cut(wedge, maker.Shape()).Shape();
}

bool inside(const Shape& shape, const gp_Pnt& point) {
  return BRepClass3d_SolidClassifier(shape.occt(), point, 1e-7).State() == TopAbs_IN;
}

void test_rounding_carried_on_over_the_stem() {
  const ShapePtr body = import_body(stem(), "F1", 0);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string edge = facet_edge(*body);
  CHECK(!edge.empty());
  ShapePtr rounded;
  std::string error;
  try {
    rounded = fillet("F2", *body, std::vector<std::string>{edge}, kRadius);
  } catch (const std::runtime_error& failed) {
    error = failed.what();
  }
  if (!rounded) {
    std::fprintf(stderr, "carried past end: %s\n", error.c_str());
    CHECK(rounded != nullptr);
    return;
  }
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer ex(rounded->occt(), TopAbs_SOLID); ex.More(); ex.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  for (int f = 0; f < rounded->face_count(); ++f) {
    CHECK(!rounded->face_names(f).empty());
  }
  const double expected = volume_of(BRepAlgoAPI_Cut(body->occt(), taken_by_rounding()).Shape());
  const double got = volume_of(rounded->occt());
  std::printf("carried past end: %.9f mm3 taken away, the reference %.9f\n", volume_of(body->occt()) - got,
              volume_of(body->occt()) - expected);
  CHECK(std::abs(got - expected) <= 1e-6);
  // The stem's top edge cut between the tooth and the flat top's end of the
  // rounding (0.05 deep at y = -8); the stem under it, the second tooth and
  // the stem's corner past the rounding's ends whole.
  CHECK(inside(*body, gp_Pnt(0.995, -8.0, 2.99)));
  CHECK(!inside(*rounded, gp_Pnt(0.995, -8.0, 2.99)));
  CHECK(inside(*rounded, gp_Pnt(0.9, -8.0, 2.9)));
  CHECK(inside(*rounded, gp_Pnt(0.999, -14.0, 2.6)));
  CHECK(inside(*rounded, gp_Pnt(0.999, -3.0, 2.999)));
  CHECK(inside(*rounded, gp_Pnt(1.5, -19.0, 2.3)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_carried_past_end) {
  test::guarded("test_rounding_carried_on_over_the_stem", test::test_rounding_carried_on_over_the_stem);
  if (test::failures == 0) {
    std::puts("test_fillet_carried_past_end: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
