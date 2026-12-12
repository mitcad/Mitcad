// SPDX-License-Identifier: MIT
// A Fillet and a Chamfer of a corner edge that ends where two cut-outs
// meet at one point (mitcad#4439, GitHub mitcad/Mitcad#1530, the
// reporter's block rebuilt from their pictures).
//
// A block 100 x 60 x 20. Seen from the top, its diagonals split it into
// four triangles; the triangle from the centre to the side x = 0 is cut
// out from the top down to z = 10, the triangle from the centre to the
// side x = 100 from the bottom up to z = 10. The two cut-outs meet only at
// the point (50, 30, 10), where six faces meet: the two walls and the
// floor of the top cut-out, the two walls and the ceiling of the bottom
// one. Each cut-out's vertical corner edge at the centre ends there, the
// two collinear. The geometry kernel counted six sharp edges at that
// vertex and failed (a crash inside the corner at the end of the rounding
// when the top edge was rounded alone, a failed corner when both were).
// Each cut-out's faces close round the vertex on their own (a fan of three
// edges): the rounding ends there as at the corner of a cut-out alone.
//
// Rounded with 5, Rolling Ball corners, the top cut-out's corner edge
// selected: with Tangent Chain on the chain takes the bottom cut-out's
// collinear corner edge as well and both are rounded, each ending on its
// own cut-out's floor or ceiling; with Tangent Chain off only the top one.
// Bevelled with 5 likewise. Checked: one valid closed solid, every face
// named, the rounding's (or bevel's) faces named after the edges, the
// material added inside the rounded cut-out(s) only, and the volume added
// the exact one: per edge 10 times the section between the walls (61.93
// degrees apart) and the arc, 25 (cot a - (pi / 2 - a)) with
// a = atan(0.6), or the bevel's triangle, 12.5 sin(2 a).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::ChamferSet;
using mitcad::geometry::ChamferType;
using mitcad::geometry::FilletSet;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kSize = 5.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int solids_of(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

TopoDS_Shape prism(const std::vector<gp_Pnt>& points, double height) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const gp_Pnt& p : points) {
    polygon.Add(p);
  }
  polygon.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(polygon.Wire()).Face(), gp_Vec(0.0, 0.0, height)).Shape();
}

TopoDS_Shape block() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 100.0, 60.0, 20.0).Shape();
  const TopoDS_Shape top = prism({gp_Pnt(0.0, 0.0, 10.0), gp_Pnt(0.0, 60.0, 10.0), gp_Pnt(50.0, 30.0, 10.0)}, 10.0);
  const TopoDS_Shape bottom =
      prism({gp_Pnt(100.0, 0.0, 0.0), gp_Pnt(100.0, 60.0, 0.0), gp_Pnt(50.0, 30.0, 0.0)}, 10.0);
  return BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(box, top).Shape(), bottom).Shape();
}

// The vertical corner edge at the centre from z0 to z0 + 10.
TopoDS_Edge corner_edge(const TopoDS_Shape& shape, double z0) {
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(it.Current()));
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    if (a.Distance(gp_Pnt(50.0, 30.0, a.Z())) < 1e-7 && b.Distance(gp_Pnt(50.0, 30.0, b.Z())) < 1e-7 &&
        std::abs(std::min(a.Z(), b.Z()) - z0) < 1e-7 && std::abs(std::max(a.Z(), b.Z()) - z0 - 10.0) < 1e-7) {
      return TopoDS::Edge(it.Current());
    }
  }
  return TopoDS_Edge();
}

bool inside(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

bool all_faces_named(const Shape& shape) {
  bool all = true;
  for (int f = 0; f < shape.face_count(); ++f) {
    if (shape.face_names(f).empty()) {
      std::fprintf(stderr, "face %d has no name\n", f);
      all = false;
    }
  }
  return all;
}

// The faces named `name` (or a piece of it, `name#k`).
int faces_named(const Shape& shape, const std::string& name) {
  int n = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& each : shape.face_names(f)) {
      if (each.compare(0, name.size(), name) == 0 && (each.size() == name.size() || each[name.size()] == '#')) {
        ++n;
        break;
      }
    }
  }
  return n;
}

// The volume a rounding (or a bevel) of one corner edge adds.
double added_per_edge(bool rounding) {
  const double a = std::atan(0.6);
  return rounding ? 10.0 * kSize * kSize * (1.0 / std::tan(a) - (0.5 * kPi - a))
                  : 10.0 * 0.5 * kSize * kSize * std::sin(2.0 * a);
}

