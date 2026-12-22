// SPDX-License-Identifier: MIT
// Roundings wider than a narrow face, with corners (mitcad#5622, GitHub
// #1768): the reported design's plates 40 x 20 x 2 (side0 the face at the
// corner's y, side1 at x 40, side2 at y 20, side3 at x 0; the 40 mm sides
// side0 and side2), each with one fillet of radius 2.
//
// - Fillet1, the top and bottom rim of side1: the two meet on side1's
//   middle line (port patches 5276 and 5622), 20.147 mm3 taken.
// - Fillet2 (side1's rims and the upright edge side0/side1), Fillet3
//   (side1's rims and both its upright edges), Fillet4 (the rims of side0
//   and side1), Fillet7 (the eight rims of the top and the bottom): the
//   corner rule, each rounding built against the original faces and the
//   results intersected; valid, tolerances small, the bounding box the
//   plate's, every face meshed, the same in either order of the edges.
// - Fillet5 (Fillet4's and the upright edge between them), Fillet6
//   (Fillet4's and three upright edges) and Fillet8 (all twelve): every edge
//   at a corner rounded (mitcad#5637): the pointed section swept round the
//   rounded corner, torus patches of major radius 2 - sqrt(3) meeting in a
//   circle on the middle plane; Fillet6's other two corners by the corner
//   rule. Valid, tolerances small, the bounding box the plate's, every face
//   meshed, the same in either order, the volume that of the plate's
//   horizontal sections (pointed_volume).
// - Fillet8's twelve edges dragged from 0.9 to 3: ordinary roundings up to
//   1, the swept pointed section above, the volume exact and falling.
// - The same selections with 0.9: ordinary roundings, as before.
// - Fillet1's selection dragged from 0.9 to 3: the section on side1's
//   middle line, its volume exact and continuous; with the older section
//   (ContactLineRidesScope, the `.f3d` import's) 0016's ride at 1.5.
// - The check after the kernel (detail::refuse_unclean_fillet_result):
//   where two roundings reach across a face too narrow for them, a result
//   whose vertex tolerance grew by more than a fifth of the fillet's size
//   fails in the narrow face's words, less passes, and under the
//   contact-line ride it passes; elsewhere a result left
//   open fails, that it cannot be built cleanly, while a grown tolerance
//   (the kernel's own) and a clean result pass.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shell.hxx>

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

// The largest tolerance of the shape's vertices and edges.
double largest_tolerance(const Shape& shape) {
  double largest = 0.0;
  for (TopExp_Explorer x(shape.occt(), TopAbs_VERTEX); x.More(); x.Next()) {
    largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Vertex(x.Current())));
  }
  for (TopExp_Explorer x(shape.occt(), TopAbs_EDGE); x.More(); x.Next()) {
    largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Edge(x.Current())));
  }
  return largest;
}

// Whether the shape's bounding box (tolerances left out) lies within the
// plate x 0..40, y 0..20, z 0..2 and reaches its corners.
bool box_is_the_plates(const Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape.occt(), box, false, false);
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  std::printf("  box %.6f %.6f %.6f  %.6f %.6f %.6f\n", x0, y0, z0, x1, y1, z1);
  const double tolerance = 1e-5;
  return std::abs(x0) < tolerance && std::abs(y0) < tolerance && std::abs(z0) < tolerance &&
         std::abs(x1 - 40.0) < tolerance && std::abs(y1 - 20.0) < tolerance && std::abs(z1 - 2.0) < tolerance;
}

// Whether every face of the shape gets a mesh (a shaded face).
bool every_face_meshed(const Shape& shape) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape.occt(), true, false).Shape();
  BRepMesh_IncrementalMesh mesh(copy, 0.05);
  bool all = true;
  for (TopExp_Explorer x(copy, TopAbs_FACE); x.More(); x.Next()) {
    TopLoc_Location location;
    const Handle(Poly_Triangulation) triangles = BRep_Tool::Triangulation(TopoDS::Face(x.Current()), location);
    all = all && !triangles.IsNull() && triangles->NbTriangles() > 0;
  }
  return all;
}

// The plate 40 x 20 x 2 of feature F1 at the origin.
ShapePtr plate() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.a = 40.0;
  spec.b = 20.0;
  spec.c = 2.0;
  return primitive(spec);
}

