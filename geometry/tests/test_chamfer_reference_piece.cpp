// SPDX-License-Identifier: MIT
// An unequal chamfer whose measured face is named as one piece of a face
// that a step before split (mitcad#3385). The stress corpus's rounded
// spline plate with a hole leaving a 0.0001 mm wall at its rim: the hole
// splits the top face into pieces (`F2:end#0`, `F2:end#1`), the chamfer of
// the rim's edge names the top as `F2:end#1` and the edge borders
// `F2:end#0`. It was refused: "an edge does not border the face its
// distance is measured on". Which piece is #0 depends on the step that
// split the face, not on the face the distance is measured on; the edge
// borders that face, so the distance is measured on its piece.
//
// Rebuilt here: a block 30 wide, 10 high and 20 deep with a slot 10 wide
// and 4 deep across its top, which leaves the top in two pieces, named
// T#0 (x 0..10) and T#1 (x 20..30). The edge between T#0 and the left side
// (x = 0) is chamfered 3 along the top and 1 down the side:
//   - with the reference T#1 (the other piece of the top), as with T#0:
//     built, the bevel from (3, z 10) to (0, z 9), 1.5 mm2 along 20 taken
//     away;
//   - with the reference the bottom (a face the edge does not border, and
//     no piece of a face it borders): refused as before.

#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The block with the slot across its top, its section in the xz plane
// extruded 20 along y.
TopoDS_Shape slotted_block() {
  const std::vector<std::pair<double, double>> section = {{0, 0},  {30, 0}, {30, 10}, {20, 10},
                                                          {20, 6}, {10, 6}, {10, 10}, {0, 10}};
  BRepBuilderAPI_MakePolygon polygon;
  for (const auto& p : section) {
    polygon.Add(gp_Pnt(p.first, 0, p.second));
  }
  polygon.Close();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 20, 0)).Shape();
}

gp_Pnt centre_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

// The block's faces named: the two pieces of the top T#0 (left) and T#1
// (right), the bottom B, the others N1, N2, ...
ShapePtr named_block() {
  const TopoDS_Shape body = slotted_block();
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const gp_Pnt c = centre_of(f.Current());
    std::string name;
    if (std::abs(c.Z() - 10) < 1e-9) {
      name = c.X() < 15 ? "T#0" : "T#1";
    } else if (std::abs(c.Z()) < 1e-9) {
      name = "B";
    } else {
      name = "N" + std::to_string(++i);
    }
    faces.push_back({f.Current(), {name}});
  }
  return std::make_shared<Shape>(body, faces);
}

// The name of the edge whose middle is at p (empty when none is).
std::string edge_at(const Shape& shape, const gp_Pnt& p) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (BRep_Tool::Degenerated(shape.edge(i))) {
      continue;
    }
    const BRepAdaptor_Curve curve(shape.edge(i));
    if (curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p) < 1e-6) {
      return shape.edge_name(i);
    }
  }
  return {};
}

bool has_vertex_at(const Shape& shape, const gp_Pnt& p) {
  for (TopExp_Explorer v(shape.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p) < 1e-6) {
      return true;
    }
  }
  return false;
}

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

ChamferSet left_rim(const Shape& body, const std::string& reference) {
  ChamferSet set;
  set.edges = {edge_at(body, gp_Pnt(0, 10, 10))};
  set.spec.type = ChamferType::TwoDistances;
  set.spec.distance = 3;  // along the reference face
  set.spec.distance2 = 1; // down the side
  set.spec.reference_face = reference;
  return set;
}

void test_measured_on_the_piece_the_edge_borders() {
  const ShapePtr body = named_block();
  const std::string edge = edge_at(*body, gp_Pnt(0, 10, 10));
  CHECK(!edge.empty());
  CHECK(edge.find("T#0") != std::string::npos);
  const double block = (30.0 * 10 - 10.0 * 4) * 20;
  CHECK_NEAR(volume_of(*body), block);
  for (const char* reference : {"T#1", "T#0"}) {
    ShapePtr result;
    try {
      result = chamfer("C", *body, {left_rim(*body, reference)});
    } catch (const std::exception& e) {
      std::fprintf(stderr, "reference %s: %s\n", reference, e.what());
      CHECK(false);
      continue;
    }
    CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
    CHECK_NEAR(volume_of(*result), block - 0.5 * 3 * 1 * 20);
    // 3 along the top, 1 down the side; not the other way round.
    CHECK(has_vertex_at(*result, gp_Pnt(3, 0, 10)));
    CHECK(has_vertex_at(*result, gp_Pnt(0, 0, 9)));
    CHECK(!has_vertex_at(*result, gp_Pnt(1, 0, 10)));
    CHECK(!has_vertex_at(*result, gp_Pnt(0, 0, 7)));
  }
  // The input is left as it was.
  CHECK_NEAR(volume_of(*body), block);
}

void test_a_face_the_edge_does_not_border_is_refused() {
  const ShapePtr body = named_block();
  bool refused = false;
  try {
    chamfer("C", *body, {left_rim(*body, "B")});
  } catch (const std::invalid_argument& e) {
    refused = std::string(e.what()).find("does not border") != std::string::npos;
    if (!refused) {
      std::fprintf(stderr, "bottom as reference: %s\n", e.what());
    }
  } catch (const std::exception& e) {
    std::fprintf(stderr, "bottom as reference, not refused as an argument: %s\n", e.what());
  }
  CHECK(refused);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_reference_piece) {
  test::guarded("measured on the piece the edge borders", test::test_measured_on_the_piece_the_edge_borders);
  test::guarded("a face the edge does not border is refused", test::test_a_face_the_edge_does_not_border_is_refused);
  if (test::failures == 0) {
    std::puts("test_chamfer_reference_piece: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
