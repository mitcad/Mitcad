// SPDX-License-Identifier: MIT
// Both rims of a plate's side face rounded together wider than half the
// plate's thickness (mitcad#5276, GitHub #1717): the reported design's four
// plates 20 x 20 x 2 (boxes on the xy plane, side0 the face at the corner's
// y), the top and the bottom rim of side0 rounded together with 1, 1.5 and
// 3, and the top rim alone with 3 for comparison. Before, 3 left the top
// rim sharp, reported as built. Now, where one rounding would be dropped,
// both pass through side0's middle line, symmetric about the plate's middle
// plane (port patch 5276), and the fillet never returns a body with a
// selected edge still sharp, whole, between its two faces: where one is, it
// fails, saying so, with the face the two roundings reach across and the
// largest radius that fits both.
//
// - Fillet1 (1): a full round, 800 - 2 r^2 (1 - pi / 4) 20 (its two
//   roundings on one cylinder: two faces or one).
// - Fillet2 (1.5): both pass through side0's middle line as at 3 (port
//   patch 5622, mitcad#5622; 786.906 before, the later rounding riding on
//   the earlier one's contact line, 0016), 784.682; neither rim left.
// - Fillet3 (3): each ball touches the top (or the bottom) and passes
//   through side0's middle line 1 from each rim, the section 2 (c (r + 1) /
//   2 - r^2 asin(c / r) / 2), c = sqrt(2 r - 1) (2.236 at 3); neither rim
//   left.
// - Fillet4 (one rim, 3): it rolls over side0 on the bottom rim (edge
//   overflow) as before, 769.365.
// - The eight rims of the top and the bottom face with 1.01, 1.9 and 2:
//   built, no rim left, the volume falling as the radius grows.
// - The check of a result: the plate with only its top rim rounded, as the
//   result of both rims, fails with the narrow face's words, the largest
//   radius that fits both (1) and the bottom rim named as left sharp; a
//   rim left sharp with no narrow face (one rim selected) and a selected
//   seam of a cylinder (E{X|X}) are never refused.

#include <cmath>
#include <cstdio>
#include <exception>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>

#include "../src/dressup_words.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props, 1e-9, true);
  return props.Mass();
}

// The volume and the faces of a result (each face's first name and its
// surface's kind), for the log.
void print_faces(const Shape& shape) {
  std::printf("  volume %.6f, %d faces:", volume_of(shape), shape.face_count());
  for (int f = 0; f < shape.face_count(); ++f) {
    const NameList& names = shape.face_names(f);
    std::printf(" %s (%d)", names.empty() ? "?" : names.front().c_str(),
                static_cast<int>(BRepAdaptor_Surface(shape.face(f)).GetType()));
  }
  std::printf("\n");
}

// A plate 20 x 20 x 2 of feature `feature` with its corner at (0, y).
ShapePtr plate(const std::string& feature, double y) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(0.0, y, 0.0);
  spec.a = 20.0;
  spec.b = 20.0;
  spec.c = 2.0;
  return primitive(spec);
}

// The section one rounding takes whose ball passes through side0 h from
// its rim (the faces at right angles).
double section(double r, double h) {
  const double c = std::sqrt(r * r - (r - h) * (r - h));
  return 0.5 * c * (r + h) - 0.5 * r * r * std::asin(c / r);
}

std::string top_rim(const std::string& f) { return "E{" + f + ":side0|" + f + ":top}"; }
std::string bottom_rim(const std::string& f) { return "E{" + f + ":bottom|" + f + ":side0}"; }

