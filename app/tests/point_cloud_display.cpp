// SPDX-License-Identifier: MIT
// Point Cloud Display (mitcad#3533): the points a clip keeps of a cloud, on
// samples on either side of a box's sides, of a slab about an origin plane
// and a planar face (thickness and offset), and of the open sketch's plane
// where an occurrence places it; the clip turned off and on again; a
// deviation's measured points clipped alike; the cloud itself never changed.
#include "UnitTests.hpp"
#include "view/PointCloudDisplay.hpp"
#include "view/PointClouds.hpp"

#include <array>
#include <cstddef>
#include <cstdio>
#include <optional>
#include <utility>
#include <vector>

#include <QRgb>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "point_cloud_display.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::ClipPlane;
using mitcad::ClipRegion;
using mitcad::PointCloudClip;
using mitcad::PointCloudDrawn;

PointCloudDrawn cloudOf(const std::vector<float>& points) {
  PointCloudDrawn cloud;
  cloud.name = QStringLiteral("Scan");
  cloud.points = points;
  return cloud;
}

// The points kept, as the view gets them.
std::size_t kept(const PointCloudDrawn& cloud, const PointCloudClip& clip,
                 const std::optional<ClipPlane>& sketch = std::nullopt) {
  const std::optional<ClipRegion> region = mitcad::clipRegionOf(clip, sketch);
  return region ? mitcad::clippedCloud(cloud, *region).count() : cloud.count();
}

PointCloudClip planeClip(const std::array<double, 3>& origin, const std::array<double, 3>& normal, double offset,
                         double thickness) {
  PointCloudClip clip;
  clip.on = true;
  clip.source = PointCloudClip::Source::Plane;
  clip.planeSet = true;
  clip.planeOrigin = origin;
  clip.planeNormal = normal;
  clip.offset = offset;
  clip.thickness = thickness;
  return clip;
}

void boxTests() {
  // Four colored points 1000 mm along x, moved 10 up: the box is tested in
  // the design, through the cloud's transform.
  PointCloudDrawn cloud = cloudOf({0, 0, 0, 1, 0, 0, 2, 0, 0, 3, 0, 0});
  cloud.translation = {{1000.0, 0.0, 10.0}};
  cloud.colors = {255, 0, 0, 0, 255, 0, 0, 0, 255, 16, 32, 48};
  const PointCloudDrawn before = cloud;
  PointCloudClip clip;
  clip.boxSet = true;
  clip.low = {{1000.5, -1.0, 9.0}};
  clip.high = {{1002.5, 1.0, 11.0}};
  // Off (the default): every point.
  CHECK(!mitcad::clipRegionOf(clip, std::nullopt));
  CHECK(kept(cloud, clip) == 4);
  clip.on = true;
  const std::optional<ClipRegion> region = mitcad::clipRegionOf(clip, std::nullopt);
  CHECK(region.has_value());
  const PointCloudDrawn inside = mitcad::clippedCloud(cloud, *region);
  CHECK(inside.count() == 2);
  CHECK(inside.points[0] == 1.0f && inside.points[3] == 2.0f); // from the cloud's origin, as they were
  CHECK(inside.colors.size() == 6 && inside.colors[1] == 255 && inside.colors[5] == 255);
  CHECK(inside.clipped);
  CHECK(inside.translation[0] == 1000.0 && inside.translation[2] == 10.0);
  // The cloud is not changed.
  CHECK(cloud.points == before.points && cloud.colors == before.colors && cloud.count() == 4 && !cloud.clipped);
  // Off again: all the points back; on again: the same ones.
  clip.on = false;
  CHECK(kept(cloud, clip) == 4);
  clip.on = true;
  CHECK(kept(cloud, clip) == 2);
  // Typed the other way round, the same box.
  std::swap(clip.low[0], clip.high[0]);
  CHECK(kept(cloud, clip) == 2);
  // A point on a side is inside.
  clip.low[0] = 1001.0;
  clip.high[0] = 1003.0;
  CHECK(kept(cloud, clip) == 3);
  // No box given yet: every point.
  clip.boxSet = false;
  CHECK(!mitcad::clipRegionOf(clip, std::nullopt));
}

