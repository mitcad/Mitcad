// SPDX-License-Identifier: MIT
// Shell of a block whose top edges are rounded, with a square notch cut
// across one rounded edge, its back wall inside the rounding's reach, the
// top removed (mitcad#4166, seven of the stress corpus's Shell items).
//
// A block 60 x 40 x 25, its top edges rounded 4, a notch 4.8 x 4.8, 12.5
// deep centred on the top's edge at y 20 (its back wall at y 17.6, within
// the rounding, y 16 to 20), shelled 2 inside with the top removed (Tangent
// Chain off). The rounding meets the top tangentially all round, so the wall
// ends in strips along the normal from the top's edges (port patch 2462);
// the offsets of the notch's back wall and sides cross the top inside its
// outline, so the top ends them over the notch (port patch 4166). Before,
// the geometry kernel's wall came out invalid. Now: one valid solid, the
// exact volume (the body's less the cavity: the rounded block's cavity, the
// box 56 x 36 x 21 from 2 up with its top edges rounded 2 and the slab
// 52 x 32 x 2 over it, less its part past the notch's offsets, x -4.4 to
// 4.4, y over 15.6, z over 10.5), the wall over the notch reaching the
// top's plane, the cavity open beside it.

#include <array>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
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

// What mitred roundings of radius r take along the top edges of a box whose
// top is a x b (the corner's section r^2 (1 - pi/4) along the perimeter
// through its centroid).
double rounded_away(double a, double b, double r) {
  const double kPi = std::acos(-1.0);
  const double centroid = r * (10.0 - 3.0 * kPi) / (12.0 - 3.0 * kPi);
  return r * r * (1.0 - 0.25 * kPi) * (2.0 * (a + b) - 8.0 * centroid);
}

void test_rounded_top_notched_across_an_edge() {
  const double kPi = std::acos(-1.0);
  const ShapePtr block = box("F1", gp_Pnt(-30.0, -20.0, 0.0), 60.0, 40.0, 25.0);
  CHECK(block != nullptr);
  if (!block) {
    return;
  }
  const std::vector<std::string> top_edges = edges_of_face(*block, "F1:top");
  CHECK(top_edges.size() == 4);
  const ShapePtr rounded = fillet("F2", *block, top_edges, 4.0);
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
  const std::string top = face_at_height(*body, 25.0, 1000.0);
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
  // The body: the block less the roundings and the notch (its part below
  // the rounding and the part of the rounding's quarter disc past the back
  // wall, 1.6 from its axis).
  const double quarter_past = 4.0 * kPi - (0.8 * std::sqrt(16.0 - 1.6 * 1.6) + 8.0 * std::asin(0.4));
  const double body_volume = 60.0 * 40.0 * 25.0 - rounded_away(60.0, 40.0, 4.0) - 4.8 * (2.4 * 8.5 + quarter_past);
  CHECK(std::abs(volume_of(body->occt()) - body_volume) <= 1e-6 * body_volume);
  // The cavity past the notch's offsets: from y 15.6 to 16 up to the top,
  // from 16 to 18 up to the inner rounding's axis (z 21) and its quarter
  // disc of radius 2.
  const double past_the_notch = 8.8 * (0.4 * 14.5 + 2.0 * 10.5 + kPi);
  const double cavity = 56.0 * 36.0 * 21.0 - rounded_away(56.0, 36.0, 2.0) + 52.0 * 32.0 * 2.0 - past_the_notch;
  const double expected = body_volume - cavity;
  const double volume = volume_of(wall);
  std::printf("rounded top notched across an edge: %.4f mm3 (exact %.4f)\n", volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
  // Hollow, open at the top; the wall over the notch up to the top's plane,
  // the cavity just before it; the wall under the rounding beside the notch
  // and the cavity under the removed top beside it; the notch open.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 10.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 24.9)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 15.8, 24.9)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 15.4, 24.9)));
  CHECK(in_solid(wall, gp_Pnt(10.0, 16.5, 24.0)));
  CHECK(!in_solid(wall, gp_Pnt(10.0, 15.5, 24.5)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 19.0, 20.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 19.0, 11.5)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_rounded_top_notch) {
  test::guarded("test_rounded_top_notched_across_an_edge", test::test_rounded_top_notched_across_an_edge);
  if (test::failures == 0) {
    std::puts("test_shell_rounded_top_notch: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
