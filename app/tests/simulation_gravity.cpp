// SPDX-License-Identifier: MIT
// The Gravity panel's direction (simulate/GravityDirection.hpp): the choice a
// load's acceleration shows as, and the acceleration it writes back, which for
// a tilted gravity keeps its direction.
#include "UnitTests.hpp"
#include "simulate/GravityDirection.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "simulation_gravity.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool same(const QJsonArray& a, const QJsonArray& b) {
  for (int k = 0; k < 3; ++k) {
    if (std::abs(a.at(k).toDouble() - b.at(k).toDouble()) > 1e-9) {
      return false;
    }
  }
  return true;
}

using mitcad::simulate::gravityAlong;
using mitcad::simulate::gravityDirection;
using mitcad::simulate::gravitySize;

} // namespace

int simulationGravityTests() {
  failures = 0;
  // Along an axis: the choices as they were.
  CHECK(gravityDirection({0.0, 0.0, -9806.65}) == QStringLiteral("-z"));
  CHECK(gravityDirection({0.0, 9806.65, 0.0}) == QStringLiteral("y"));
  CHECK(gravityDirection({-1.0, 1e-9, 0.0}) == QStringLiteral("-x"));
  CHECK(gravityDirection({0.0, 0.0, 0.0}) == QStringLiteral("-z"));
  CHECK(same(gravityAlong(QStringLiteral("-z"), 9806.65, {}), {0.0, 0.0, -9806.65}));
  CHECK(same(gravityAlong(QStringLiteral("x"), 5.0, {}), {5.0, 0.0, 0.0}));
  // Five degrees off: sin 5 deg = 8.7 % sideways, which stays.
  const double angle = 5.0 * 3.14159265358979323846 / 180.0;
  const QJsonArray tilted{9806.65 * std::sin(angle), 0.0, -9806.65 * std::cos(angle)};
  CHECK(gravityDirection(tilted) == mitcad::simulate::kOwnDirection);
  CHECK(std::abs(gravitySize(tilted) - 9806.65) < 1e-9);
  CHECK(same(gravityAlong(mitcad::simulate::kOwnDirection, 9806.65, tilted), tilted));
  // Another size along the same way, and level again by choice.
  CHECK(same(gravityAlong(mitcad::simulate::kOwnDirection, 1000.0, tilted),
             {1000.0 * std::sin(angle), 0.0, -1000.0 * std::cos(angle)}));
  CHECK(same(gravityAlong(QStringLiteral("-z"), 9806.65, tilted), {0.0, 0.0, -9806.65}));
  return failures;
}
MITCAD_UNIT_TEST(simulationGravityTests);