// The plate's edges: the rims of a side (top and bottom) and the upright
// edges between two sides.
std::string top_rim(int side) { return "E{F1:side" + std::to_string(side) + "|F1:top}"; }
std::string bottom_rim(int side) { return "E{F1:bottom|F1:side" + std::to_string(side) + "}"; }
std::string upright(int a, int b) {
  return "E{F1:side" + std::to_string(a) + "|F1:side" + std::to_string(b) + "}";
}

// The reported design's eight selections.
std::vector<std::string> selection(int fillet) {
  const std::vector<std::string> side1 = {top_rim(1), bottom_rim(1)};
  const std::vector<std::string> sides01 = {top_rim(0), bottom_rim(0), top_rim(1), bottom_rim(1)};
  std::vector<std::string> edges;
  switch (fillet) {
  case 1:
    return side1;
  case 2:
    edges = side1;
    edges.push_back(upright(0, 1));
    return edges;
  case 3:
    edges = side1;
    edges.push_back(upright(0, 1));
    edges.push_back(upright(1, 2));
    return edges;
  case 4:
    return sides01;
  case 5:
    edges = sides01;
    edges.push_back(upright(0, 1));
    return edges;
  case 6:
    edges = sides01;
    edges.push_back(upright(0, 3));
    edges.push_back(upright(0, 1));
    edges.push_back(upright(1, 2));
    return edges;
  case 7:
    for (int side = 0; side < 4; ++side) {
      edges.push_back(top_rim(side));
      edges.push_back(bottom_rim(side));
    }
    return edges;
  default:
    for (int side = 0; side < 4; ++side) {
      edges.push_back(top_rim(side));
      edges.push_back(bottom_rim(side));
    }
    edges.push_back(upright(0, 1));
    edges.push_back(upright(1, 2));
    edges.push_back(upright(2, 3));
    edges.push_back(upright(0, 3));
    return edges;
  }
}

// The fillet of the edges with r; null with the error in `error` where it
// fails.
ShapePtr rounded(const Shape& body, const std::vector<std::string>& edges, double r, std::string* error = nullptr) {
  try {
    return fillet("F2", body, edges, r);
  } catch (const std::exception& failure) {
    std::printf("  failed: %s\n", failure.what());
    if (error != nullptr) {
      *error = failure.what();
    }
  }
  return nullptr;
}

// The volume a rounding's section takes from the plate along 20 mm where
// its ball passes through side1's middle line (r >= 1), or two ordinary
// roundings take (r < 1), for both rims.
double taken(double r) {
  if (r < 1.0) {
    return 2.0 * 20.0 * r * r * (1.0 - kPi / 4.0);
  }
  const double c = std::sqrt(2.0 * r - 1.0);
  return 2.0 * 20.0 * (0.5 * c * (r + 1.0) - 0.5 * r * r * std::asin(c / r));
}

// The plate's horizontal section at height z, where the roundings of
// radius r swept along its rims reach w in from its sides (mitcad#5637):
// the area of the section with those rims inset by w, of the fillet's
// selection (5: side0 and side1 inset, the corner between them rounded with
// r - w; 6: the same, the corners at side3 and side2 cut by the upright
// roundings of r; 8: every side inset, every corner rounded with r - w).
double section_area(int fillet, double w, double r) {
  const double m = r - w;
  // The piece a corner rounding of r about (r, r) cuts from the section's
  // corner at (0, w).
  const double cut = r * m - (0.5 * m * std::sqrt(std::max(r * r - m * m, 0.0)) + 0.5 * r * r * std::asin(m / r));
  switch (fillet) {
  case 4:
    return (40.0 - w) * (20.0 - w);
  case 5:
    return (40.0 - w) * (20.0 - w) - (1.0 - kPi / 4.0) * m * m;
  case 6:
    return (40.0 - w) * (20.0 - w) - (1.0 - kPi / 4.0) * m * m - 2.0 * cut;
  case 7:
    return (40.0 - 2.0 * w) * (20.0 - 2.0 * w);
  default:
    return (40.0 - 2.0 * w) * (20.0 - 2.0 * w) - (4.0 - kPi) * m * m;
  }
}

