// SPDX-License-Identifier: MIT
// Shell of a block whose top edge loop is rounded with a variable radius
// (mitcad#4423, OCCT port patch 4423; the stress corpus's items of
// mitcad#4393, the geometry rebuilt here from their descriptions): a plate
// 1000 x 200 x 1, each top edge rounded 0.28 at its ends and 0.56 at its
// middle, hollowed 0.24 inside with no face removed; and a block 4 x 3 x 2
// rounded 0.21 / 0.42, hollowed 0.18. Both were refused ("the offset faces
// do not close up"): the kernel's inward offset failed on the roundings'
// tangential edges and at the loop's corners, where the roundings' radii
// vary at different rates.
//
// Each shell is one valid solid; its cavity is the inward offset of the
// rounded body: as large as the body less the wall all round (the plate's
// 999.52 x 199.52 x 0.52 less the roundings' offsets, 103676 mm3 in the OCCT
// lab; the block's 15.68 mm3), its faces the wall apart from the body's
// within 0.01 mm. The middle of the body is hollow; points in the bottom,
// the top, a side and under a rounding's middle are in the wall.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using mitcad::geometry::FilletSet;
using mitcad::geometry::FilletSize;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;
using mitcad::geometry::ShellSpec;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The name of the body's edge whose middle (by parameter) lies nearest to p.
std::string edge_near(const Shape& body, const gp_Pnt& p) {
  std::string best;
  double nearest = 1e100;
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(body.edge(i));
    const double distance = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p);
    if (distance < nearest) {
      nearest = distance;
      best = body.edge_name(i);
    }
  }
  return best;
}

TopAbs_State state_of(const Shape& solid, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(solid.occt(), p, 1e-7);
  return classifier.State();
}

// The smallest distance from the body's faces to the cavity's (the faces of
// the wall that do not touch the body's), as compounds of faces.
double cavity_apart(const Shape& body, const Shape& wall) {
  BRep_Builder builder;
  TopoDS_Compound outer;
  TopoDS_Compound inner;
  builder.MakeCompound(outer);
  builder.MakeCompound(inner);
  for (TopExp_Explorer it(body.occt(), TopAbs_FACE); it.More(); it.Next()) {
    builder.Add(outer, it.Current());
  }
  int faces = 0;
  for (TopExp_Explorer it(wall.occt(), TopAbs_FACE); it.More(); it.Next()) {
    BRepExtrema_DistShapeShape touching(it.Current(), outer);
    if (touching.IsDone() && touching.Value() > 1e-6) {
      builder.Add(inner, it.Current());
      ++faces;
    }
  }
  if (faces == 0) {
    return -1.0;
  }
  BRepExtrema_DistShapeShape distance(outer, inner);
  return distance.IsDone() ? distance.Value() : -1.0;
}

// The block (corner (x, y, 0), length l, width w, height h), its top edges
// rounded r1 at their ends and r2 at their middle, hollowed `wall` inside
// with no face removed.
void check_hollowed(double x, double y, double l, double w, double h, double r1, double r2, double wall,
                    double cavity, double cavity_tolerance, const char* what) {
  const ShapePtr block = import_body(BRepPrimAPI_MakeBox(gp_Pnt(x, y, 0), l, w, h).Shape(), "F1", 0);
  FilletSet set;
  set.edges = {edge_near(*block, gp_Pnt(x + 0.5 * l, y, h)), edge_near(*block, gp_Pnt(x + l, y + 0.5 * w, h)),
               edge_near(*block, gp_Pnt(x + 0.5 * l, y + w, h)), edge_near(*block, gp_Pnt(x, y + 0.5 * w, h))};
  set.size = FilletSize::Variable;
  set.radius = r1;
  set.radius2 = r1;
  set.mid = {{0.5, r2}};
  ShapePtr body;
  try {
    body = mitcad::geometry::fillet("F2", *block, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the variable rounding failed: %s\n", what, error.what());
  }
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = wall;
  ShapePtr hollow;
  try {
    hollow = mitcad::geometry::shell("F3", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
  CHECK(hollow != nullptr);
  if (!hollow) {
    return;
  }
  CHECK(BRepCheck_Analyzer(hollow->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(hollow->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  const double hollowed = volume_of(body->occt()) - volume_of(hollow->occt());
  const double apart = cavity_apart(*body, *hollow);
  std::printf("%s: the cavity %.2f mm3, %.4f mm from the body's faces\n", what, hollowed, apart);
  CHECK(std::abs(hollowed - cavity) <= cavity_tolerance);
  CHECK(std::abs(apart - wall) <= 0.01);
  const double cx = x + 0.5 * l;
  const double cy = y + 0.5 * w;
  CHECK(state_of(*hollow, gp_Pnt(cx, cy, 0.5 * h)) == TopAbs_OUT);
  CHECK(state_of(*hollow, gp_Pnt(cx, cy, 0.5 * wall)) == TopAbs_IN);
  CHECK(state_of(*hollow, gp_Pnt(cx, cy, h - 0.5 * wall)) == TopAbs_IN);
  CHECK(state_of(*hollow, gp_Pnt(x + 0.5 * wall, cy, 0.5 * h)) == TopAbs_IN);
  // Under the middle of the front edge's rounding (radius r2 there), along
  // its bisector, half the wall in from the rounded face.
  const double inward = r2 - (r2 - 0.5 * wall) / std::sqrt(2.0);
  CHECK(state_of(*hollow, gp_Pnt(cx, y + inward, h - inward)) == TopAbs_IN);
}

void test_plate() {
  check_hollowed(-500.0, -100.0, 1000.0, 200.0, 1.0, 0.28, 0.56, 0.24, 103676.0, 5.0,
                 "the plate rounded 0.28 / 0.56, 0.24 inside");
}

void test_block() {
  check_hollowed(-2.0, -1.5, 4.0, 3.0, 2.0, 0.21, 0.42, 0.18, 15.68, 0.05,
                 "the block rounded 0.21 / 0.42, 0.18 inside");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_variable_rounding_loop) {
  test::guarded("test_plate", test::test_plate);
  test::guarded("test_block", test::test_block);
  if (test::failures == 0) {
    std::puts("test_shell_variable_rounding_loop: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
