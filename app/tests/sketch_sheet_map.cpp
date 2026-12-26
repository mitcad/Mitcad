// SPDX-License-Identifier: MIT
// A drawing sketch's plane on the sheet (mitcad#5845, drawings/SketchSheetMap.hpp):
// the `drawing_sketch` query's `map` read; a sketch point placed on the
// sheet at the view's scale and turn, and back; a vector of the sketch
// turned and scaled; the model's own example (a line from the sketch's
// origin at 100,50 on the sheet in a 2:1 view) where the model puts it; a
// scale that is not above zero read as 1; a view with breaks
// (mitcad#6318): what lies beyond a band closed up, what lies inside one
// left out, a line's shown parts, all as the model's own map. Plain Qt.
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

  // A break of x 20 to 80 closed to 6 mm of paper at 2:1 (the model's own
  // example, core/model-drawing/src/clip.rs): 60 mm become 3.
  const SketchSheetMap broken = read(
      R"({"scale": 2, "anchor": [0, 0], "place": [100, 50], "turn": 0,
          "breaks": [{"axis": 0, "from": 20, "to": 80, "gap": 6}]})");
  CHECK(broken.breaks.size() == 1 && broken != plain);
  CHECK(near(broken.toSheet(QPointF(10.0, 0.0)), QPointF(120.0, 50.0)));
  CHECK(near(broken.toSheet(QPointF(100.0, 0.0)), QPointF(186.0, 50.0)));
  for (const QPointF& p : {QPointF(10.0, 3.0), QPointF(50.0, 0.0), QPointF(100.0, -2.0)}) {
    CHECK(near(broken.toSketch(broken.toSheet(p)), p));
  }
  CHECK(!broken.leavesOut(QPointF(20.0, 0.0)) && broken.leavesOut(QPointF(50.0, 9.0)) &&
        !broken.leavesOut(QPointF(80.0, 0.0)));
  // Lengths beside the break stay at the view's scale.
  CHECK(near(broken.alongSheet(QPointF(10.0, 0.0)), QPointF(20.0, 0.0)));
  // A line across it in its two shown parts, one inside it in none.
  const auto parts = broken.shownParts(QPointF(0.0, 0.0), QPointF(100.0, 0.0));
  CHECK(parts.size() == 2 && std::abs(parts.at(0).first) < 1e-9 && std::abs(parts.at(0).second - 0.2) < 1e-9 &&
        std::abs(parts.at(1).first - 0.8) < 1e-9 && std::abs(parts.at(1).second - 1.0) < 1e-9);
  CHECK(broken.shownParts(QPointF(30.0, 0.0), QPointF(40.0, 5.0)).empty());
  CHECK(broken.shownParts(QPointF(50.0, 0.0), QPointF(50.0, 5.0)).empty());
  CHECK(broken.shownParts(QPointF(90.0, 0.0), QPointF(90.0, 5.0)).size() == 1);
  CHECK(plain.shownParts(QPointF(0.0, 0.0), QPointF(100.0, 0.0)).size() == 1);
  CHECK(broken.describe() == QStringLiteral("scale 2, turn 0, anchor 0.000,0.000, place 100.000,50.000, "
                                            "broken x 20.000 to 80.000 (gap 6)"));
  // Turned a quarter in its view, the break stays the view's: the sketch's
  // y runs across it (its x goes up the sheet).
  const SketchSheetMap turnedBreak = read(
      R"({"scale": 1, "anchor": [0, 0], "place": [0, 0], "turn": 90,
          "breaks": [{"axis": 0, "from": 20, "to": 80, "gap": 6}]})");
  CHECK(turnedBreak.leavesOut(QPointF(0.0, -50.0)) && !turnedBreak.leavesOut(QPointF(50.0, 0.0)));
  CHECK(near(turnedBreak.toSheet(QPointF(5.0, -100.0)), QPointF(46.0, 5.0)));
  CHECK(near(turnedBreak.toSketch(QPointF(46.0, 5.0)), QPointF(5.0, -100.0)));
#undef CHECK
  return failures;
}
MITCAD_UNIT_TEST(sketchSheetMapTests);