// The volume of the plate 2 thick with the selection's rims rounded with
// r > 1, their sections pointed on the middle plane (the ball of r tangent
// to the top d = sqrt(2r - 1) in from the side, its centre r below it):
// twice the integral of the sections over the top half, the height
// z = 2 - r + r sin(a), w = d - r cos(a), by Simpson's rule in a.
double pointed_volume(int fillet, double r) {
  const double d = std::sqrt(2.0 * r - 1.0);
  const double a0 = std::asin((r - 1.0) / r);
  const int n = 4000;
  const double h = (kPi / 2.0 - a0) / n;
  double sum = 0.0;
  for (int i = 0; i <= n; ++i) {
    const double a = a0 + i * h;
    const double f = section_area(fillet, d - r * std::cos(a), r) * r * std::cos(a);
    sum += f * (i == 0 || i == n ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0));
  }
  return 2.0 * sum * h / 3.0;
}

// The volume of the plate with all twelve edges rounded with r <= 1: the
// box shrunk by r on every side grown by a ball of r.
double rounded_box_volume(double r) {
  const double a = 40.0 - 2.0 * r;
  const double b = 20.0 - 2.0 * r;
  const double c = 2.0 - 2.0 * r;
  return a * b * c + 2.0 * r * (a * b + b * c + c * a) + kPi * r * r * (a + b + c) + 4.0 / 3.0 * kPi * r * r * r;
}

// The words a person reads of an error (before its places' line) and the
// line itself.
std::string words_of(const std::string& error) { return error.substr(0, error.find(kPlacedTail)); }
std::string places_of(const std::string& error) {
  const std::size_t at = error.find(kPlacedTail);
  return at == std::string::npos ? std::string() : error.substr(at);
}

void test_reported_plates_at_2() {
  const ShapePtr body = plate();
  // The corner rule's bodies (the OCCT lab's case
  // 5622-plates-corners-intersected: each group rounded on the plate apart,
  // the results intersected), and those where every edge at a corner is
  // rounded (mitcad#5637: the pointed section swept round the corner).
  const struct {
    int fillet;
    double volume;
  } built[] = {{1, 1600.0 - taken(2.0)}, {2, 1579.0651},           {3, 1578.2775},
               {4, 1540.3812},           {5, pointed_volume(5, 2.0)}, {6, pointed_volume(6, 2.0)},
               {7, 1482.4083},           {8, pointed_volume(8, 2.0)}};
  for (const auto& b : built) {
    std::printf(" Fillet%d\n", b.fillet);
    std::vector<std::string> edges = selection(b.fillet);
    const ShapePtr made = rounded(*body, edges, 2.0);
    CHECK(made != nullptr);
    if (!made) {
      continue;
    }
    const double volume = volume_of(*made);
    std::printf("  volume %.6f, largest tolerance %.3g\n", volume, largest_tolerance(*made));
    CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
    CHECK_NEAR_TOL(volume, b.volume, 1e-6);
    CHECK(largest_tolerance(*made) < 1e-4);
    CHECK(box_is_the_plates(*made));
    CHECK(every_face_meshed(*made));
    // No selected edge left.
    for (const std::string& edge : edges) {
      CHECK(made->find_edges(edge).empty());
    }
    // The same in the other order of the edges.
    std::reverse(edges.begin(), edges.end());
    const ShapePtr back = rounded(*body, edges, 2.0);
    CHECK(back != nullptr);
    if (back) {
      CHECK_NEAR_TOL(volume_of(*back), volume, 1e-9);
    }
  }
  // Fillet1: 20.147 mm3 taken, each rounding touching the top or the
  // bottom sqrt(3) from the edge.
  CHECK_NEAR_TOL(taken(2.0), 20.147244, 1e-6);
  // The sections' volumes against the lab's (Fillet4, Fillet7) and as
  // worked out (Fillet5, Fillet6, Fillet8).
  CHECK_NEAR_TOL(pointed_volume(4, 2.0), 1540.381205, 1e-6);
  CHECK_NEAR_TOL(pointed_volume(7, 2.0), 1482.408288, 1e-6);
  CHECK_NEAR_TOL(pointed_volume(5, 2.0), 1539.352514, 1e-6);
  CHECK_NEAR_TOL(pointed_volume(6, 2.0), 1537.777427, 1e-6);
  CHECK_NEAR_TOL(pointed_volume(8, 2.0), 1478.293521, 1e-6);
  // At 1 the swept section is the ordinary rounding's.
  CHECK_NEAR_TOL(pointed_volume(8, 1.0 + 1e-9), rounded_box_volume(1.0), 1e-5);
}

