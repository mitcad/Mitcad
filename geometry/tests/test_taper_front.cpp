// SPDX-License-Identifier: MIT
// Tapers of profiles of lines whose walls meet or vanish on the way up,
// built from the profile's moving front (geometry/src/taper_front.cpp,
// mitcad#5995).
//
// The reported outlines have corner reliefs: arcs of 1.745 mm drawn as 12
// degree segments, their corners rounded to a thousandth. A widening taper
// of 1 degree moves the walls 1.7455 mm over 100 mm, so each relief closes
// just before the far end, its segments vanishing one after another within
// micrometres. The plate here is a 60 x 40 rectangle with a notch 20 wide
// and 15 deep from its top, whose two lower corners have such reliefs about
// (20.5, 25.5) and (39.5, 25.5). Over 100 mm the reliefs are gone at the far
// end; over 98 mm they are closed off as two holes in the far cap.
//
// The volumes are the section's area (the profile offset by h tan(1
// degree) with mitred corners) integrated over the height between the
// changes of its shape, worked out apart from MitCad and its kernel.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <set>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

using Corners = std::vector<std::array<double, 2>>;

std::string line_name(int k, int count) {
  const auto curve = [count](int i) { return "c" + std::to_string((i + count) % count + 1); };
  return curve(k) + "[" + curve(k - 1) + "," + curve(k + 1) + "]";
}

// The region inside the corners, anticlockwise, its lines c1, c2, ...
Region region_of(const Corners& corners) {
  const int count = static_cast<int>(corners.size());
  Region region;
  Loop loop;
  std::string key = "r{";
  for (int k = 0; k < count; ++k) {
    const auto& [x0, y0] = corners[static_cast<std::size_t>(k)];
    const auto& [x1, y1] = corners[static_cast<std::size_t>((k + 1) % count)];
    Segment segment;
    segment.kind = SegmentKind::Line;
    segment.start = gp_Pnt2d(x0, y0);
    segment.end = gp_Pnt2d(x1, y1);
    segment.name = line_name(k, count);
    key += (k == 0 ? "" : ",") + segment.name;
    loop.segments.push_back(segment);
  }
  region.loops.push_back(loop);
  region.name = key + "}";
  return region;
}

Corners relieved_plate() {
  return {{0.0, 0.0},       {60.0, 0.0},      {60.0, 40.0},     {40.0, 40.0},     {40.0, 27.172},   {40.367, 27.014},
          {40.689, 26.777}, {40.948, 26.473}, {41.132, 26.118}, {41.23, 25.731},  {41.237, 25.331}, {41.153, 24.941},
          {40.982, 24.579}, {40.734, 24.266}, {40.421, 24.018}, {40.059, 23.847}, {39.669, 23.763}, {39.269, 23.77},
          {38.882, 23.868}, {38.527, 24.052}, {38.223, 24.311}, {37.986, 24.633}, {37.828, 25.0},   {22.172, 25.0},
          {22.014, 24.633}, {21.777, 24.311}, {21.473, 24.052}, {21.118, 23.868}, {20.731, 23.77},  {20.331, 23.763},
          {19.941, 23.847}, {19.579, 24.018}, {19.266, 24.266}, {19.018, 24.579}, {18.847, 24.941}, {18.763, 25.331},
          {18.77, 25.731},  {18.868, 26.118}, {19.052, 26.473}, {19.311, 26.777}, {19.633, 27.014}, {20.0, 27.172},
          {20.0, 40.0},     {0.0, 40.0}};
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// How many faces carry exactly this name.
int faces_with(const Shape& shape, const std::string& name) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const NameList& names = shape.face_names(i);
    count += std::count(names.begin(), names.end(), name) > 0 ? 1 : 0;
  }
  return count;
}

