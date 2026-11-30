// SPDX-License-Identifier: MIT
// Extrusions of detailed profiles (mitcad#2719, GitHub mitcad/Mitcad#811):
// the work taken out of every preview keeps the results as they were.
//
// - A profile's face holds its edges' curves on its plane before it is
//   checked, so that the checker does not project each edge again for
//   every pair of edges it compares.
// - Profiles apart from each other are extruded into separate bodies
//   without the fuse: the same bodies, with the same face and edge names,
//   as each profile extruded alone gives. Profiles whose bodies touch or
//   overlap are still fused, those apart from them still left apart.
// - A copy of a body (the display's) and a body finished without new names
//   take the edge and vertex names worked out before: the same names a new
//   working-out gives.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <set>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// A regular polygon of `sides` line segments about (cx, cy), named
// c<first>, c<first + 1>, ...
Loop polygon(int first, double cx, double cy, double radius, int sides) {
  Loop loop;
  for (int i = 0; i < sides; ++i) {
    const double a0 = 2.0 * kPi * i / sides;
    const double a1 = 2.0 * kPi * (i + 1) / sides;
    Segment line;
    line.name = "c" + std::to_string(first + i);
    line.kind = SegmentKind::Line;
    line.start = gp_Pnt2d(cx + radius * std::cos(a0), cy + radius * std::sin(a0));
    line.end = gp_Pnt2d(cx + radius * std::cos(a1), cy + radius * std::sin(a1));
    loop.segments.push_back(line);
  }
  return loop;
}

double polygon_area(double radius, int sides) { return 0.5 * sides * radius * radius * std::sin(2.0 * kPi / sides); }

// A detailed outline with a detailed hole, as an imported drawing's: an
// outer polygon of `sides` segments and a hole of as many.
Region ring(int first, double cx, double cy, double outer, double inner, int sides) {
  Region region;
  region.name = "r{c" + std::to_string(first) + "}";
  region.loops.push_back(polygon(first, cx, cy, outer, sides));
  region.loops.push_back(polygon(first + sides, cx, cy, inner, sides));
  return region;
}

double ring_area(double outer, double inner, int sides) {
  return polygon_area(outer, sides) - polygon_area(inner, sides);
}

// A square of side `size` with its lower left corner at (x, y).
Region square(int first, double x, double y, double size) {
  const gp_Pnt2d corners[4] = {{x, y}, {x + size, y}, {x + size, y + size}, {x, y + size}};
  Region region;
  region.name = "r{c" + std::to_string(first) + "}";
  region.loops.emplace_back();
  for (int i = 0; i < 4; ++i) {
    Segment line;
    line.name = "c" + std::to_string(first + i);
    line.kind = SegmentKind::Line;
    line.start = corners[i];
    line.end = corners[(i + 1) % 4];
    region.loops.front().segments.push_back(line);
  }
  return region;
}

ExtrudeFeatureSpec spec_of(std::vector<Region> regions, double distance) {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions = std::move(regions);
  spec.side1.distance = distance;
  return spec;
}

std::set<std::string> face_names(const Shape& shape) {
  std::set<std::string> names;
  for (int i = 0; i < shape.face_count(); ++i) {
    names.insert(shape.face_names(i).begin(), shape.face_names(i).end());
  }
  return names;
}

std::set<std::string> edge_names(const Shape& shape) {
  std::set<std::string> names;
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (!shape.edge_name(i).empty()) {
      names.insert(shape.edge_name(i));
    }
  }
  return names;
}

std::set<std::string> joined(std::set<std::string> a, const std::set<std::string>& b) {
  a.insert(b.begin(), b.end());
  return a;
}

// Every edge between two named faces has a name of its own.
bool edge_names_unique(const Shape& shape) {
  std::set<std::string> seen;
  for (int i = 0; i < shape.edge_count(); ++i) {
    const std::string& name = shape.edge_name(i);
    if (!name.empty() && !seen.insert(name).second) {
      std::fprintf(stderr, "edge name %s held twice\n", name.c_str());
      return false;
    }
  }
  return true;
}

