// SPDX-License-Identifier: MIT
// A drawing sketch's plane on the sheet (mitcad#5845, drawings/SketchSheetMap.hpp):
// the `drawing_sketch` query's `map` read; a sketch point placed on the
// sheet at the view's scale and turn, and back; a vector of the sketch
// turned and scaled; the model's own example (a line from the sketch's
// origin at 100,50 on the sheet in a 2:1 view) where the model puts it; a
// scale that is not above zero read as 1. Plain Qt.
#include "UnitTests.hpp"
#include "drawings/SketchSheetMap.hpp"

#include <QByteArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QPointF>
#include <QString>

#include <cmath>
#include <cstdio>

namespace {

using mitcad::drawings::SketchSheetMap;

bool near(const QPointF& a, const QPointF& b) { return std::hypot(a.x() - b.x(), a.y() - b.y()) < 1e-9; }

SketchSheetMap read(const char* json) {
  return SketchSheetMap::fromJson(QJsonDocument::fromJson(QByteArray(json)).object());
}

} // namespace

int sketchSheetMapTests() {
  int failures = 0;
#define CHECK(condition)                                                                                               \
  do {                                                                                                                 \
    if (!(condition)) {                                                                                                \
      std::fprintf(stderr, "sketch_sheet_map.cpp:%d: check failed: %s\n", __LINE__, #condition);                       \
      ++failures;                                                                                                      \
    }                                                                                                                  \
  } while (false)

  // A view at 2:1, not turned: the sketch's origin at the place, its x
  // along the sheet's x, twice as long.
  const SketchSheetMap plain = read(R"({"scale": 2, "anchor": [0, 0], "place": [100, 50], "turn": 0})");
  CHECK(plain.scale == 2.0 && plain.turn == 0.0);
  CHECK(near(plain.toSheet(QPointF(0.0, 0.0)), QPointF(100.0, 50.0)));
  CHECK(near(plain.toSheet(QPointF(10.0, 0.0)), QPointF(120.0, 50.0)));
  CHECK(near(plain.toSketch(QPointF(120.0, 50.0)), QPointF(10.0, 0.0)));

  // Turned 90 degrees counter-clockwise, with an anchor: the sketch's x
  // goes up the sheet.
  const SketchSheetMap turned = read(R"({"scale": 2, "anchor": [5, -3], "place": [150, 150], "turn": 90})");
  CHECK(near(turned.toSheet(QPointF(0.0, 0.0)), QPointF(150.0 - 10.0, 150.0 + 6.0)));
  CHECK(near(turned.toSheet(QPointF(10.0, 0.0)) - turned.toSheet(QPointF(0.0, 0.0)), QPointF(0.0, 20.0)));
  CHECK(near(turned.alongSheet(QPointF(10.0, 0.0)), QPointF(0.0, 20.0)));
  CHECK(near(turned.alongSheet(QPointF(0.0, 1.0)), QPointF(-2.0, 0.0)));

  // Any turn and scale: there and back again.
  const SketchSheetMap any = read(R"({"scale": 0.5, "anchor": [12.5, 7], "place": [210, 99], "turn": 30})");
  for (const QPointF& p : {QPointF(0.0, 0.0), QPointF(17.25, -4.0), QPointF(-300.0, 41.5)}) {
    CHECK(near(any.toSketch(any.toSheet(p)), p));
  }
  // Lengths scale, angles turn by the view's turn.
  const QPointF along = any.alongSheet(QPointF(20.0, 0.0));
  CHECK(std::abs(std::hypot(along.x(), along.y()) - 10.0) < 1e-9);
  CHECK(std::abs(std::atan2(along.y(), along.x()) - 30.0 * 3.14159265358979323846 / 180.0) < 1e-9);

  // A scale that is not above zero, or missing, reads as 1.
  CHECK(read(R"({"scale": 0, "anchor": [0, 0], "place": [0, 0]})").scale == 1.0);
  CHECK(read(R"({})").scale == 1.0);

  // Equal maps, and what the log says.
  CHECK(read(R"({"scale": 2, "anchor": [0, 0], "place": [100, 50], "turn": 0})") == plain);
  CHECK(plain != turned);
  CHECK(turned.describe() == QStringLiteral("scale 2, turn 90, anchor 5.000,-3.000, place 150.000,150.000"));
#undef CHECK
  return failures;
}
MITCAD_UNIT_TEST(sketchSheetMapTests);
