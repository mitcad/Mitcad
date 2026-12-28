// SPDX-License-Identifier: MIT
// A topology study's shape and design iterations in words (mitcad#6973,
// simulate/OptimizedShapeText.hpp): the legend's title, Optimization
// History's lines and what the voxels change (mitcad#6634), each one lookup in
// the catalogues.
#include "AskedTexts.hpp"
#include "UnitTests.hpp"
#include "simulate/OptimizedShapeText.hpp"
#include "simulate/SimulationUnits.hpp"

#include <cstdio>

#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "optimized_shape_text.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// A lightest shape's results as simulation_results gives them.
QJsonObject lightest(const QJsonValue& wall, int filledFaces, const QJsonValue& overhang) {
  return {{QStringLiteral("target"), QStringLiteral("lightest")},
          {QStringLiteral("lightest"), QJsonObject{{QStringLiteral("holds"), true}}},
          {QStringLiteral("design_space"), QJsonObject{{QStringLiteral("volume"), 1000.0},
                                                       {QStringLiteral("voxel_volume"), 1200.0},
                                                       {QStringLiteral("filled_faces"), filledFaces},
                                                       {QStringLiteral("wall"), wall}}},
          {QStringLiteral("overhang"), overhang}};
}

QJsonObject wall(double thickness, double onVoxels) {
  return {{QStringLiteral("thickness"), thickness}, {QStringLiteral("on_voxels"), onVoxels}};
}

QJsonObject overhang(double asked, double held) {
  return {{QStringLiteral("asked"), asked}, {QStringLiteral("held"), held}};
}

// What the voxels change is told of a lightest shape too, in one order.
void voxelTests() {
  using mitcad::simulate::topologyVoxelLines;
  const mitcad::simulate::Units mm = mitcad::simulate::unitsFor(QStringLiteral("mm"));
  const QJsonValue none;

  AskedTexts asked;
  CHECK(topologyVoxelLines(lightest(wall(5.0, 6.0), 2, overhang(36.0, 45.0)), mm) ==
        QStringList({QStringLiteral("A wall 5\u00a0mm thick counts as 6\u00a0mm, so it comes out too stiff in bending. "
                                    "Choose a Voxel Size that divides the walls evenly."),
                     QStringLiteral("The bodies have holes or gaps thinner than a voxel, and the shape fills them. "
                                    "Choose a smaller Voxel Size, or cut them again into the shape."),
                     QStringLiteral("The shape's overhangs are 45° or steeper instead of the Overhang Angle of 36°, "
                                    "as the voxels hold only some angles.")}));
  // One whole sentence of the catalogues each.
  CHECK(asked.take().size() == 3);
  CHECK(topologyVoxelLines(lightest(wall(5.0, 4.0), 0, none), mm) ==
        QStringList({QStringLiteral("A wall 5\u00a0mm thick counts as 4\u00a0mm, so it comes out too soft in bending. "
                                    "Choose a Voxel Size that divides the walls evenly.")}));
  CHECK(topologyVoxelLines(lightest(wall(0.8, 0.0), 0, none), mm) ==
        QStringList({QStringLiteral("A wall 0.8\u00a0mm thick is lost between the voxels. "
                                    "Choose a smaller Voxel Size.")}));
  CHECK(topologyVoxelLines(lightest(none, 0, overhang(50.0, 90.0)), mm) ==
        QStringList({QStringLiteral("The shape has only vertical walls: on voxels, an Overhang Angle of 50° allows "
                                    "no overhang.")}));
  // Nothing changed, and results of an earlier version.
  CHECK(topologyVoxelLines(lightest(none, 0, overhang(45.0, 45.0)), mm).isEmpty());
  CHECK(topologyVoxelLines(QJsonObject(), mm).isEmpty());
}

} // namespace

int optimizedShapeTextTests() {
  failures = 0;
  voxelTests();
  using mitcad::simulate::topologyHistoryLine;
  using mitcad::simulate::topologyShapeTitle;
  using mitcad::simulate::topologyStressHistoryLine;
  const QString compliance = QStringLiteral("1230\u00a0N·mm");
  const QString volume = QStringLiteral("35.2\u00a0%");

  AskedTexts asked;
  CHECK(topologyShapeTitle(12) == QStringLiteral("Optimized shape, iteration 12"));
  CHECK(asked.take() == QStringList{QStringLiteral("Optimized shape, iteration %1")});
  CHECK(topologyShapeTitle(0) == QStringLiteral("Optimized shape"));
  CHECK(asked.take() == QStringList{QStringLiteral("Optimized shape")});

  CHECK(topologyHistoryLine(12, compliance, volume) ==
        QStringLiteral("12: compliance 1230\u00a0N·mm, volume 35.2\u00a0%"));
  CHECK(asked.take() == QStringList{QStringLiteral("%1: compliance %2, volume %3")});
  CHECK(topologyStressHistoryLine(12, compliance, volume, QStringLiteral("118\u00a0MPa"),
                                  QStringLiteral("125\u00a0MPa")) ==
        QStringLiteral("12: compliance 1230\u00a0N·mm, volume 35.2\u00a0%, stress 118\u00a0MPa of 125\u00a0MPa"));
  CHECK(asked.take() == QStringList{QStringLiteral("%1: compliance %2, volume %3, stress %4 of %5")});
  return failures;
}
MITCAD_UNIT_TEST(optimizedShapeTextTests);
