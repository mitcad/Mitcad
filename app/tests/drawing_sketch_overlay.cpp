// SPDX-License-Identifier: MIT
// The editing overlays of an open drawing sketch (mitcad#5832): what the
// model's `drawing_sketch` query answers is read whole (curves with their
// construction, hidden, projected and free marks, points with the
// projected ones fixed, the driven dimensions, the marks in the drafting
// constraints' form); the handles lie on their sheet points at the sheet's
// zoom, the dragged one where the pointer is, a handle out of sight is
// left out; the pointer finds the nearest handle within its reach; the
// dimension's value is found under the pointer; the log says what is
// drawn. Plain Qt (no painter: the layout alone).
#include "UnitTests.hpp"
#include "drawings/DrawingSketchOverlay.hpp"

#include <QByteArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QPointF>
#include <QRectF>
#include <QString>

#include <cmath>
#include <cstdio>
#include <optional>

namespace {

using mitcad::drawings::DraftConstraintHit;
using mitcad::drawings::DraftConstraintLook;
using mitcad::drawings::DraftConstraintPlaced;
using mitcad::drawings::DrawingSketchHandleHit;
using mitcad::drawings::DrawingSketchLook;
using mitcad::drawings::DrawingSketchOverlay;

// A sketch in a 2:1 view: a projected edge c1 (its ends p1, p2), a line c3
// from 100,50 to 120,50 on the sheet (p3, p4) held horizontal and 10 mm
// long (k1, k2), a construction circle c4 round p5 and a hidden line c5
// (p6, p7) whose length k3 is driven; c3 and c5 are not yet held in place.
const char* const kAnswer = R"json({
  "drawing": "D1", "view": 1, "sketch": 1, "name": "Sketch1", "shown": true,
  "map": {"scale": 2, "anchor": [0, 0], "place": [100, 50], "turn": 0},
  "curves": [
    {"id": "c1", "reference": true, "construction": false, "hidden": false, "line": [[80, 40], [160, 40]]},
    {"id": "c3", "reference": false, "construction": false, "hidden": false, "line": [[100, 50], [120, 50]]},
    {"id": "c4", "reference": false, "construction": true, "hidden": false,
     "arc": {"center": [140, 70], "radius": 10, "start": 0, "end": 6.283185307179586}},
    {"id": "c5", "reference": false, "construction": false, "hidden": true, "line": [[100, 80], [130, 90]]}
  ],
  "points": [
    {"id": "p1", "sheet": [80, 40], "reference": true, "fixed": true},
    {"id": "p2", "sheet": [160, 40], "reference": true, "fixed": true},
    {"id": "p3", "sheet": [100, 50], "reference": false, "fixed": false},
    {"id": "p4", "sheet": [120, 50], "reference": false, "fixed": false},
    {"id": "p5", "sheet": [140, 70], "reference": false, "fixed": false},
    {"id": "p6", "sheet": [100, 80], "reference": false, "fixed": false},
    {"id": "p7", "sheet": [130, 90], "reference": false, "fixed": false},
    {"id": "p8", "sheet": [5000, 5000], "reference": false, "fixed": false}
  ],
  "dimensions": [
    {"id": "k2", "value": "10 mm", "driven": false, "measured": 10},
    {"id": "k3", "value": null, "driven": true, "measured": 15.811}
  ],
  "marks": {
    "symbols_shown": true, "dynamic_shown": true,
    "symbols": [{"constraint": "k1", "kind": "horizontal", "entity": "c3", "at": [110, 50]}],
    "dynamic": [
      {"constraint": "k2", "kind": "length", "name": "k2", "expression": "10 mm", "text": "10",
       "shape": {"type": "linear", "a": [100, 50], "b": [120, 50], "angle": 0}},
      {"constraint": "k3", "kind": "length", "name": "k3", "expression": "15.811", "text": "(15.811)",
       "shape": {"type": "linear", "a": [100, 80], "b": [130, 90], "angle": 0.3217505543966422}}
    ],
    "groups": 1, "unmet": 0, "fully": 0
  },
  "free": ["c3", "c4", "c5"],
  "dof": 7,
  "solved": true,
  "warnings": []
})json";

bool near(const QPointF& a, const QPointF& b) { return std::hypot(a.x() - b.x(), a.y() - b.y()) < 1e-9; }

} // namespace

