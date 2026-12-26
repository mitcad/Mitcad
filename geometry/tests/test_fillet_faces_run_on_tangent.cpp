// SPDX-License-Identifier: MIT
// Fillet along an edge that ends at a vertex though its two faces run on past
// it nearly tangent (mitcad#6382): a flat face beside a ruled one, the edge
// split short of the wall they end at, and a ball and a cylinder whose two
// crossing curves come close at the waist. With Tangent Chain off the
// rounding ends in a point at that vertex; the kernel's ran on past it:
// refused, not valid, or a crash. With Tangent Chain on, the edge past the
// vertex, still at an angle of 0.02 rad or more, is rounded with it.

#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "faces_running_on_tangent.hpp"
#include "mitcad/geometry/dressup.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(shape, kind, all);
  return all.Extent();
}

// The faces the fillet F2 made.
std::vector<TopoDS_Face> roundings_of(const Shape& shape) {
  std::vector<TopoDS_Face> made;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.rfind("F2:fillet(", 0) == 0) {
        made.push_back(shape.face(f));
        break;
      }
    }
  }
  return made;
}

// The name of the body's edge through a point; empty where there is none.
std::string edge_name_at(const Shape& shape, const gp_Pnt& p) {
  const TopoDS_Edge edge = run_on::edge_at(shape.occt(), p);
  for (int e = 0; !edge.IsNull() && e < shape.edge_count(); ++e) {
    if (shape.edge(e).IsSame(edge)) {
      return shape.edge_name(e);
    }
  }
  return std::string();
}

// The body's edges through the points `on` rounded (every piece of the part
// to round): one valid solid. With `chain` (Tangent Chain on) one rounding
// that runs on over the body's ends along the edge beyond, no vertex left
// there. Without it, a rounding that ends at each of them, in a face along
// each piece or in one where they are joined.
void check_fillet(const char* name, const run_on::Body& body, const std::vector<gp_Pnt>& on, bool chain,
                  bool concave, double radius, double bent) {
  CHECK(!body.shape.IsNull());
  if (body.shape.IsNull()) {
    return;
  }
  std::vector<Shape::NamedFace> faces;
  int                           count = 0;
  for (TopExp_Explorer f(body.shape, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++count)}});
  }
  const ShapePtr named = std::make_shared<Shape>(body.shape, faces);
  FilletSet      set;
  set.radius        = radius;
  set.tangent_chain = chain;
  for (const gp_Pnt& p : on) {
    set.edges.push_back(edge_name_at(*named, p));
    CHECK(!set.edges.back().empty());
  }
  const double   before   = volume_of(body.shape);
  const double   sections = (concave ? 1.0 : -1.0) * radius * radius * body.section;
  const ShapePtr result   = fillet("F2", *named, std::vector<FilletSet>{set});
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const double                   change    = volume_of(result->occt()) - before;
  const std::vector<TopoDS_Face> roundings = roundings_of(*result);
  const int                      made      = static_cast<int>(roundings.size());
  std::printf("%s, radius %g, Tangent Chain %s: volume changed by %.4f mm^3 (sections: %.4f), %d faces, %d of the "
              "rounding, faces at its ends:",
              name, radius, chain ? "on" : "off", change, sections, count_of(result->occt(), TopAbs_FACE), made);
  for (const gp_Pnt& end : body.ends) {
    std::printf(" %d", run_on::faces_at(result->occt(), end));
  }
  std::printf("\n");
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(count_of(result->occt(), TopAbs_SOLID) == 1);
  CHECK(count_of(result->occt(), TopAbs_FACE) == count + made);
  CHECK(made >= 1 && made <= (chain ? 1 : body.pieces));
  for (const gp_Pnt& end : body.ends) {
    // (The two faces that run on and the rounding.)
    CHECK(run_on::faces_at(result->occt(), end) == (chain ? 0 : 3));
    int ending = 0;
    for (const TopoDS_Face& rounding : roundings) {
      ending += run_on::vertex_at(rounding, end).IsNull() ? 0 : 1;
    }
    CHECK(ending == (chain ? 0 : 1));
  }
  // (The edge beyond is so nearly smooth that its rounding is no more than
  // 1e-4 of the volume: the sections are the same either way.)
  CHECK(std::abs(change - sections) <= bent * std::abs(sections));
}

void test_rounding_before_a_wall() {
  for (const bool concave : {true, false}) {
    const run_on::Body body = run_on::flat_and_ruled(concave, 5.5);
    for (const bool chain : {true, false}) {
      check_fillet(concave ? "flat, concave" : "flat, convex", body, {body.middle}, chain, concave, 1.0, 0.25);
    }
  }
}

void test_rounding_round_to_the_waist_of_two_crossing_curves() {
  for (const bool concave : {true, false}) {
    const run_on::Body body = run_on::ball_and_cylinder(concave, 0.3, 0.3);
    // (The seams cut the part to round in two, mirrored in y = 0.)
    const gp_Pnt other(body.middle.X(), -body.middle.Y(), body.middle.Z());
    for (const double radius : {0.5, 1.0, 2.0}) {
      for (const bool chain : {true, false}) {
        check_fillet(concave ? "ball and cylinder joined" : "ball and cylinder in common", body,
                     {body.middle, other}, chain, concave, radius, 0.2 * radius);
      }
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_faces_run_on_tangent) {
  test::guarded("test_rounding_before_a_wall", test::test_rounding_before_a_wall);
  test::guarded("test_rounding_round_to_the_waist_of_two_crossing_curves",
                test::test_rounding_round_to_the_waist_of_two_crossing_curves);
  if (test::failures == 0) {
    std::puts("test_fillet_faces_run_on_tangent: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
