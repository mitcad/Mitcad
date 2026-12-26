// SPDX-License-Identifier: MIT
// Line and Arc that follow their snaps, and Hatch (mitcad#3323): a Line's
// or an Arc's command drawn in a view keeps the picks its clicks snapped
// to (`refs`), one drawn on the sheet does not; Hatch's options and the
// model's command a click in a view makes; a selected hatch's angle and
// spacing edited. Circle and Rectangle (mitcad#4685): their options and
// commands, a circle's and a rectangle's references, a quadrant's too.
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

// A circle's quadrant (mitcad#4685): its edge's extreme point along the
// view's y.
QJsonObject quadrantPick() {
  return {{QStringLiteral("body"), QStringLiteral("F2.b0")},
          {QStringLiteral("edge"), QStringLiteral("E{F2:a|F3:c}")},
          {QStringLiteral("extreme"), QJsonArray{0.0, 1.0, 0.0}}};
}

// The option `id` of a tool, or none.
const mitcad::drawings::ToolOption* optionOf(const mitcad::drawings::DrawingToolDef& tool, const QString& id) {
  for (const mitcad::drawings::ToolOption& option : tool.options) {
    if (option.id == id) {
      return &option;
    }
  }
  return nullptr;
}

// Circle and Rectangle (mitcad#4685): in the Geometry group after Arc, with
// Line's options and defaults; a circle is a whole arc whose point on it is
// its start and its end, each point keeping what its click snapped to (a
// quadrant too); a rectangle is the model's four lines from two corners.
void circleAndRectangleTests() {
  using namespace mitcad::drawings;
  const DrawingToolDef* line = drawingTool(QStringLiteral("drawing.line"));
  const DrawingToolDef* circle = drawingTool(QStringLiteral("drawing.circle"));
  const DrawingToolDef* rectangle = drawingTool(QStringLiteral("drawing.rectangle"));
  CHECK(line && circle && rectangle);
  if (!(line && circle && rectangle)) {
    return;
  }
  CHECK(circle->name == QStringLiteral("Circle") && rectangle->name == QStringLiteral("Rectangle"));
  CHECK(circle->pick == SheetPick::CirclePoints && rectangle->pick == SheetPick::Corners);
  CHECK(toolGroup(*circle) == 1 && toolGroup(*rectangle) == 1 && circle->iconOnly && rectangle->iconOnly);
  // After Arc, Circle before Rectangle.
  qsizetype arcAt = -1;
  qsizetype circleAt = -1;
  qsizetype rectangleAt = -1;
  for (qsizetype i = 0; i < drawingTools().size(); ++i) {
    const QString& id = drawingTools().at(i).id;
    arcAt = id == QStringLiteral("drawing.arc") ? i : arcAt;
    circleAt = id == QStringLiteral("drawing.circle") ? i : circleAt;
    rectangleAt = id == QStringLiteral("drawing.rectangle") ? i : rectangleAt;
  }
  CHECK(arcAt >= 0 && circleAt == arcAt + 1 && rectangleAt == circleAt + 1);
  for (const DrawingToolDef* tool : {circle, rectangle}) {
    CHECK(tool->options.size() == line->options.size());
    for (const QString& id : {QStringLiteral("attach"), QStringLiteral("width"), QStringLiteral("pattern")}) {
      const ToolOption* own = optionOf(*tool, id);
      const ToolOption* lines = optionOf(*line, id);
      CHECK(own != nullptr && lines != nullptr);
      if (own != nullptr && lines != nullptr) {
        CHECK(own->defaultValue == lines->defaultValue && own->choices == lines->choices);
      }
    }
    CHECK(toolKeywords(tool->id).contains(QStringLiteral("sketch")));
  }
  CHECK(circle->hint == QStringLiteral("Click the circle's center, then a point on it"));
  CHECK(toolKeywords(QStringLiteral("drawing.circle")).contains(QStringLiteral("pitch circle")));
  // Their clicks snap as Line's and Arc's do; Section View's and Break's
  // (a Line pick) are not drawn outside the model.
  CHECK(drawsOutside(SheetPick::CirclePoints) && drawsOutside(SheetPick::Corners) &&
        drawsOutside(SheetPick::Segment) && drawsOutside(SheetPick::ArcPoints));
  CHECK(!drawsOutside(SheetPick::Line) && !drawsOutside(SheetPick::Circle) && !drawsOutside(SheetPick::Picks));

  // A circle in view 2: about the first click, through the second, which
  // is its start and its end; Thin and Continuous by default.
  const ToolPicks two = pickedOn(2, {QPointF(150, 150), QPointF(160, 150)});
  CHECK(circle->command(QStringLiteral("D1"), 0, pickedOn(2, {QPointF(150, 150)}), {}).isEmpty());
  CHECK(circle->command(QStringLiteral("D1"), 0, pickedOn(2, {QPointF(150, 150), QPointF(150, 150)}), {}).isEmpty());
  QJsonObject drawn = circle->command(QStringLiteral("D1"), 0, two, {});
  CHECK(drawn.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_annotation"));
  CHECK(drawn.value(QStringLiteral("type")).toString() == QStringLiteral("arc"));
  CHECK(drawn.value(QStringLiteral("view")).toInt() == 2 && !drawn.contains(QStringLiteral("sheet")));
  CHECK(drawn.value(QStringLiteral("points")).toArray() ==
        QJsonArray({QJsonArray{150.0, 150.0}, QJsonArray{160.0, 150.0}, QJsonArray{160.0, 150.0}}));
  CHECK(drawn.value(QStringLiteral("width")).toString() == QStringLiteral("thin"));
  CHECK(drawn.value(QStringLiteral("pattern")).toString() == QStringLiteral("continuous"));
  // Every width and pattern, on the sheet when chosen.
  for (const auto& width : widthChoices()) {
    for (const auto& pattern : patternChoices()) {
      const QHash<QString, QString> chosen = {{QStringLiteral("attach"), QStringLiteral("sheet")},
                                              {QStringLiteral("width"), width.first},
                                              {QStringLiteral("pattern"), pattern.first}};
      for (const DrawingToolDef* tool : {circle, rectangle}) {
        const QJsonObject made =
            tool->command(QStringLiteral("D1"), 1, pickedOn(2, {QPointF(20, 20), QPointF(40, 35)}), chosen);
        CHECK(made.value(QStringLiteral("sheet")).toInt() == 1 && !made.contains(QStringLiteral("view")));
        CHECK(made.value(QStringLiteral("width")).toString() == width.first);
        CHECK(made.value(QStringLiteral("pattern")).toString() == pattern.first);
      }
    }
  }
  // Its center snapped to a hole's center, its point to a hole's center:
  // the center refers to one, the start and the end to the other.
  QJsonObject center = cornerPick();
  center.insert(QStringLiteral("point"), QStringLiteral("center"));
  QJsonObject other = center;
  other.insert(QStringLiteral("edge"), QStringLiteral("E{F2:a|F4:c}"));
  drawn = withPointRefs(circle->command(QStringLiteral("D1"), 0, two, {}), two,
                        {SnappedPoint{2, QPointF(150, 150), center}, SnappedPoint{2, QPointF(160, 150), other}});
  QJsonArray refs = drawn.value(QStringLiteral("refs")).toArray();
  CHECK(refs.size() == 3);
  CHECK(refs.at(0).toObject() == center && refs.at(1).toObject() == other && refs.at(2).toObject() == other);
  // Its point on a quadrant, its center free.
  drawn = withPointRefs(circle->command(QStringLiteral("D1"), 0, two, {}), two,
                        {SnappedPoint{2, QPointF(160, 150), quadrantPick()}});
  refs = drawn.value(QStringLiteral("refs")).toArray();
  CHECK(refs.size() == 3 && refs.at(0).isNull() && refs.at(1).toObject() == quadrantPick());
  // Named Circle in its panel; an arc stays Arc.
  CHECK(annotationName(QStringLiteral("arc"), QJsonObject{{QStringLiteral("circle"), true}}) ==
        QStringLiteral("Circle"));
  CHECK(annotationName(QStringLiteral("arc"), QJsonObject()) == QStringLiteral("Arc"));
  CHECK(annotationName(QStringLiteral("line"), QJsonObject{{QStringLiteral("circle"), true}}) ==
        QStringLiteral("Line"));

  // A rectangle in view 2 from corner to corner: the model's rectangle of
  // two points; a corner that snapped keeps its pick, one per point.
  const ToolPicks corners = pickedOn(2, {QPointF(130, 135), QPointF(150, 160)});
  CHECK(rectangle->command(QStringLiteral("D1"), 0, pickedOn(2, {QPointF(130, 135)}), {}).isEmpty());
  // No width or no height: nothing.
  CHECK(rectangle->command(QStringLiteral("D1"), 0, pickedOn(2, {QPointF(130, 135), QPointF(130, 160)}), {})
            .isEmpty());
  CHECK(rectangle->command(QStringLiteral("D1"), 0, pickedOn(2, {QPointF(130, 135), QPointF(150, 135)}), {})
            .isEmpty());
  drawn = rectangle->command(QStringLiteral("D1"), 0, corners, {});
  CHECK(drawn.value(QStringLiteral("type")).toString() == QStringLiteral("rectangle"));
  CHECK(drawn.value(QStringLiteral("view")).toInt() == 2);
  CHECK(drawn.value(QStringLiteral("points")).toArray() ==
        QJsonArray({QJsonArray{130.0, 135.0}, QJsonArray{150.0, 160.0}}));
  CHECK(drawn.value(QStringLiteral("width")).toString() == QStringLiteral("thin"));
  CHECK(drawn.value(QStringLiteral("pattern")).toString() == QStringLiteral("continuous"));
  drawn = withPointRefs(drawn, corners, {SnappedPoint{2, QPointF(130, 135), cornerPick()}});
  refs = drawn.value(QStringLiteral("refs")).toArray();
  CHECK(refs.size() == 2 && refs.at(0).toObject() == cornerPick() && refs.at(1).isNull());
  // On the sheet: none.
  drawn = withPointRefs(rectangle->command(QStringLiteral("D1"), 0, corners,
                                           {{QStringLiteral("attach"), QStringLiteral("sheet")}}),
                        corners, {SnappedPoint{2, QPointF(130, 135), cornerPick()}});
  CHECK(!drawn.contains(QStringLiteral("refs")));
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
  // Hatch: in the Geometry group, a click in a view at section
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
  // A hatch's click keeps no reference, also where it snapped.
  CHECK(!withPointRefs(drawn, pickedOn(2, {QPointF(140, 140)}), {SnappedPoint{2, QPointF(140, 140), cornerPick()}})
             .contains(QStringLiteral("refs")));
  // A selected hatch's angle and spacing.
  QJsonObject edit = annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("angle"), QStringLiteral("135"));
  CHECK(edit.value(QStringLiteral("angle")).toDouble() == 135.0);
  edit = annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("spacing"), QStringLiteral("1.5"));
  CHECK(edit.value(QStringLiteral("spacing")).toDouble() == 1.5);
  CHECK(annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("spacing"), QStringLiteral("0")).isEmpty());
  CHECK(hatchAngleChoices().size() == 2);
  circleAndRectangleTests();
  return failures;
}
MITCAD_UNIT_TEST(drawingViewSketchToolsTests);