// The reported design's Fillet1 to Fillet3: both rims of side0.
void test_both_rims_of_the_side_face() {
  const struct {
    const char* feature;
    double y;
    double radius;
    double volume;
  } plates[] = {{"F1", 0.0, 1.0, 800.0 - 2.0 * section(1.0, 1.0) * 20.0},
                {"F3", 30.0, 1.5, 800.0 - 2.0 * section(1.5, 1.0) * 20.0},
                {"F5", 60.0, 3.0, 800.0 - 2.0 * section(3.0, 1.0) * 20.0}};
  for (const auto& p : plates) {
    std::printf(" %s: radius %.1f\n", p.feature, p.radius);
    const ShapePtr body = plate(p.feature, p.y);
    ShapePtr rounded;
    try {
      rounded = fillet("F9", *body, {top_rim(p.feature), bottom_rim(p.feature)}, p.radius);
    } catch (const std::exception& failure) {
      std::fprintf(stderr, "the fillet failed: %s\n", failure.what());
    }
    CHECK(rounded != nullptr);
    if (!rounded) {
      continue;
    }
    print_faces(*rounded);
    CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
    CHECK_NEAR_TOL(volume_of(*rounded), p.volume, 1e-7);
    CHECK(rounded->find_edges(top_rim(p.feature)).empty());
    CHECK(rounded->find_edges(bottom_rim(p.feature)).empty());
    // Nothing of side0 left: no plane face on its plane y = p.y.
    for (int f = 0; f < rounded->face_count(); ++f) {
      const BRepAdaptor_Surface surface(rounded->face(f));
      if (surface.GetType() != GeomAbs_Plane) {
        continue;
      }
      GProp_GProps props;
      BRepGProp::SurfaceProperties(rounded->face(f), props);
      CHECK(!(std::fabs(props.CentreOfMass().Y() - p.y) < 1e-6 && props.Mass() > 1e-9));
    }
    // The box's five other faces and the two roundings; at 1 both
    // roundings lie on one cylinder and may be one half-round face.
    if (p.radius == 1.0) {
      CHECK(rounded->face_count() == 6 || rounded->face_count() == 7);
    } else {
      CHECK(rounded->face_count() == 7);
    }
  }
  // (The volumes: 791.416, 784.682 and 772.507.)
  CHECK_NEAR_TOL(800.0 - 2.0 * section(1.0, 1.0) * 20.0, 791.415927, 1e-9);
  CHECK_NEAR_TOL(800.0 - 2.0 * section(1.5, 1.0) * 20.0, 784.682496, 1e-9);
  CHECK_NEAR_TOL(800.0 - 2.0 * section(3.0, 1.0) * 20.0, 772.506923, 1e-9);
}

// The reported design's Fillet4: the top rim alone with 3.
void test_one_rim_as_before() {
  const ShapePtr body = plate("F7", 90.0);
  ShapePtr rounded;
  try {
    rounded = fillet("F8", *body, {top_rim("F7")}, 3.0);
  } catch (const std::exception& failure) {
    std::fprintf(stderr, "the fillet failed: %s\n", failure.what());
  }
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  CHECK_NEAR_TOL(volume_of(*rounded), 769.364991, 1e-8);
  CHECK_NEAR_TOL(volume_of(*rounded), 800.0 - section(3.0, 2.0) * 20.0, 1e-8);
}

// The eight rims of the top and the bottom face.
void test_eight_rims() {
  const ShapePtr body = plate("F1", 0.0);
  std::vector<std::string> rims;
  for (const char* side : {"side0", "side1", "side2", "side3"}) {
    rims.push_back(std::string("E{F1:") + side + "|F1:top}");
    rims.push_back(std::string("E{F1:bottom|F1:") + side + "}");
  }
  double last = volume_of(*body);
  for (const double r : {1.0, 1.01, 1.9, 2.0}) {
    std::printf(" eight rims, radius %.2f\n", r);
    ShapePtr rounded;
    try {
      rounded = fillet("F2", *body, rims, r);
    } catch (const std::exception& failure) {
      std::fprintf(stderr, "the fillet failed: %s\n", failure.what());
    }
    CHECK(rounded != nullptr);
    if (!rounded) {
      continue;
    }
    CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
    const double volume = volume_of(*rounded);
    std::printf("  volume %.6f\n", volume);
    CHECK(volume < last);
    last = volume;
    for (const std::string& rim : rims) {
      CHECK(rounded->find_edges(rim).empty());
    }
  }
}

