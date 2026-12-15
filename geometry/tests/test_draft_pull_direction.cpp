// SPDX-License-Identifier: MIT
// Drafts with a pull direction of their own (mitcad#4619): the pull
// direction is given apart from the fixed plane (an axis, an edge or a plane
// picked for it), and the faces still turn about the plane or their fixed
// edges.
//
// - A 10 mm cube's side drafted 5 degrees about the plane z = 0: pulled
//   along +Z it narrows towards the top (the plane's own normal, as
//   before), pulled along -Z given apart from the plane it widens, and a
//   pull along +Z with the bottom face as the plane is not turned into the
//   material again (the face's own pull would be).
// - A draft on both sides of a plane is refused in words when the pull
//   direction lies in the plane: its sides could not be told apart.
// - The reported case: a half-tube (radii 17 and 20, 100 long along Z,
//   open towards +Y) with a slab in its bottom (the inner disk's part
//   below y = -10, from z = 0 to 80). The slab's end face at z = 80, bounded
//   by a straight edge at its top and an arc along the tube's inner wall,
//   is drafted 5 degrees about that straight edge, pulled along +Y: there
//   is no plane square to that direction on the body to pick, and the arc
//   cannot be a hinge. The face turns about its edge (its normal 5 degrees
//   off square to +Y) and the slab changes by the wedge between the two
//   positions of the face.

#include <array>
#include <cmath>
#include <cstdio>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

const double kAngle = 5.0 * kPi / 180.0;

double volume_of(const Shape& shape) { return mass_properties(shape).volume; }

int solid_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

ShapePtr box(const std::string& feature, double x, double y, double z, double length, double width, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(x, y, z);
  spec.kind = PrimitiveKind::Box;
  spec.a = length;
  spec.b = width;
  spec.c = height;
  return primitive(spec);
}

ShapePtr cylinder(const std::string& feature, double z, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(0, 0, z);
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

ShapePtr one_piece(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  CHECK(result.pieces.size() == 1);
  if (result.pieces.size() != 1) {
    throw std::runtime_error("the boolean did not give one piece");
  }
  return result.pieces.front().shape;
}

// The cube's side at x = 10 drafted about the plane z = 0 (or `plane`),
// pulled along `pull` where given.
ShapePtr drafted_cube_side(const ShapePtr& cube, std::optional<std::array<double, 3>> pull,
                           std::optional<Tool> plane = std::nullopt) {
  DraftSpec spec;
  spec.faces = {"F1:side1"};
  spec.plane = plane ? *plane : Tool::of_plane(gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  spec.angle = kAngle;
  spec.pull = pull;
  return draft("F9", *cube, spec);
}

void test_pull_apart_from_the_plane() {
  const ShapePtr cube = box("F1", 0, 0, 0, 10, 10, 10);
  const double wedge = 0.5 * 10.0 * 10.0 * std::tan(kAngle) * 10.0;
  // The plane's normal, as before.
  const ShapePtr plain = drafted_cube_side(cube, std::nullopt);
  CHECK(BRepCheck_Analyzer(plain->occt()).IsValid());
  CHECK_NEAR_TOL(volume_of(*plain), 1000.0 - wedge, 1e-6);
  // Pulled the other way, given apart from the plane: it widens upwards.
  const ShapePtr against = drafted_cube_side(cube, std::array<double, 3>{0, 0, -1});
  CHECK(BRepCheck_Analyzer(against->occt()).IsValid());
  CHECK_NEAR_TOL(volume_of(*against), 1000.0 + wedge, 1e-6);
  // A face as the plane: the pull given is used as it is.
  const ShapePtr about_bottom =
      drafted_cube_side(cube, std::array<double, 3>{0, 0, 1}, Tool::of_face(cube, "F1:bottom"));
  CHECK(BRepCheck_Analyzer(about_bottom->occt()).IsValid());
  CHECK_NEAR_TOL(volume_of(*about_bottom), 1000.0 - wedge, 1e-6);
}

void test_two_sides_need_a_pull_across_the_plane() {
  const ShapePtr cube = box("F1", 0, 0, 0, 10, 10, 10);
  DraftSpec spec;
  spec.faces = {"F1:side1"};
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0, 0, 5), gp_Dir(0, 0, 1)));
  spec.angle = kAngle;
  spec.angle2 = kAngle;
  spec.pull = std::array<double, 3>{0, 1, 0};
  bool refused = false;
  try {
    draft("F9", *cube, spec);
  } catch (const std::invalid_argument& error) {
    refused = std::string(error.what()).find("crosses the plane") != std::string::npos;
    if (!refused) {
      std::printf("  refused otherwise: %s\n", error.what());
    }
  }
  CHECK(refused);
}

