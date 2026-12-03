// SPDX-License-Identifier: MIT
// Where a pattern's Direction arrows and Total Angle ring start (mitcad#3144;
// commands/PatternPlaces.hpp): at the original's place the model reports in
// the preview's `element_points`, not at the middle of the picked feature's
// faces, which for an extrusion joined half outside a block took in the
// block's faces it shares; the picked middle only while no preview reports
// a place. And the element points themselves (mitcad#3050).
#include "UnitTests.hpp"
#include "commands/PatternPlaces.hpp"

#include <cstdio>
#include <optional>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pattern_seed.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

bool at(const std::optional<gp_Pnt>& point, double x, double y, double z) {
  return point && point->Distance(gp_Pnt(x, y, z)) < 1e-9;
}

QJsonArray xyz(double x, double y, double z) {
  return QJsonArray{x, y, z};
}

// A preview as the model reports a Rectangular Pattern of an extrusion
// joined half outside a 60 x 40 x 20 block (core/model-tests'
// element_points_3050_tests): the original at the extrusion's own middle,
// the copies 20 mm on along x.
QJsonObject joinedPreview() {
  return QJsonObject{{QStringLiteral("status"), QStringLiteral("ok")},
                     {QStringLiteral("element_points"),
                      QJsonArray{xyz(10, 0, 5), xyz(30, 0, 5), xyz(50, 0, 5)}}};
}

// The middle of the picked feature's faces in the view: the extrusion's and
// the block's front, top and bottom it shares, near the block's middle.
const gp_Pnt kPickedMiddle(30, 1.5, 10);

void seedFromThePreview() {
  // The arrows start at the extrusion, not at the picked faces' middle.
  CHECK(at(mitcad::cmd::patternSeedOf(joinedPreview(), kPickedMiddle), 10, 0, 5));
  // Also with nothing picked to measure.
  CHECK(at(mitcad::cmd::patternSeedOf(joinedPreview(), std::nullopt), 10, 0, 5));
}

void seedBeforeAPreview() {
  // No preview yet: the picked objects' middle.
  CHECK(at(mitcad::cmd::patternSeedOf(QJsonObject(), kPickedMiddle), 30, 1.5, 10));
  CHECK(!mitcad::cmd::patternSeedOf(QJsonObject(), std::nullopt));
  // A preview without a place of the original (a pattern of components:
  // null): the picked middle too.
  const QJsonObject components{
      {QStringLiteral("element_points"), QJsonArray{QJsonValue(), QJsonValue()}}};
  CHECK(at(mitcad::cmd::patternSeedOf(components, kPickedMiddle), 30, 1.5, 10));
}

void elementPoints() {
  const std::vector<std::optional<gp_Pnt>> points = mitcad::cmd::elementPointsOf(joinedPreview());
  CHECK(points.size() == 3);
  if (points.size() == 3) {
    CHECK(at(points[0], 10, 0, 5));
    CHECK(at(points[1], 30, 0, 5));
    CHECK(at(points[2], 50, 0, 5));
  }
  // A null element keeps its number, with no place.
  const QJsonObject partly{{QStringLiteral("element_points"), QJsonArray{xyz(1, 2, 3), QJsonValue(), xyz(4, 5, 6)}}};
  const std::vector<std::optional<gp_Pnt>> some = mitcad::cmd::elementPointsOf(partly);
  CHECK(some.size() == 3);
  if (some.size() == 3) {
    CHECK(at(some[0], 1, 2, 3));
    CHECK(!some[1]);
    CHECK(at(some[2], 4, 5, 6));
  }
  CHECK(mitcad::cmd::elementPointsOf(QJsonObject()).empty());
}

} // namespace

int patternSeedTests() {
  seedFromThePreview();
  seedBeforeAPreview();
  elementPoints();
  return failures;
}
MITCAD_UNIT_TEST(patternSeedTests);