// Fillet8's twelve edges dragged from 0.9 to 3 (mitcad#5637): ordinary
// roundings with sphere corners up to 1, above it the pointed section swept
// round the corners; the volume exact at each radius and falling, the body
// clean, within the plate and meshed, the same in either order.
void test_all_twelve_dragged() {
  const ShapePtr body = plate();
  double last = 1600.0;
  for (const double r : {0.9, 0.99, 1.2, 1.5, 2.0, 2.5, 3.0}) {
    const double expected = r <= 1.0 ? rounded_box_volume(r) : pointed_volume(8, r);
    std::printf(" radius %.2f: expected %.6f\n", r, expected);
    std::vector<std::string> edges = selection(8);
    const ShapePtr made = rounded(*body, edges, r);
    CHECK(made != nullptr);
    if (!made) {
      continue;
    }
    const double volume = volume_of(*made);
    std::printf("  volume %.6f, largest tolerance %.3g\n", volume, largest_tolerance(*made));
    CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
    CHECK_NEAR_TOL(volume, expected, 1e-6);
    CHECK(volume < last);
    CHECK(largest_tolerance(*made) < 1e-4);
    CHECK(box_is_the_plates(*made));
    CHECK(every_face_meshed(*made));
    std::reverse(edges.begin(), edges.end());
    const ShapePtr back = rounded(*body, edges, r);
    CHECK(back != nullptr);
    if (back) {
      CHECK_NEAR_TOL(volume_of(*back), volume, 1e-9);
    }
    last = volume;
  }
}

// The same selections with 0.9: ordinary roundings (the OCCT lab's case
// 5622-plates-middle-line-by-default).
void test_reported_plates_at_0_9() {
  const ShapePtr body = plate();
  const double volumes[] = {1593.0469, 1592.8390, 1592.6311, 1579.2805, 1579.0371, 1578.6214, 1558.8405, 1557.8671};
  for (int fillet = 1; fillet <= 8; ++fillet) {
    std::printf(" Fillet%d with 0.9\n", fillet);
    const ShapePtr made = rounded(*body, selection(fillet), 0.9);
    CHECK(made != nullptr);
    if (!made) {
      continue;
    }
    CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
    CHECK_NEAR_TOL(volume_of(*made), volumes[fillet - 1], 1e-6);
    CHECK(box_is_the_plates(*made));
  }
}

// Fillet1's selection dragged from 0.9 to 3: the volume exact on the
// middle line, falling, the same in either order; with the older section
// at 1.5, 0016's ride (1586.906283).
void test_drag_from_0_9_to_3() {
  const ShapePtr body = plate();
  double last = 1600.0;
  for (const double r : {0.9, 1.0, 1.2, 1.5, 1.99, 2.0, 2.5, 3.0}) {
    for (const bool top_first : {true, false}) {
      std::printf(" radius %.2f, %s first\n", r, top_first ? "top" : "bottom");
      const std::vector<std::string> edges =
          top_first ? std::vector<std::string>{top_rim(1), bottom_rim(1)}
                    : std::vector<std::string>{bottom_rim(1), top_rim(1)};
      const ShapePtr made = rounded(*body, edges, r);
      CHECK(made != nullptr);
      if (!made) {
        continue;
      }
      const double volume = volume_of(*made);
      CHECK_NEAR_TOL(volume, 1600.0 - taken(r), 1e-7);
      CHECK(volume < last);
    }
    last = 1600.0 - taken(r);
  }
  CHECK_NEAR_TOL(1600.0 - taken(1.5), 1584.682496, 1e-9);
  {
    const ContactLineRidesScope rides;
    const ShapePtr made = rounded(*body, {top_rim(1), bottom_rim(1)}, 1.5);
    CHECK(made != nullptr);
    if (made) {
      CHECK_NEAR_TOL(volume_of(*made), 1586.906283, 1e-7);
    }
  }
}

// A copy of the shape (no names) with the tolerance of its vertex nearest
// p set to `tolerance`.
ShapePtr with_vertex_tolerance(const Shape& shape, const gp_Pnt& p, double tolerance) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape.occt(), true, false).Shape();
  TopoDS_Vertex nearest;
  double distance = 1e100;
  for (TopExp_Explorer x(copy, TopAbs_VERTEX); x.More(); x.Next()) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(x.Current());
    const double d = BRep_Tool::Pnt(vertex).Distance(p);
    if (d < distance) {
      distance = d;
      nearest = vertex;
    }
  }
  BRep_Builder().UpdateVertex(nearest, tolerance);
  return std::make_shared<Shape>(copy);
}

