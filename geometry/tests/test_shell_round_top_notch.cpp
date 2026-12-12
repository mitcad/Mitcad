// SPDX-License-Identifier: MIT
// Shell of a cylinder whose top edge is rounded, with a square notch cut
// across the rounded edge, its back wall inside the rounding's reach, the
// top removed (mitcad#4372, follow-up of mitcad#4166; the stress corpus's
// Shell items of that kind on a cylinder).
//
// A cylinder of radius 20, 25 tall, its top edge rounded 4 (the flat top a
// disc of radius 16), a notch 4.8 x 4.8, 12.5 deep across the rounded edge
// at y 20 (its back wall at y 17.6), shelled 2 inside with the top removed
// (Tangent Chain off). The back wall's offset (y 15.6) crosses the round top
// only between x -3.55 and 3.55, inside the offsets of the notch's sides
// (x +-4.4), which pass outside the top (port patch 4372). Before, the
// geometry kernel's wall came out invalid (two shells). Now: one valid
// solid of the body's volume less the cavity's (a cylinder of radius 18
// from 2 up, its top edge rounded 2 at 23, the disc of radius 16 up to the
// top, less the notch grown by the wall: x -4.4 to 4.4, y over 15.6, z over
// 10.5), the wall over the notch reaching the top's plane.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int solids_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

ShapePtr cylinder(const std::string& feature, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

ShapePtr box(const std::string& feature, const gp_Pnt& corner, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  spec.frame.origin = corner;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

// The names of the edges of the body's face named `face`.
std::vector<std::string> edges_of_face(const Shape& body, const std::string& face) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    for (const int f : body.edge_faces(e)) {
      if (f < 0) {
        continue;
      }
      bool named = false;
      for (const std::string& name : body.face_names(f)) {
        named = named || name == face;
      }
      if (named) {
        names.push_back(body.edge_name(e));
        break;
      }
    }
  }
  return names;
}

// The name of the body's flat face whose middle lies at height z, at least
// `area` large.
std::string face_at_height(const Shape& body, double z, double area) {
  for (int f = 0; f < body.face_count(); ++f) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(f), props);
    if (std::abs(props.CentreOfMass().Z() - z) < 1e-6 && props.Mass() >= area && !body.face_names(f).empty()) {
      return body.face_names(f).front();
    }
  }
  return std::string();
}

// The cavity: a cylinder of radius 18 from z 2 to 23, its top edge rounded
// 2, the disc of radius 16 from 23 to 25, less the notch grown by the wall.
TopoDS_Shape cavity() {
  const TopoDS_Shape inner = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 2.0), gp::DZ()), 18.0, 21.0).Shape();
  BRepFilletAPI_MakeFillet fillet(inner);
  for (TopExp_Explorer it(inner, TopAbs_EDGE); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::LinearProperties(it.Current(), props);
    if (std::abs(props.CentreOfMass().Z() - 23.0) < 1e-6) {
      fillet.Add(2.0, TopoDS::Edge(it.Current()));
    }
  }
  fillet.Build();
  CHECK(fillet.IsDone());
  if (!fillet.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape disc = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 23.0), gp::DZ()), 16.0, 2.0).Shape();
  BRepAlgoAPI_Fuse fuse(fillet.Shape(), disc);
  CHECK(fuse.IsDone());
  BRepAlgoAPI_Cut cut(fuse.Shape(), BRepPrimAPI_MakeBox(gp_Pnt(-4.4, 15.6, 10.5), 8.8, 30.0, 30.0).Shape());
  CHECK(cut.IsDone());
  return cut.Shape();
}

void test_round_top_notched_across_its_edge() {
  const ShapePtr body0 = cylinder("F1", 20.0, 25.0);
  CHECK(body0 != nullptr);
  if (!body0) {
    return;
  }
  const std::vector<std::string> top_edges = edges_of_face(*body0, "F1:top");
  CHECK(!top_edges.empty());
  const ShapePtr rounded = fillet("F2", *body0, top_edges, 4.0);
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  const ShapePtr notch = box("F3", gp_Pnt(-2.4, 17.6, 12.5), 4.8, 4.8, 12.5);
  const BooleanResult cut = boolean(BooleanOp::Cut, {rounded.get()}, *notch);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = cut.pieces.front().shape;
  const std::string top = face_at_height(*body, 25.0, 500.0);
  CHECK(!top.empty());
  ShellSpec spec;
  spec.faces = {top};
  spec.inside = 2.0;
  spec.tangent_chain = false;
  ShapePtr result;
  try {
    result = shell("F4", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  const TopoDS_Shape hollow = cavity();
  if (hollow.IsNull()) {
    return;
  }
  const double expected = volume_of(body->occt()) - volume_of(hollow);
  const double volume = volume_of(wall);
  std::printf("round top notched across its edge: %.4f mm3 (expected %.4f)\n", volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
  // Hollow, open at the top; the wall over the notch up to the top's plane,
  // the cavity just before it; the wall under the rounding beside the notch
  // and the open top beside it; the notch open, the wall below it.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 10.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 24.9)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 15.8, 24.9)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 15.4, 24.9)));
  CHECK(in_solid(wall, gp_Pnt(10.0, 13.5, 24.0)));
  CHECK(!in_solid(wall, gp_Pnt(10.0, 11.5, 24.5)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 19.0, 20.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 19.0, 11.5)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_round_top_notch) {
  test::guarded("test_round_top_notched_across_its_edge", test::test_round_top_notched_across_its_edge);
  if (test::failures == 0) {
    std::puts("test_shell_round_top_notch: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
