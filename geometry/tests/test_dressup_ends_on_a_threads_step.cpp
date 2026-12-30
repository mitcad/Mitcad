// SPDX-License-Identifier: MIT
// The crest of a thread that stands on a flat step, rounded and chamfered
// (mitcad#7980).
//
// The flank and the step meet in a crease that spirals from the crest in to
// the root, a few degrees off the crest's edge. The dressup of that edge ends
// on the step's plane, prolonged. The check for a dressup that runs out before
// a slight valley (mitcad#7150) looks just before the crease, where that plane
// has cut it already: with flanks of up to 30 degrees it refused the body as
// one that "runs out before the valley". With flanks of 25 and 30 degrees both
// of the crest's edges are dressed: one valid solid each, as many faces for
// the one edge as for the other, and no sliver among them.

#include <algorithm>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"
#include "thread_on_a_step.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double least_face(const Shape& shape) {
  double least = 1e100;
  for (int f = 0; f < shape.face_count(); ++f) {
    GProp_GProps area;
    BRepGProp::SurfaceProperties(shape.face(f), area);
    least = std::min(least, area.Mass());
  }
  return least;
}

bool one_valid_solid(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  return solids == 1 && BRepCheck_Analyzer(shape.occt()).IsValid();
}

void test_crest_edges(double flank) {
  const TopoDS_Shape thread = thread_on_a_step::threaded_bar(flank);
  CHECK(!thread.IsNull());
  if (thread.IsNull()) {
    return;
  }
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer f(thread, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({TopoDS::Face(f.Current()), {"f" + std::to_string(faces.size() + 1)}});
  }
  const ShapePtr body = std::make_shared<Shape>(thread, faces);
  const std::vector<TopoDS_Edge> crest = thread_on_a_step::crest_edges(body->occt());
  CHECK(crest.size() == 2);
  if (crest.size() != 2) {
    return;
  }
  for (const bool rounded : {true, false}) {
    std::vector<int> counts;
    for (const TopoDS_Edge& edge : crest) {
      const int index = body->edge_index(edge);
      CHECK(index >= 0);
      if (index < 0) {
        continue;
      }
      const std::vector<std::string> picked{body->edge_name(index)};
      try {
        ChamferSpec spec;
        spec.distance = 0.4;
        const ShapePtr result = rounded ? fillet("F9", *body, picked, 0.4) : chamfer("F9", *body, picked, spec);
        const double least = least_face(*result);
        std::printf("a thread with flanks of %g degrees, one crest edge %s: %d faces, the least %.4f mm2\n", flank,
                    rounded ? "rounded" : "chamfered", result->face_count(), least);
        CHECK(one_valid_solid(*result));
        CHECK(least > 1.0);
        counts.push_back(result->face_count());
      } catch (const std::exception& error) {
        std::printf("a thread with flanks of %g degrees, one crest edge %s: %s\n", flank,
                    rounded ? "rounded" : "chamfered", error.what());
        CHECK(false);
      }
    }
    CHECK(counts.size() == 2 && counts[0] == counts[1]);
  }
}

void test_flanks_of_25_degrees() { test_crest_edges(25.0); }

void test_flanks_of_30_degrees() { test_crest_edges(30.0); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(dressup_ends_on_a_threads_step) {
  test::guarded("test_flanks_of_25_degrees", test::test_flanks_of_25_degrees);
  test::guarded("test_flanks_of_30_degrees", test::test_flanks_of_30_degrees);
  if (test::failures != 0) {
    std::printf("%d check(s) failed\n", test::failures);
  }
  return test::failures == 0 ? 0 : 1;
}