// A copy of the shape's faces but its first, as one open shell (no solid).
ShapePtr without_a_face(const Shape& shape) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape.occt(), true, false).Shape();
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  bool first = true;
  for (TopExp_Explorer x(copy, TopAbs_FACE); x.More(); x.Next()) {
    if (!first) {
      builder.Add(shell, x.Current());
    }
    first = false;
  }
  return std::make_shared<Shape>(shell);
}

void test_an_unclean_result_fails_in_words() {
  const ShapePtr body = plate();
  FilletSet rims;
  rims.edges = {top_rim(1), bottom_rim(1)};
  rims.radius = 2.0;
  // A narrow face: its words, the largest radius that fits.
  {
    std::string error;
    try {
      detail::refuse_unclean_fillet_result(*body, {rims}, *with_vertex_tolerance(*body, gp_Pnt(40, 0, 2), 0.5));
    } catch (const std::runtime_error& failure) {
      error = failure.what();
    }
    std::printf("  refused: %s\n", error.c_str());
    const std::string words = words_of(error);
    CHECK(words.find("fillet failed") != std::string::npos);
    CHECK(words.find("the largest radius that fits both is 1 mm") != std::string::npos);
    CHECK(words.find("would not close cleanly") != std::string::npos);
    CHECK(words.find("E{") == std::string::npos);
    CHECK(places_of(error).find(top_rim(1)) != std::string::npos);
  }
  // The same result under the contact-line ride (the `.f3d` import's,
  // whose stored bodies have such tolerances): passes.
  {
    const ContactLineRidesScope rides;
    bool refused = false;
    try {
      detail::refuse_unclean_fillet_result(*body, {rims}, *with_vertex_tolerance(*body, gp_Pnt(40, 0, 2), 0.5));
    } catch (const std::runtime_error&) {
      refused = true;
    }
    CHECK(!refused);
  }
  // The same plate with a tolerance grown by less than a fifth of the
  // radius: passes.
  {
    bool refused = false;
    try {
      detail::refuse_unclean_fillet_result(*body, {rims}, *with_vertex_tolerance(*body, gp_Pnt(40, 0, 2), 0.3));
    } catch (const std::runtime_error&) {
      refused = true;
    }
    CHECK(!refused);
  }
  // One edge of a block, no face too narrow: a result left open fails,
  // that it cannot be built cleanly; a grown tolerance there is the
  // kernel's own and passes, as does a clean result.
  {
    PrimitiveSpec spec;
    spec.feature = "F1";
    spec.a = 10.0;
    spec.b = 10.0;
    spec.c = 10.0;
    const ShapePtr block = primitive(spec);
    FilletSet one;
    one.edges = {top_rim(1)};
    one.radius = 1.0;
    std::string error;
    try {
      detail::refuse_unclean_fillet_result(*block, {one}, *without_a_face(*block));
    } catch (const std::runtime_error& failure) {
      error = failure.what();
    }
    std::printf("  refused: %s\n", error.c_str());
    const std::string words = words_of(error);
    CHECK(words.find("cannot be built cleanly") != std::string::npos);
    CHECK(words.find("E{") == std::string::npos);
    CHECK(places_of(error).find(top_rim(1)) != std::string::npos);
    for (const double tolerance : {0.2, 1e-7}) {
      bool refused = false;
      try {
        detail::refuse_unclean_fillet_result(*block, {one},
                                             *with_vertex_tolerance(*block, gp_Pnt(10, 0, 10), tolerance));
      } catch (const std::runtime_error&) {
        refused = true;
      }
      CHECK(!refused);
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_narrow_strip_corners) {
  test::guarded("the reported plates at 2", test::test_reported_plates_at_2);
  test::guarded("the reported plates at 0.9", test::test_reported_plates_at_0_9);
  test::guarded("all twelve edges dragged from 0.9 to 3", test::test_all_twelve_dragged);
  test::guarded("the drag from 0.9 to 3", test::test_drag_from_0_9_to_3);
  test::guarded("an unclean result fails in words", test::test_an_unclean_result_fails_in_words);
  if (test::failures == 0) {
    std::puts("test_fillet_narrow_strip_corners: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