// The name of the straight edge of the body's face `face`.
std::string straight_edge_of(const Shape& body, const std::string& face) {
  const std::vector<int> faces = body.find_faces(face);
  CHECK(faces.size() == 1);
  if (faces.empty()) {
    throw std::runtime_error("no face " + face);
  }
  for (TopExp_Explorer it(body.face(faces.front()), TopAbs_EDGE); it.More(); it.Next()) {
    if (BRepAdaptor_Curve(TopoDS::Edge(it.Current())).GetType() == GeomAbs_Line) {
      if (const std::optional<std::string> name = body.name_of_edge(it.Current())) {
        return *name;
      }
    }
  }
  throw std::runtime_error("face " + face + " has no straight edge");
}

// Simpson's rule over [a, b] in n (even) steps.
template <class F>
double integral(F f, double a, double b, int n) {
  const double h = (b - a) / n;
  double sum = f(a) + f(b);
  for (int i = 1; i < n; ++i) {
    sum += f(a + i * h) * (i % 2 == 1 ? 4.0 : 2.0);
  }
  return sum * h / 3.0;
}

void test_half_tube_end_face_about_its_straight_edge() {
  // The half-tube open towards +Y.
  const ShapePtr tube = one_piece(BooleanOp::Cut, *cylinder("F1", 0, 20, 100), *cylinder("F2", -1, 17, 102));
  const ShapePtr half = one_piece(BooleanOp::Cut, *tube, *box("F5", -25, 0, -1, 50, 25, 102));
  // The slab in its bottom: the inner disk below y = -10, 80 long.
  const ShapePtr slab = one_piece(BooleanOp::Intersect, *cylinder("F3", 0, 17, 80), *box("F4", -20, -20, -1, 40, 10, 82));
  const ShapePtr body = one_piece(BooleanOp::Join, *half, *slab);
  CHECK(solid_count(*body) == 1);
  const std::string edge = straight_edge_of(*body, "F3:top");

  DraftSpec spec;
  spec.faces = {"F3:top"};
  spec.fixed_edges = {edge};
  // No plane on the body is square to the pull: the model gives the plane
  // square to the pull direction, which then gives only that.
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0)));
  spec.pull = std::array<double, 3>{0, 1, 0};
  spec.angle = kAngle;
  ShapePtr result;
  try {
    result = draft("F9", *body, spec);
  } catch (const std::exception& error) {
    std::printf("  the half-tube's end face was refused: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solid_count(*result) == 1);
  // The face keeps its name and turned about its edge: its normal is 5
  // degrees off square to the pull direction.
  const std::vector<int> faces = result->find_faces("F3:top");
  CHECK(faces.size() == 1);
  if (!faces.empty()) {
    const BRepAdaptor_Surface surface(result->face(faces.front()));
    CHECK(surface.GetType() == GeomAbs_Plane);
    if (surface.GetType() == GeomAbs_Plane) {
      CHECK_NEAR_TOL(std::abs(surface.Plane().Axis().Direction().Y()), std::sin(kAngle), 1e-6);
    }
  }
  // The slab changes by the wedge between the face's two positions: at
  // depth t below the edge the face moved t tan(5 deg) along Z, over the
  // inner disk's width there.
  const double wedge = std::tan(kAngle) * integral(
                                              [](double t) {
                                                const double y = -10.0 - t;
                                                const double square = 17.0 * 17.0 - y * y;
                                                return t * 2.0 * std::sqrt(square > 0.0 ? square : 0.0);
                                              },
                                              0.0, 7.0, 20000);
  CHECK_NEAR_TOL(std::abs(volume_of(*result) - volume_of(*body)), wedge, 1e-2);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_pull_direction) {
  test::guarded("pull apart from the plane", test::test_pull_apart_from_the_plane);
  test::guarded("two sides need a pull across the plane", test::test_two_sides_need_a_pull_across_the_plane);
  test::guarded("half-tube end face about its straight edge", test::test_half_tube_end_face_about_its_straight_edge);
  if (test::failures == 0) {
    std::puts("test_draft_pull_direction: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