// The shape's edge and vertex names are those a Shape made anew of its
// B-rep and face names works out.
bool names_as_worked_out(const Shape& shape) {
  std::vector<Shape::NamedFace> faces;
  for (int i = 0; i < shape.face_count(); ++i) {
    if (!shape.face_names(i).empty()) {
      faces.push_back({shape.face(i), shape.face_names(i)});
    }
  }
  const Shape fresh(shape.occt(), faces);
  if (fresh.edge_count() != shape.edge_count() || fresh.vertex_count() != shape.vertex_count()) {
    return false;
  }
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (fresh.edge_name(i) != shape.edge_name(i) || fresh.edge_faces(i) != shape.edge_faces(i)) {
      std::fprintf(stderr, "edge %d: %s worked out, %s kept\n", i, fresh.edge_name(i).c_str(),
                   shape.edge_name(i).c_str());
      return false;
    }
  }
  for (int i = 0; i < shape.vertex_count(); ++i) {
    if (fresh.vertex_name(i) != shape.vertex_name(i) || fresh.vertex_faces(i) != shape.vertex_faces(i)) {
      std::fprintf(stderr, "vertex %d: %s worked out, %s kept\n", i, fresh.vertex_name(i).c_str(),
                   shape.vertex_name(i).c_str());
      return false;
    }
  }
  return true;
}

void test_profile_curves_stored() {
  const ProfileFace profile = make_profile(Frame{}, ring(1, 0, 0, 20, 10, 300));
  int edges = 0;
  int unstored = 0;
  for (TopExp_Explorer it(profile.face, TopAbs_EDGE); it.More(); it.Next()) {
    ++edges;
    double first = 0.0;
    double last = 0.0;
    bool stored = false;
    const occ::handle<Geom2d_Curve> curve =
        BRep_Tool::CurveOnSurface(TopoDS::Edge(it.Current()), profile.face, first, last, &stored);
    if (curve.IsNull() || !stored) {
      ++unstored;
    }
  }
  CHECK(edges == 600);
  CHECK(unstored == 0);
  CHECK(profile.edges.size() == 600);
  CHECK(BRepCheck_Analyzer(profile.face).IsValid());
}

void test_detailed_profiles_apart() {
  constexpr int kSides = 300;
  const Region a = ring(1, 0, 0, 20, 10, kSides);
  const Region b = ring(1001, 60, 0, 20, 10, kSides);
  // Distances typed one after another: each a new extrusion.
  for (const double distance : {7.0, 13.0, 21.0, 37.0}) {
    const ShapePtr both = extrude_feature(spec_of({a, b}, distance));
    const ShapePtr alone_a = extrude_feature(spec_of({a}, distance));
    const ShapePtr alone_b = extrude_feature(spec_of({b}, distance));
    CHECK(BRepCheck_Analyzer(both->occt()).IsValid());
    // Separate bodies, as the profiles are apart.
    const std::vector<ShapePtr> bodies = solids(*both);
    CHECK(bodies.size() == 2);
    CHECK_NEAR(volume(*both), 2.0 * ring_area(20, 10, kSides) * distance);
    CHECK_NEAR(volume(*both), volume(*alone_a) + volume(*alone_b));
    // The names each profile's extrusion alone gives.
    CHECK(face_names(*both) == joined(face_names(*alone_a), face_names(*alone_b)));
    CHECK(edge_names(*both) == joined(edge_names(*alone_a), edge_names(*alone_b)));
    CHECK(both->face_count() == alone_a->face_count() + alone_b->face_count());
    CHECK(both->edge_count() == alone_a->edge_count() + alone_b->edge_count());
    CHECK(edge_names_unique(*both));
    CHECK(names_as_worked_out(*both));
    if (bodies.size() == 2) {
      const bool in_order = face_names(*bodies[0]) == face_names(*alone_a);
      CHECK(face_names(*bodies[in_order ? 0 : 1]) == face_names(*alone_a));
      CHECK(face_names(*bodies[in_order ? 1 : 0]) == face_names(*alone_b));
      CHECK(edge_names(*bodies[in_order ? 0 : 1]) == edge_names(*alone_a));
      CHECK(edge_names(*bodies[in_order ? 1 : 0]) == edge_names(*alone_b));
    }
  }
}