struct Body {
  ShapePtr shape;
  std::string top;
  std::string bottom;
};

Body reporter_body() {
  Body body;
  body.shape = import_body(block(), "F1", 0);
  CHECK(mitcad::geometry::detail::is_valid(body.shape->occt()));
  CHECK(solids_of(body.shape->occt()) == 1);
  CHECK(body.shape->face_count() == 12);
  const TopoDS_Edge top = corner_edge(body.shape->occt(), 10.0);
  const TopoDS_Edge bottom = corner_edge(body.shape->occt(), 0.0);
  CHECK(!top.IsNull() && !bottom.IsNull());
  if (!top.IsNull() && !bottom.IsNull()) {
    body.top = body.shape->edge_name(body.shape->edge_index(top));
    body.bottom = body.shape->edge_name(body.shape->edge_index(bottom));
  }
  CHECK(!body.top.empty() && !body.bottom.empty());
  return body;
}

void check_result(const Body& body, const ShapePtr& result, bool rounding, bool chain, const char* what) {
  const TopoDS_Shape& made = result->occt();
  CHECK(mitcad::geometry::detail::is_valid(made));
  CHECK(solids_of(made) == 1);
  CHECK(all_faces_named(*result));
  const std::string kind = rounding ? "F2:fillet(" : "F2:chamfer(";
  const int on_top = faces_named(*result, kind + body.top + ")");
  const int on_bottom = faces_named(*result, kind + body.bottom + ")");
  std::fprintf(stderr, "%s: %d faces on the top edge, %d on the bottom edge\n", what, on_top, on_bottom);
  CHECK(on_top >= 1);
  CHECK(chain ? on_bottom >= 1 : on_bottom == 0);
  // Material 3 from the corner edge into each cut-out: inside the top
  // cut-out's rounding or bevel; inside the bottom one's with the chain.
  CHECK(inside(made, gp_Pnt(47.0, 30.0, 15.0)));
  CHECK(inside(made, gp_Pnt(47.0, 30.0, 10.05)));
  CHECK(inside(made, gp_Pnt(53.0, 30.0, 5.0)) == chain);
  CHECK(inside(made, gp_Pnt(53.0, 30.0, 9.95)) == chain);
  const double added = volume_of(made) - volume_of(body.shape->occt());
  const double want = (chain ? 2.0 : 1.0) * added_per_edge(rounding);
  std::fprintf(stderr, "%s: added %.6f, exact %.6f\n", what, added, want);
  CHECK_NEAR_TOL(added, want, 1e-6);
}

void test_rounding_with_and_without_the_tangent_chain() {
  const Body body = reporter_body();
  if (body.top.empty() || body.bottom.empty()) {
    return;
  }
  for (const bool chain : {true, false}) {
    FilletSet set;
    set.edges = {body.top};
    set.radius = kSize;
    set.tangent_chain = chain;
    const char* what = chain ? "rounding, Tangent Chain on" : "rounding, Tangent Chain off";
    ShapePtr result;
    try {
      result = mitcad::geometry::fillet("F2", *body.shape, std::vector<FilletSet>{set}, true);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "%s failed: %s\n", what, error.what());
      CHECK(false);
      continue;
    }
    check_result(body, result, true, chain, what);
  }
}

void test_bevel_with_and_without_the_tangent_chain() {
  const Body body = reporter_body();
  if (body.top.empty() || body.bottom.empty()) {
    return;
  }
  for (const bool chain : {true, false}) {
    ChamferSet set;
    set.edges = {body.top};
    set.spec.type = ChamferType::EqualDistance;
    set.spec.distance = kSize;
    set.tangent_chain = chain;
    const char* what = chain ? "bevel, Tangent Chain on" : "bevel, Tangent Chain off";
    ShapePtr result;
    try {
      result = mitcad::geometry::chamfer("F2", *body.shape, std::vector<ChamferSet>{set});
    } catch (const std::exception& error) {
      std::fprintf(stderr, "%s failed: %s\n", what, error.what());
      CHECK(false);
      continue;
    }
    check_result(body, result, false, chain, what);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_cut_outs_meeting_at_a_point) {
  test::guarded("test_rounding_with_and_without_the_tangent_chain",
                test::test_rounding_with_and_without_the_tangent_chain);
  test::guarded("test_bevel_with_and_without_the_tangent_chain", test::test_bevel_with_and_without_the_tangent_chain);
  if (test::failures == 0) {
    std::puts("test_fillet_cut_outs_meeting_at_a_point: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