int drawingSketchOverlayTests() {
  int failures = 0;
#define CHECK(condition)                                                                                               \
  do {                                                                                                                 \
    if (!(condition)) {                                                                                                \
      std::fprintf(stderr, "drawing_sketch_overlay.cpp:%d: check failed: %s\n", __LINE__, #condition);                 \
      ++failures;                                                                                                      \
    }                                                                                                                  \
  } while (false)

  const QJsonObject answer = QJsonDocument::fromJson(QByteArray(kAnswer)).object();
  const DrawingSketchOverlay overlay = mitcad::drawings::parseDrawingSketchOverlay(answer);
  CHECK(overlay.present && overlay.solved && overlay.dof == 7);
  CHECK(overlay.curves.size() == 4);
  CHECK(overlay.curves.at(0).reference && !overlay.curves.at(0).free);
  CHECK(overlay.curves.at(1).free && !overlay.curves.at(1).construction && overlay.curves.at(1).points.size() == 2);
  // The circle in pieces, round its centre.
  CHECK(overlay.curves.at(2).construction && overlay.curves.at(2).points.size() > 8);
  CHECK(std::abs(std::hypot(overlay.curves.at(2).points.at(5).x() - 140.0, overlay.curves.at(2).points.at(5).y() - 70.0) -
                 10.0) < 1e-9);
  CHECK(overlay.curves.at(3).hidden && overlay.curves.at(3).free);
  CHECK(overlay.handles.size() == 8 && overlay.handles.at(0).fixed && !overlay.handles.at(2).fixed);
  CHECK(overlay.driven.contains(QStringLiteral("k3")) && !overlay.driven.contains(QStringLiteral("k2")));
  CHECK(overlay.marks.present && overlay.marks.symbols.size() == 1 && overlay.marks.dynamic.size() == 2);
  CHECK(!mitcad::drawings::parseDrawingSketchOverlay(QJsonObject()).present);

  // The sheet on the screen at 3 pixels a millimetre, y down.
  const auto toWidget = [](const QPointF& p) { return QPointF(3.0 * p.x(), 600.0 - 3.0 * p.y()); };
  const QRectF area(0.0, 0.0, 800.0, 600.0);
  const QVector<DrawingSketchHandleHit> hits = mitcad::drawings::placeDrawingSketchOverlay(
      nullptr, overlay, toWidget, area, DrawingSketchLook(), QString(), QString(), std::nullopt);
  CHECK(hits.size() == 7); // p8 out of sight
  CHECK(near(hits.at(2).box.center(), QPointF(300.0, 450.0)));
  CHECK(std::abs(hits.at(2).box.width() - mitcad::drawings::kSketchHandleSize) < 1e-9);
  // The nearest within reach; none farther off.
  const auto p3 = mitcad::drawings::drawingSketchHandleAt(hits, QPointF(303.0, 452.0));
  CHECK(p3 && p3->id == QStringLiteral("p3") && !p3->fixed);
  const auto p1 = mitcad::drawings::drawingSketchHandleAt(hits, QPointF(240.0, 480.0));
  CHECK(p1 && p1->id == QStringLiteral("p1") && p1->fixed);
  CHECK(!mitcad::drawings::drawingSketchHandleAt(hits, QPointF(300.0 + mitcad::drawings::kSketchHandleReach + 1.0, 450.0)));
  // The dragged one where the pointer is.
  const QVector<DrawingSketchHandleHit> dragged = mitcad::drawings::placeDrawingSketchOverlay(
      nullptr, overlay, toWidget, area, DrawingSketchLook(), QString(), QStringLiteral("p3"), QPointF(330.0, 420.0));
  CHECK(near(dragged.at(2).box.center(), QPointF(330.0, 420.0)) && dragged.at(2).id == QStringLiteral("p3"));

  // The dimension's value over its line, found under the pointer.
  const auto width = [](const QString& text) { return 7.0 * static_cast<double>(text.size()); };
  const DraftConstraintPlaced placed = mitcad::drawings::placeDraftConstraintMarks(
      nullptr, overlay.marks, toWidget, area, DraftConstraintLook(), QString(), QString(), width);
  std::optional<QRectF> value;
  for (const DraftConstraintHit& hit : placed.hits) {
    if (hit.dynamic && hit.constraint == QStringLiteral("k2")) {
      value = hit.box;
    }
  }
  CHECK(value.has_value());
  if (value) {
    CHECK(std::abs(value->center().x() - 330.0) < 1e-9 && value->center().y() < 450.0);
    const auto hit = mitcad::drawings::draftConstraintHitAt(placed.hits, value->center());
    CHECK(hit && hit->dynamic && hit->constraint == QStringLiteral("k2") && hit->expression == QStringLiteral("10 mm"));
  }
  CHECK(placed.text == QStringLiteral("symbols: horizontal; dynamic: k2=10 mm, k3=15.811; unmet 0; conflicting 0; "
                                      "fully constrained 0"));

  // What the log says.
  CHECK(mitcad::drawings::drawingSketchOverlayText(overlay) ==
        QStringLiteral("curves 4 (free c3, c4, c5; construction c4; hidden c5; projected c1); points 8 (fixed 2); dof 7"));
  CHECK(mitcad::drawings::drawingSketchOverlayText(DrawingSketchOverlay()) == QStringLiteral("none"));

  // In a view with breaks (mitcad#6318) only what they leave is drawn, and
  // a point they take out has no handle.
  const QJsonObject broken = QJsonDocument::fromJson(QByteArray(R"json({
    "curves": [
      {"id": "c3", "line": [[100, 50], [144, 50]],
       "pieces": [{"line": [[100, 50], [120, 50]]}, {"polyline": [[124, 50], [130, 50], [144, 50]]}]},
      {"id": "c5", "line": [[121, 60], [123, 60]], "pieces": []}
    ],
    "points": [
      {"id": "p1", "at": [0, 0], "sheet": [100, 50]},
      {"id": "p4", "at": [12, 0], "sheet": [121, 60], "in_break": true}
    ],
    "solved": true, "dof": 2
  })json")).object();
  const DrawingSketchOverlay cut = mitcad::drawings::parseDrawingSketchOverlay(broken);
  CHECK(cut.curves.size() == 2);
  if (cut.curves.size() == 2) {
    CHECK(cut.curves.at(0).pieces.size() == 2 && cut.curves.at(0).pieces.at(1).size() == 3);
    CHECK(cut.curves.at(1).pieces.isEmpty());
  }
  CHECK(cut.handles.size() == 1 && cut.handles.at(0).id == QStringLiteral("p1"));
  CHECK(overlay.curves.at(1).pieces.size() == 1);
#undef CHECK
  return failures;
}
MITCAD_UNIT_TEST(drawingSketchOverlayTests);