// A result with the bottom rim still sharp between side0 and the bottom,
// checked as the result of both rims with 1.5: it fails, in words, with
// the side face the two roundings reach across, the largest radius that
// fits both and the bottom rim named as left sharp.
void test_a_rim_left_sharp_fails() {
  const ShapePtr body = plate("F3", 30.0);
  const ShapePtr top_only = fillet("F9", *body, {top_rim("F3")}, 1.5);
  CHECK(!top_only->find_edges(bottom_rim("F3")).empty());
  FilletSet both;
  both.edges = {top_rim("F3"), bottom_rim("F3")};
  both.radius = 1.5;
  std::string error;
  try {
    detail::refuse_fillet_edges_left_sharp(*body, {both}, *top_only);
  } catch (const std::runtime_error& failure) {
    error = failure.what();
  }
  std::printf("  %s\n", error.c_str());
  CHECK(error.rfind("fillet failed; the roundings of two edges reach 1.5 and 1.5 mm into the face between them, "
                    "which is only 2 mm wide there: the face would vanish under them; the largest radius that "
                    "fits both is 1 mm; a selected edge would be left sharp",
                    0) == 0);
  CHECK(error.find(kPlacedTail) != std::string::npos);
  CHECK(error.find("edge " + bottom_rim("F3") + " would be left sharp") != std::string::npos);
  // The message the person reads names no edge.
  CHECK(error.substr(0, error.find(kPlacedTail)).find("E{") == std::string::npos);

  // Every selected edge rounded: nothing to refuse.
  bool refused = false;
  try {
    FilletSet top;
    top.edges = {top_rim("F3")};
    top.radius = 1.5;
    detail::refuse_fillet_edges_left_sharp(*body, {top}, *top_only);
  } catch (const std::runtime_error&) {
    refused = true;
  }
  CHECK(!refused);

  // No narrow face (one rim, the body itself as its result): not refused;
  // only a face two roundings reach across is the check's case (a
  // rounding that runs out on its own, a thread's crest cut by its run-out,
  // leaves the rest of its edge sharp as the geometry gives it).
  refused = false;
  try {
    FilletSet top;
    top.edges = {top_rim("F3")};
    top.radius = 0.5;
    detail::refuse_fillet_edges_left_sharp(*body, {top}, *body);
  } catch (const std::runtime_error& failure) {
    std::printf("  refused: %s\n", failure.what());
    refused = true;
  }
  CHECK(!refused);
}

// A seam selected (an edge whose two sides are one face, E{X|X}): nothing
// to round, never refused, though the result still has it whole (the body
// itself as its result).
void test_a_seam_is_never_refused() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = 5.0; // radius
  spec.c = 10.0; // height
  const ShapePtr cylinder = primitive(spec);
  std::string seam;
  for (int e = 0; e < cylinder->edge_count(); ++e) {
    if (BRepAdaptor_Curve(cylinder->edge(e)).GetType() == GeomAbs_Line) {
      seam = cylinder->edge_name(e);
    }
  }
  std::printf("  seam %s\n", seam.c_str());
  CHECK(!seam.empty());
  bool refused = false;
  try {
    FilletSet set;
    set.edges = {seam};
    set.radius = 1.0;
    detail::refuse_fillet_edges_left_sharp(*cylinder, {set}, *cylinder);
  } catch (const std::runtime_error& failure) {
    std::printf("  refused: %s\n", failure.what());
    refused = true;
  }
  CHECK(!refused);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_plate_rims) {
  test::guarded("both rims of the side face", test::test_both_rims_of_the_side_face);
  test::guarded("one rim as before", test::test_one_rim_as_before);
  test::guarded("eight rims", test::test_eight_rims);
  test::guarded("a rim left sharp fails", test::test_a_rim_left_sharp_fails);
  test::guarded("a seam is never refused", test::test_a_seam_is_never_refused);
  if (test::failures == 0) {
    std::puts("test_fillet_plate_rims: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