// Every edge has a name of its own.
bool edges_named_apart(const Shape& shape) {
  std::set<std::string> names;
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (shape.edge_name(i).empty() || !names.insert(shape.edge_name(i)).second) {
      std::fprintf(stderr, "edge %d: its name \"%s\" is empty or another's\n", i, shape.edge_name(i).c_str());
      return false;
    }
  }
  return true;
}

// The corners extruded along +Z and widened: one valid solid of the volume,
// from 0 to the height, its `faces` with one named after each line and one
// for each cap, the far cap with `far_loops` outlines.
void check_tapered(const char* what, const Corners& corners, double height, double degrees, double expected,
                   int faces, int far_loops) {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions.push_back(region_of(corners));
  spec.side1.distance = height;
  spec.side1.taper = degrees * kPi / 180.0;
  const std::string region = spec.regions.front().name;
  ShapePtr shape;
  try {
    shape = extrude_feature(spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
  CHECK(shape != nullptr);
  if (!shape) {
    return;
  }
  const bool valid = BRepCheck_Analyzer(shape->occt()).IsValid();
  const double got = volume(*shape);
  const int count = static_cast<int>(corners.size());
  std::printf("%s: volume %.9f (expected %.9f), %d faces%s\n", what, got, expected, shape->face_count(),
              valid ? "" : ", INVALID");
  CHECK(valid);
  CHECK(count_of(shape->occt(), TopAbs_SOLID) == 1);
  CHECK_NEAR_TOL(got, expected, 1e-7);
  const BoundingBox box = bounding_box(*shape);
  CHECK(near(box.max.Z(), height, 1e-6) && near(box.min.Z(), 0.0));
  CHECK(shape->face_count() == faces);
  for (int k = 0; k < count; ++k) {
    CHECK(faces_with(*shape, "F2:side(" + line_name(k, count) + ")") == 1);
  }
  CHECK(faces_with(*shape, "F2:start(" + region + ")") == 1);
  const std::vector<int> far = shape->find_faces("F2:end(" + region + ")");
  CHECK(far.size() == 1);
  if (far.size() == 1) {
    CHECK(count_of(shape->face(far.front()), TopAbs_WIRE) == far_loops);
  }
  CHECK(edges_named_apart(*shape));
}

void test_reliefs_closing_before_the_end() {
  check_tapered("reliefs over 100 mm", relieved_plate(), 100.0, 1.0, 230004.666358668, 46, 1);
}

void test_reliefs_closed_off_at_the_end() {
  // 98 mm up the reliefs' mouths have closed and their middles have not.
  check_tapered("reliefs over 98 mm", relieved_plate(), 98.0, 1.0, 224985.874633144, 46, 3);
}

void test_slot_turned_in_its_plane() {
  // A 30 x 20 block with a slot 4 wide and 8 deep, turned by 17.3 degrees:
  // no line along an axis. Leaning out by 20 degrees over 10 mm, the slot
  // closes 5.49 mm up (test_taper_events.cpp has it unturned), and the two
  // lines of its mouth, c3 and c7, lean in one plane that is one face from
  // there on: 9 faces for the 8 lines and 2 caps.
  const double c = std::cos(17.3 * kPi / 180.0);
  const double s = std::sin(17.3 * kPi / 180.0);
  Corners turned;
  for (const auto& [x, y] : Corners{{0, 0}, {30, 0}, {30, 20}, {17, 20}, {17, 12}, {13, 12}, {13, 20}, {0, 20}}) {
    turned.push_back({x * c - y * s, x * s + y * c});
  }
  check_tapered("slot turned", turned, 10.0, 20.0, 7908.564335818, 9, 1);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(taper_front) {
  test::guarded("test_reliefs_closing_before_the_end", test::test_reliefs_closing_before_the_end);
  test::guarded("test_reliefs_closed_off_at_the_end", test::test_reliefs_closed_off_at_the_end);
  test::guarded("test_slot_turned_in_its_plane", test::test_slot_turned_in_its_plane);
  if (test::failures == 0) {
    std::puts("test_taper_front: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