void test_touching_profiles_fused() {
  // Two squares side by side join into one body; one apart from them is a
  // body of its own.
  const ShapePtr touching =
      extrude_feature(spec_of({square(1, 0, 0, 10), square(5, 10, 0, 10), square(9, 40, 0, 10)}, 5));
  CHECK(BRepCheck_Analyzer(touching->occt()).IsValid());
  CHECK(solids(*touching).size() == 2);
  CHECK_NEAR(volume(*touching), 300.0 * 5.0);
  // The side the two squares share is inside the joined body.
  CHECK(touching->find_faces("F2:side(c2)").empty());
  CHECK(touching->find_faces("F2:side(c8)").empty());
  CHECK(!touching->find_faces("F2:side(c1)").empty());
  CHECK(edge_names_unique(*touching));
  CHECK(names_as_worked_out(*touching));

  // Overlapping squares join as well, the one apart stays apart.
  const ShapePtr overlapping =
      extrude_feature(spec_of({square(1, 0, 0, 10), square(5, 5, 5, 10), square(9, 40, 0, 10)}, 5));
  CHECK(BRepCheck_Analyzer(overlapping->occt()).IsValid());
  CHECK(solids(*overlapping).size() == 2);
  CHECK_NEAR(volume(*overlapping), (100.0 + 100.0 - 25.0 + 100.0) * 5.0);
  CHECK(names_as_worked_out(*overlapping));

  // Three profiles apart from each other: three bodies.
  const ShapePtr apart =
      extrude_feature(spec_of({square(1, 0, 0, 10), square(5, 20, 0, 10), square(9, 40, 0, 10)}, 5));
  CHECK(solids(*apart).size() == 3);
  CHECK_NEAR(volume(*apart), 300.0 * 5.0);
  CHECK(apart->face_count() == 18);
  CHECK(edge_names_unique(*apart));
}

void test_copy_keeps_names() {
  const ShapePtr both =
      extrude_feature(spec_of({ring(1, 0, 0, 20, 10, 40), ring(1001, 60, 0, 20, 10, 40)}, 7));
  const ShapePtr copy = independent_copy(*both);
  CHECK(copy->face_count() == both->face_count());
  CHECK(copy->edge_count() == both->edge_count());
  CHECK(copy->vertex_count() == both->vertex_count());
  bool same = copy->edge_count() == both->edge_count() && copy->vertex_count() == both->vertex_count();
  for (int i = 0; same && i < copy->edge_count(); ++i) {
    same = copy->edge_name(i) == both->edge_name(i) && copy->edge_faces(i) == both->edge_faces(i);
  }
  for (int i = 0; same && i < copy->vertex_count(); ++i) {
    same = copy->vertex_name(i) == both->vertex_name(i);
  }
  CHECK(same);
  // The copy's own B-rep, not the body's.
  CHECK(!copy->occt().IsSame(both->occt()));
  CHECK(names_as_worked_out(*copy));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(extrude_profiles_apart) {
  test::guarded("test_profile_curves_stored", test::test_profile_curves_stored);
  test::guarded("test_detailed_profiles_apart", test::test_detailed_profiles_apart);
  test::guarded("test_touching_profiles_fused", test::test_touching_profiles_fused);
  test::guarded("test_copy_keeps_names", test::test_copy_keeps_names);
  if (test::failures == 0) {
    std::puts("test_extrude_profiles_apart: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
