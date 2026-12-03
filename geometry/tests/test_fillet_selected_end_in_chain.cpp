// SPDX-License-Identifier: MIT
// A rounding of one edge, Tangent Chain off, whose edge runs on smoothly
// into edges not selected (mitcad#2972): a block 30 x 20 x 10 with its four
// vertical edges rounded 1.3, so that its bottom edges and the corners'
// arcs make one tangent loop. The rounding of the bottom edge at x = x0
// ends at the arcs' vertices, cut by the corner roundings (the geometry
// kernel's contour stopped there, port patch 2972): exactly the rounded
// block less the rounding's corner region carried straight along the edge
// past both vertices. Then the CAD acid tests' "corner cascade" bottom
// (TESTS.md, acid-5 stages 4 and 5, rebuilt here from its dimensions): the
// same block 1 m from the origin, the bottom edge along x at y = 1000
// bevelled 0.00002 and the one along y at x = 1000 rounded 0.000025, both
// without their chains; each keeps its own dressup.

#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::ChamferSet;
using mitcad::geometry::FilletSet;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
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

// Faces of the shape with a name that starts with `prefix`.
int faces_named(const Shape& shape, const std::string& prefix) {
  int n = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, prefix.size(), prefix) == 0) {
        ++n;
        break;
      }
    }
  }
  return n;
}

int solids_of(const Shape& shape) {
  int n = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// The block from (x0, x0, x0), its vertical edges rounded 1.3 (feature F2).
ShapePtr rounded_block(double x0) {
  const ShapePtr block =
    import_body(BRepPrimAPI_MakeBox(gp_Pnt(x0, x0, x0), gp_Pnt(x0 + 30, x0 + 20, x0 + 10)).Shape(), "F1", 0);
  FilletSet vertical;
  vertical.edges = {edge_near(*block, gp_Pnt(x0, x0, x0 + 5)), edge_near(*block, gp_Pnt(x0 + 30, x0, x0 + 5)),
                    edge_near(*block, gp_Pnt(x0 + 30, x0 + 20, x0 + 5)),
                    edge_near(*block, gp_Pnt(x0, x0 + 20, x0 + 5))};
  vertical.radius = 1.3;
  return mitcad::geometry::fillet("F2", *block, std::vector<FilletSet>{vertical});
}

// The rounding of 0.5 of the bottom edge at x = 0 ends at the arcs,
// cut by the corner roundings: the corner square less the rounding's
// circle, carried along y over the whole block, is what it takes away.
void test_rounding_ends_against_the_corner_roundings() {
  const ShapePtr body = rounded_block(0);
  const std::string bottom = edge_near(*body, gp_Pnt(0, 10, 0));
  const double r = 0.5;
  FilletSet set;
  set.edges = {bottom};
  set.radius = r;
  set.tangent_chain = false;
  ShapePtr rounded;
  try {
    rounded = mitcad::geometry::fillet("F3", *body, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the rounding of the one bottom edge failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(mitcad::geometry::detail::is_valid(rounded->occt()));
  CHECK(solids_of(*rounded) == 1);
  CHECK(faces_named(*rounded, "F3:fillet(" + bottom + ")") == 1);
  CHECK(faces_named(*rounded, "F3:") == 1);
  const TopoDS_Shape square = BRepPrimAPI_MakeBox(gp_Pnt(0, -1, 0), gp_Pnt(r, 21, r)).Shape();
  const TopoDS_Shape circle = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(r, -1, r), gp_Dir(0, 1, 0)), r, 22).Shape();
  const TopoDS_Shape corner = BRepAlgoAPI_Cut(square, circle).Shape();
  const double exact = volume_of(BRepAlgoAPI_Cut(body->occt(), corner).Shape());
  const double taken = volume_of(body->occt()) - volume_of(rounded->occt());
  CHECK_NEAR_TOL(taken, volume_of(body->occt()) - exact, 1e-4);
}

// acid-5's bottom, 1 m from the origin: the bevel of 0.00002 and the
// rounding of 0.000025 each on their one edge, each kept.
void test_corner_cascade_bottom() {
  const ShapePtr body = rounded_block(1000);
  const std::string along_x = edge_near(*body, gp_Pnt(1015, 1000, 1000));
  ChamferSet bevel;
  bevel.edges = {along_x};
  bevel.spec.distance = 0.00002;
  bevel.tangent_chain = false;
  ShapePtr bevelled;
  try {
    bevelled = mitcad::geometry::chamfer("F6", *body, std::vector<ChamferSet>{bevel});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the bevel of 0.00002 failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(mitcad::geometry::detail::is_valid(bevelled->occt()));
  CHECK(faces_named(*bevelled, "F6:chamfer(" + along_x + ")") == 1);
  const std::string along_y = edge_near(*bevelled, gp_Pnt(1000, 1010, 1000));
  FilletSet round;
  round.edges = {along_y};
  round.radius = 0.000025;
  round.tangent_chain = false;
  ShapePtr rounded;
  try {
    rounded = mitcad::geometry::fillet("F7", *bevelled, std::vector<FilletSet>{round});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the rounding of 0.000025 failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(mitcad::geometry::detail::is_valid(rounded->occt()));
  CHECK(solids_of(*rounded) == 1);
  CHECK(faces_named(*rounded, "F7:fillet(" + along_y + ")") == 1);
  CHECK(faces_named(*rounded, "F7:") == 1);
  CHECK(faces_named(*rounded, "F6:chamfer(" + along_x + ")") == 1);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_selected_end_in_chain) {
  test::guarded("test_rounding_ends_against_the_corner_roundings",
                test::test_rounding_ends_against_the_corner_roundings);
  test::guarded("test_corner_cascade_bottom", test::test_corner_cascade_bottom);
  if (test::failures == 0) {
    std::puts("test_fillet_selected_end_in_chain: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
