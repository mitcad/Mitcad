// SPDX-License-Identifier: MIT
// Modal and buckling results in the Simulate workspace (mitcad#3276,
// simulate/ModeShapes.hpp): the modes' labels (frequency, rigid, load
// multiplier, reversed) and a mode shape's animation between its rest and
// deformed places (meshes that do not match refused).
#include "UnitTests.hpp"
#include "simulate/ModeShapes.hpp"

#include <cmath>
#include <cstdio>

#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "mode_shapes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool same(double a, double b) { return std::abs(a - b) < 1e-5; }

using mitcad::simulate::ModeAnimation;
using mitcad::simulate::ResultsMesh;

// One triangle whose third vertex moves by (0, 0, 2) when deformed.
ResultsMesh triangle(float lift) {
  ResultsMesh mesh;
  mesh.points = {0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 1.0f, lift};
  mesh.values = {0.0f, 0.5f, 1.0f};
  mesh.triangles = {0, 1, 2};
  mesh.study = QStringLiteral("Vibration");
  mesh.loadCase = QStringLiteral("Mode 1");
  mesh.max = 1.0;
  mesh.scale = lift > 0.0f ? 20.0 : 0.0;
  return mesh;
}

} // namespace

int modeShapesTests() {
  failures = 0;
  // A frequency and its unit stay on one line (mitcad#6612).
  CHECK(mitcad::simulate::modeLabel({{QStringLiteral("name"), QStringLiteral("Mode 7")},
                                     {QStringLiteral("frequency"), 52.2349},
                                     {QStringLiteral("rigid"), false}}) == QStringLiteral("Mode 7: 52.2\u00a0Hz"));
  CHECK(mitcad::simulate::modeLabel({{QStringLiteral("name"), QStringLiteral("Mode 1")},
                                     {QStringLiteral("frequency"), 0.0},
                                     {QStringLiteral("rigid"), true}}) == QStringLiteral("Mode 1: 0\u00a0Hz, rigid"));
  CHECK(mitcad::simulate::modeLabel({{QStringLiteral("name"), QStringLiteral("Mode 1")},
                                     {QStringLiteral("multiplier"), 2.6987},
                                     {QStringLiteral("reversed"), false}}) == QStringLiteral("Mode 1: ×2.7"));
  CHECK(mitcad::simulate::modeLabel({{QStringLiteral("name"), QStringLiteral("Mode 2")},
                                     {QStringLiteral("multiplier"), -2.6987},
                                     {QStringLiteral("reversed"), true}}) ==
        QStringLiteral("Mode 2: ×-2.7, reversed"));
  CHECK(mitcad::simulate::modeLabel(QJsonObject()).isEmpty());
  CHECK(mitcad::simulate::bucklingLines({{QStringLiteral("analysis"), QStringLiteral("modal")}}).isEmpty());
  // The upper bound is said of every buckling study.
  CHECK(mitcad::simulate::bucklingLines({{QStringLiteral("analysis"), QStringLiteral("buckling")}}).size() == 1);
  CHECK(mitcad::simulate::bucklingLines({{QStringLiteral("analysis"), QStringLiteral("buckling")},
                                         {QStringLiteral("no_multiplier_up_to"), 100.0}})
            .contains(QStringLiteral("No buckling in the direction of the loads up to ×100.")));

  const ModeAnimation animation(triangle(0.0f), triangle(2.0f));
  CHECK(!animation.empty());
  // A quarter swing: fully deformed; half: at rest; three quarters: the
  // other way.
  CHECK(same(animation.frame(0.25).points[8], 2.0));
  CHECK(same(animation.frame(0.5).points[8], 0.0));
  CHECK(same(animation.frame(0.75).points[8], -2.0));
  CHECK(same(animation.frame(0.25).points[3], 1.0));
  CHECK(animation.frame(0.1).values == triangle(2.0f).values);
  CHECK(animation.frame(0.1).scale == 20.0);
  CHECK(animation.log() == QStringLiteral("Simulation animation: Vibration Mode 1, 3 vertices"));

  // Meshes of other triangles do not animate.
  ResultsMesh other = triangle(2.0f);
  other.triangles = {0, 2, 1};
  CHECK(ModeAnimation(triangle(0.0f), other).empty());
  CHECK(ModeAnimation().log() == QStringLiteral("Simulation animation: none"));

  // A static deformed shape (mitcad#3352): from rest to its deformed
  // places and back, never the other way; its markers not drawn while it
  // moves.
  ResultsMesh markedShape = triangle(2.0f);
  markedShape.showMarkers = true;
  const ModeAnimation deforming(triangle(0.0f), markedShape, false);
  CHECK(!deforming.empty());
  CHECK(same(deforming.frame(0.0).points[8], 0.0));
  CHECK(same(deforming.frame(0.25).points[8], 1.0));
  CHECK(same(deforming.frame(0.5).points[8], 2.0));
  CHECK(same(deforming.frame(0.75).points[8], 1.0));
  for (double phase = 0.0; phase < 1.0; phase += 0.05) {
    CHECK(deforming.frame(phase).points[8] >= -1e-6f);
  }
  CHECK(!deforming.frame(0.5).showMarkers);
  for (double phase = 0.0; phase < 1.0; phase += 0.05) {
    // Not at any moment of it (mitcad#6728).
    CHECK(deforming.frame(phase).markersLog() == QStringLiteral("Simulation markers: none"));
  }

  // The supports and loads of Results' Supports and Loads go with the shape,
  // their symbols as large all the time (mitcad#6728).
  mitcad::simulate::StudyGlyph arrow;
  arrow.kind = mitcad::simulate::StudyGlyph::Kind::Load;
  arrow.arrows.resize(1);
  ResultsMesh still = triangle(0.0f);
  still.glyphs.glyphs = {arrow};
  ResultsMesh bent = triangle(2.0f);
  arrow.arrows[0].at = {0.0f, 1.0f, 2.0f};
  bent.glyphs.glyphs = {arrow};
  const ModeAnimation loaded(still, bent, false);
  CHECK(same(loaded.frame(0.5).glyphs.glyphs.at(0).arrows.at(0).at[2], 2.0));
  CHECK(same(loaded.frame(0.25).glyphs.glyphs.at(0).arrows.at(0).at[2], 1.0));
  CHECK(same(loaded.frame(0.0).glyphs.glyphs.at(0).arrows.at(0).at[2], 0.0));
  CHECK(same(loaded.frame(0.25).glyphs.symbolSize(), loaded.frame(0.5).glyphs.symbolSize()));
  return failures;
}

MITCAD_UNIT_TEST(modeShapesTests);
