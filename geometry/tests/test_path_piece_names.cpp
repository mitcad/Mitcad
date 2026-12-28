// SPDX-License-Identifier: MIT
// The names of a Pipe's faces and edges do not depend on the names of its
// path's pieces (mitcad#5487). Save Component as Design freezes a path along
// curves outside the saved component into fixed curves (mitcad#5456), which
// the model names fixed1, fixed2, ... by their place instead of the names of
// the curves they stand for (c4, a curve feature's pieces). A later feature
// that picked a side face or an edge of such a Pipe by its topological name
// must find it in the saved design: the faces are named after the section's
// sides and the caps (`side0`, `start`, `end`), the edges after the faces
// they join. Built twice, the second time with the path's pieces renamed,
// every face and every edge has the same names, and no name holds a path
// piece's name: a square Pipe along a bent path, mitered and rounded, one
// along an L (separate faces per leg), and a round one, hollow.

#include <cstddef>
#include <cstdio>
#include <initializer_list>
#include <string>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

ModelCurve line3(const gp_Pnt& a, const gp_Pnt& b) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Line;
  curve.start = a;
  curve.end = b;
  return curve;
}

ModelCurve arc3(const gp_Pnt& center, const gp_Dir& normal, const gp_Dir& x, double radius, double first,
                double last) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Conic;
  curve.center = center;
  curve.normal = normal;
  curve.x_axis = x;
  curve.major = curve.minor = radius;
  curve.first = first;
  curve.last = last;
  return curve;
}

// (0,0)-(40,0), a quarter of radius 20 about (40, 20) to (60, 20), then up
// to (60, 60); the pieces named as a sketch's curves.
Path bent_path() {
  return {{"c11", line3(gp_Pnt(0, 0, 0), gp_Pnt(40, 0, 0))},
          {"c12", arc3(gp_Pnt(40, 20, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 20, -kPi / 2, 0)},
          {"c13", line3(gp_Pnt(60, 20, 0), gp_Pnt(60, 60, 0))}};
}

// Along x to a sharp corner at (40, 0), then along y.
Path l_path() {
  return {{"c11", line3(gp_Pnt(0, 0, 0), gp_Pnt(40, 0, 0))}, {"c12", line3(gp_Pnt(40, 0, 0), gp_Pnt(40, 40, 0))}};
}

// The pieces named as Save Component as Design's fixed curves are.
Path frozen(Path path) {
  for (std::size_t i = 0; i < path.size(); ++i) {
    path[i].name = "fixed" + std::to_string(i + 1);
  }
  return path;
}

// Whether a name holds one of the path pieces' names of either build.
bool names_a_piece(const std::string& name) {
  for (const char* piece : {"c11", "c12", "c13", "c21", "fixed"}) {
    if (name.find(piece) != std::string::npos) {
      return true;
    }
  }
  return false;
}

// Both shapes alike and every face and edge named the same, by index; no
// name holds a piece's name.
void same_names(const Shape& a, const Shape& b, const char* what) {
  if (a.face_count() != b.face_count() || a.edge_count() != b.edge_count()) {
    std::fprintf(stderr, "%s: %d faces and %d edges against %d and %d\n", what, a.face_count(), a.edge_count(),
                 b.face_count(), b.edge_count());
    ++failures;
    return;
  }
  CHECK(a.face_count() > 0);
  for (int i = 0; i < a.face_count(); ++i) {
    if (a.face_names(i) != b.face_names(i)) {
      std::fprintf(stderr, "%s: face %d is named differently\n", what, i);
      ++failures;
    }
    for (const std::string& name : a.face_names(i)) {
      if (names_a_piece(name)) {
        std::fprintf(stderr, "%s: face %d is named after a path piece: %s\n", what, i, name.c_str());
        ++failures;
      }
    }
  }
  for (int i = 0; i < a.edge_count(); ++i) {
    if (a.edge_name(i) != b.edge_name(i)) {
      std::fprintf(stderr, "%s: edge %d: %s against %s\n", what, i, a.edge_name(i).c_str(), b.edge_name(i).c_str());
      ++failures;
    }
    if (names_a_piece(a.edge_name(i))) {
      std::fprintf(stderr, "%s: edge %d is named after a path piece: %s\n", what, i, a.edge_name(i).c_str());
      ++failures;
    }
  }
}

void test_pipes() {
  PipeSpec spec;
  spec.feature = "F2";
  spec.size = 8;
  spec.section = PipeSection::Square;
  for (const PipeCorners corners : {PipeCorners::Mitered, PipeCorners::Rounded}) {
    spec.corners = corners;
    spec.path = bent_path();
    const ShapePtr sketched = pipe(spec);
    spec.path = frozen(bent_path());
    const ShapePtr fixed = pipe(spec);
    same_names(*sketched, *fixed, "square pipe along the bent path");
    CHECK(!fixed->find_faces("F2:side0").empty());
    CHECK(!fixed->find_faces("F2:start").empty());
    spec.path = l_path();
    const ShapePtr cornered = pipe(spec);
    spec.path = frozen(l_path());
    same_names(*cornered, *pipe(spec), "square pipe along the L");
  }
  // A round one, hollow.
  spec.section = PipeSection::Circular;
  spec.corners = PipeCorners::Mitered;
  spec.thickness = 1;
  spec.path = bent_path();
  const ShapePtr tube = pipe(spec);
  spec.path = frozen(bent_path());
  same_names(*tube, *pipe(spec), "hollow pipe");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(path_piece_names) {
  test::guarded("pipes", test::test_pipes);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("path piece names: all checks passed\n");
  return 0;
}
