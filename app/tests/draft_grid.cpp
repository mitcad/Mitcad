// SPDX-License-Identifier: MIT
// The Model tab's grid in the current UCS (mitcad#5015): its points are the
// multiples of the step along the UCS's own axes from its origin, as
// snapping to the grid finds them, within the window shown; a turned UCS
// turns them, and the log says the step and the angle. Plain Qt.
#include "UnitTests.hpp"
#include "drawings/DraftingTiles.hpp"

#include <QPointF>
#include <QRectF>
#include <QString>
#include <QVector>

#include <cmath>
#include <cstdio>

namespace {

using mitcad::drawings::DraftingUcs;

constexpr double kThirty = 0.5235987755982988;

// Whether `p`, in the UCS's coordinates, is a multiple of `step` on both
// axes.
bool onGrid(const DraftingUcs& ucs, double step, const QPointF& p) {
  const QPointF local = ucs.fromWorld(p);
  const double u = local.x() / step;
  const double v = local.y() / step;
  return std::abs(u - std::round(u)) < 1e-9 && std::abs(v - std::round(v)) < 1e-9;
}

bool has(const QVector<QPointF>& points, const QPointF& want) {
  for (const QPointF& p : points) {
    if (std::hypot(p.x() - want.x(), p.y() - want.y()) < 1e-9) {
      return true;
    }
  }
  return false;
}

} // namespace

int draftGridTests() {
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_grid: %s\n", message);
      ++failures;
    }
  };
  const QRectF window(QPointF(-5.0, -5.0), QPointF(45.0, 35.0));

  // The world's grid: every multiple of 10 in the window.
  {
    const DraftingUcs world;
    const QVector<QPointF> points = mitcad::drawings::draftingGridPoints(world, 10.0, window, 10000);
    check(points.size() == 5 * 4, "the world's grid: 5 columns of 4 points");
    check(has(points, QPointF(0.0, 0.0)) && has(points, QPointF(40.0, 30.0)), "its corners");
    check(mitcad::drawings::draftingGridText(world, 10.0) == QStringLiteral("every 10 at 0 degrees"),
          "what the log says of the world's grid");
  }

  // A UCS turned 30 degrees about 3,4: its own multiples, not the world's.
  {
    DraftingUcs ucs;
    ucs.origin = QPointF(3.0, 4.0);
    ucs.angle = kThirty;
    ucs.world = false;
    const QVector<QPointF> points = mitcad::drawings::draftingGridPoints(ucs, 10.0, window, 10000);
    check(!points.isEmpty(), "the turned grid has points");
    bool all = true;
    for (const QPointF& p : points) {
      all = all && onGrid(ucs, 10.0, p) && window.contains(p);
    }
    check(all, "every point on the UCS's grid, in the window");
    check(has(points, QPointF(3.0, 4.0)), "the UCS's origin a point");
    const QPointF along(3.0 + 10.0 * std::cos(kThirty), 4.0 + 10.0 * std::sin(kThirty));
    check(has(points, along), "a step along the UCS's x axis a point");
    check(!has(points, QPointF(10.0, 0.0)) && !has(points, QPointF(0.0, 0.0)), "the world's points not");
    check(mitcad::drawings::draftingGridText(ucs, 10.0) == QStringLiteral("every 10 at 30 degrees"),
          "what the log says of the turned grid");
  }

  // Too many points, or no step: none.
  {
    const DraftingUcs world;
    check(mitcad::drawings::draftingGridPoints(world, 10.0, window, 10).isEmpty(), "more than the most: none");
    check(mitcad::drawings::draftingGridPoints(world, 0.0, window, 10000).isEmpty(), "no step: none");
  }
  return failures;
}
MITCAD_UNIT_TEST(draftGridTests);
