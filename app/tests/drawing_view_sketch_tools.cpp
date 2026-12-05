// SPDX-License-Identifier: MIT
// Line and Arc that follow their snaps, and Hatch (mitcad#3323): a Line's
// or an Arc's command drawn in a view keeps the picks its clicks snapped
// to (`refs`), one drawn on the sheet does not; Hatch's options and the
// model's command a click in a view makes; a selected hatch's angle and
// spacing edited.
#include "UnitTests.hpp"
#include "drawings/DrawingTools.hpp"

#include <cstdio>
#include <utility>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_view_sketch_tools.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

mitcad::drawings::ToolPicks pickedOn(int view, QVector<QPointF> points) {
  mitcad::drawings::ToolPicks out;
  out.view = view;
  out.points = std::move(points);
  return out;
}

QJsonObject cornerPick() {
  return {{QStringLiteral("body"), QStringLiteral("F2.b0")},
          {QStringLiteral("edge"), QStringLiteral("E{F2:a|F2:b}")},
          {QStringLiteral("point"), QStringLiteral("end")}};
}

} // namespace

int drawingViewSketchToolsTests() {
  using namespace mitcad::drawings;
  const DrawingToolDef* line = drawingTool(QStringLiteral("drawing.line"));
  const DrawingToolDef* arc = drawingTool(QStringLiteral("drawing.arc"));
  const DrawingToolDef* hatch = drawingTool(QStringLiteral("drawing.hatch"));
  CHECK(line && arc && hatch);
  if (!(line && arc && hatch)) {
    return failures;
  }
  // A Line in view 2 whose first click snapped to a corner there: that
  // point refers to it, the second (free) to nothing.
  const ToolPicks two = pickedOn(2, {QPointF(130, 135), QPointF(150.5, 140.25)});
  const QVector<SnappedPoint> snapped = {SnappedPoint{2, QPointF(130, 135), cornerPick()},
                                         // Another view's snap at the second point: not this one's.
                                         SnappedPoint{3, QPointF(150.5, 140.25), cornerPick()}};
  QJsonObject drawn = withPointRefs(line->command(QStringLiteral("D1"), 0, two, {}), two, snapped);
  const QJsonArray refs = drawn.value(QStringLiteral("refs")).toArray();
  CHECK(refs.size() == 2);
  CHECK(refs.at(0).toObject() == cornerPick());
  CHECK(refs.at(1).isNull());
  // No snap: no references; on the sheet: none either.
  drawn = withPointRefs(line->command(QStringLiteral("D1"), 0, two, {}), two, {});
  CHECK(!drawn.contains(QStringLiteral("refs")));
  const QHash<QString, QString> onSheet = {{QStringLiteral("attach"), QStringLiteral("sheet")}};
  drawn = withPointRefs(line->command(QStringLiteral("D1"), 0, two, onSheet), two, snapped);
  CHECK(!drawn.contains(QStringLiteral("refs")) && !drawn.contains(QStringLiteral("view")));
  // An Arc about a circle's center: its first point refers to it.
  const ToolPicks three = pickedOn(2, {QPointF(150, 150), QPointF(160, 150), QPointF(150, 160)});
  QJsonObject center = cornerPick();
  center.insert(QStringLiteral("point"), QStringLiteral("center"));
  drawn = withPointRefs(arc->command(QStringLiteral("D1"), 0, three, {}), three,
                        {SnappedPoint{2, QPointF(150, 150), center}});
  CHECK(drawn.value(QStringLiteral("refs")).toArray().size() == 3);
  CHECK(drawn.value(QStringLiteral("refs")).toArray().at(0).toObject() == center);
  // Hatch: in the Geometry group after Arc, a click in a view at section
  // hatching's 45 degrees and 2.5 mm; 135 degrees chosen.
  CHECK(hatch->pick == SheetPick::Point && toolGroup(*hatch) == 1);
  CHECK(annotationName(QStringLiteral("hatch")) == QStringLiteral("Hatch"));
  CHECK(toolKeywords(QStringLiteral("drawing.hatch")).contains(QStringLiteral("hatch fill")));
  CHECK(hatch->command(QStringLiteral("D1"), 0, pickedOn(0, {QPointF(10, 10)}), {}).isEmpty());
  drawn = hatch->command(QStringLiteral("D1"), 0, pickedOn(2, {QPointF(140, 140)}), {});
  CHECK(drawn.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_annotation"));
  CHECK(drawn.value(QStringLiteral("type")).toString() == QStringLiteral("hatch"));
  CHECK(drawn.value(QStringLiteral("view")).toInt() == 2);
  CHECK(drawn.value(QStringLiteral("at")).toArray() == QJsonArray({140.0, 140.0}));
  CHECK(drawn.value(QStringLiteral("angle")).toInt() == 45);
  CHECK(drawn.value(QStringLiteral("spacing")).toDouble() == 2.5);
  const QHash<QString, QString> chosen = {{QStringLiteral("angle"), QStringLiteral("135")},
                                          {QStringLiteral("spacing"), QStringLiteral("4")}};
  drawn = hatch->command(QStringLiteral("D1"), 0, pickedOn(2, {QPointF(140, 140)}), chosen);
  CHECK(drawn.value(QStringLiteral("angle")).toInt() == 135);
  CHECK(drawn.value(QStringLiteral("spacing")).toDouble() == 4.0);
  // A spacing that is no size makes no command.
  CHECK(hatch->command(QStringLiteral("D1"), 0, pickedOn(2, {QPointF(140, 140)}),
                       {{QStringLiteral("spacing"), QStringLiteral("wide")}})
            .isEmpty());
  // Its references and angle are a Line's and a Hatch's only.
  CHECK(!withPointRefs(drawn, pickedOn(2, {QPointF(140, 140)}), snapped).contains(QStringLiteral("refs")));
  // A selected hatch's angle and spacing.
  QJsonObject edit = annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("angle"), QStringLiteral("135"));
  CHECK(edit.value(QStringLiteral("angle")).toDouble() == 135.0);
  edit = annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("spacing"), QStringLiteral("1.5"));
  CHECK(edit.value(QStringLiteral("spacing")).toDouble() == 1.5);
  CHECK(annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("spacing"), QStringLiteral("0")).isEmpty());
  CHECK(hatchAngleChoices().size() == 2);
  return failures;
}
MITCAD_UNIT_TEST(drawingViewSketchToolsTests);