void originPlaneTests() {
  // Either side of the XY plane.
  const PointCloudDrawn cloud = cloudOf({0, 0, -1.5f, 0, 0, -0.9f, 0, 0, 0, 0, 0, 0.9f, 0, 0, 1.5f});
  // 2 mm thick: within 1 mm on either side.
  CHECK(kept(cloud, planeClip({{0, 0, 0}}, {{0, 0, 1}}, 0.0, 2.0)) == 3);
  // Moved 1 mm up: from 0 to 2.
  const std::optional<ClipRegion> up = mitcad::clipRegionOf(planeClip({{0, 0, 0}}, {{0, 0, 1}}, 1.0, 2.0), std::nullopt);
  CHECK(up.has_value());
  const PointCloudDrawn above = mitcad::clippedCloud(cloud, *up);
  CHECK(above.count() == 3 && above.points[2] == 0.0f && above.points[8] == 1.5f);
  // Thinner: only the point on the plane.
  CHECK(kept(cloud, planeClip({{0, 0, 0}}, {{0, 0, 1}}, 0.0, 0.2)) == 1);
  // A plane without a normal shows every point.
  CHECK(!mitcad::clipRegionOf(planeClip({{0, 0, 0}}, {{0, 0, 0}}, 0.0, 2.0), std::nullopt));
  // Not picked yet: every point.
  PointCloudClip unpicked = planeClip({{0, 0, 0}}, {{0, 0, 1}}, 0.0, 2.0);
  unpicked.planeSet = false;
  CHECK(kept(cloud, unpicked) == 5);
}

void facePlaneTests() {
  // A planar face facing -Y at y = 20; Distance 3 along its normal puts the
  // slab's middle at y = 17, Thickness 4 keeps 15 to 19.
  const PointCloudDrawn cloud = cloudOf({0, 14.9f, 0, 0, 15.1f, 0, 0, 17, 0, 0, 18.9f, 0, 0, 19.2f, 0});
  const PointCloudClip clip = planeClip({{10, 20, 30}}, {{0, -1, 0}}, 3.0, 4.0);
  const std::optional<ClipRegion> region = mitcad::clipRegionOf(clip, std::nullopt);
  CHECK(region.has_value());
  const PointCloudDrawn slab = mitcad::clippedCloud(cloud, *region);
  CHECK(slab.count() == 3 && slab.points[1] == 15.1f && slab.points[7] == 18.9f);
}

void sketchPlaneTests() {
  // A cloud turned 90 degrees about Z and moved 100 along X, as a placed
  // component's: the sketch's plane is tested in the design.
  PointCloudDrawn cloud = cloudOf({0.3f, 0, 0, 0.7f, 0, 0, 0, 5, 0, -0.4f, 0, 7});
  cloud.linear = {{{0, -1, 0}, {1, 0, 0}, {0, 0, 1}}};
  cloud.translation = {{100.0, 0.0, 0.0}};
  PointCloudClip clip;
  clip.on = true;
  clip.source = PointCloudClip::Source::Sketch;
  clip.sketchDistance = 0.5;
  // No sketch open: every point, the clip waits.
  CHECK(mitcad::waitsForSketch(clip, std::nullopt));
  CHECK(!mitcad::clipRegionOf(clip, std::nullopt));
  CHECK(kept(cloud, clip) == 4);
  // A sketch on the XZ plane of an occurrence at x = 100.
  ClipPlane sketch;
  sketch.origin = {{100.0, 0.0, 0.0}};
  sketch.normal = {{0.0, 1.0, 0.0}};
  CHECK(!mitcad::waitsForSketch(clip, sketch));
  CHECK(kept(cloud, clip, sketch) == 3);
  // Off: every point while the sketch is open too, and no waiting.
  clip.on = false;
  CHECK(kept(cloud, clip, sketch) == 4);
  CHECK(!mitcad::waitsForSketch(clip, std::nullopt));
  clip.on = true;
  CHECK(kept(cloud, clip, sketch) == 3);
}

void deviationTests() {
  // The deviation's measured points (design coordinates), their colors and
  // distances, clipped together.
  std::vector<float> points{0, 0, 0, 5, 0, 0, 10, 0, 0};
  std::vector<QRgb> colors{qRgb(255, 0, 0), qRgb(0, 255, 0), qRgb(0, 0, 255)};
  std::vector<float> distances{-0.1f, 0.0f, 0.2f};
  ClipRegion region;
  region.low = {{4.0, -1.0, -1.0}};
  region.high = {{11.0, 1.0, 1.0}};
  mitcad::clipDeviationPoints(points, colors, distances, region);
  CHECK(points.size() == 6 && points[0] == 5.0f && points[3] == 10.0f);
  CHECK(colors.size() == 2 && colors[0] == qRgb(0, 255, 0) && colors[1] == qRgb(0, 0, 255));
  CHECK(distances.size() == 2 && distances[1] == 0.2f);
  // A deviation's dimmed remainder keeps its flag when clipped.
  PointCloudDrawn rest = cloudOf({5, 0, 0, 20, 0, 0});
  rest.unmeasured = true;
  const PointCloudDrawn clipped = mitcad::clippedCloud(rest, region);
  CHECK(clipped.unmeasured && clipped.count() == 1);
}

} // namespace

int pointCloudDisplayTests() {
  failures = 0;
  boxTests();
  originPlaneTests();
  facePlaneTests();
  sketchPlaneTests();
  deviationTests();
  return failures;
}

MITCAD_UNIT_TEST(pointCloudDisplayTests);
