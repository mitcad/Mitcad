// SPDX-License-Identifier: MIT
// What is drawn on a drawing's sheet picked and snapped to (mitcad#5553):
// which tools take a line, an arc or a circle drawn on the sheet as a pick
// (the Dimension tool, but not its Parallel to Edge and Perpendicular to
// Edge, Centerline, Center Mark), a `drawing_pick` answer of what is drawn
// told from a view's, the hover's words of each kind of snap target (an
// end, a midpoint, a centre, a quadrant, an intersection, a point on a
// curve, a curve whole), the nearer of a view's snap and the sheet's taken,
// and the Dimension tool's command of drawn picks made without a view.
#include "UnitTests.hpp"
#include "drawings/DrawingTools.hpp"
#include "drawings/SheetDrawnPicks.hpp"

#include <cstdio>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointF>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sheet_drawn_picks.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::drawings;

QJsonObject drawnAnswer(const QString& drawn, const QString& item, double x, double y) {
  return {{QStringLiteral("view"), 0},
          {QStringLiteral("pick"), QJsonObject{{QStringLiteral("item"), 7}}},
          {QStringLiteral("seen"), QStringLiteral("point")},
          {QStringLiteral("at"), QJsonArray{x, y}},
          {QStringLiteral("drawn"), drawn},
          {QStringLiteral("drawn_item"), item}};
}

QJsonObject viewAnswer(double x, double y) {
  return {{QStringLiteral("view"), 1},
          {QStringLiteral("pick"),
           QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")}, {QStringLiteral("point"), QStringLiteral("start")}}},
          {QStringLiteral("seen"), QStringLiteral("point")},
          {QStringLiteral("at"), QJsonArray{x, y}}};
}

} // namespace

int sheetDrawnPicksTests() {
  // The tools whose clicks take what is drawn on the sheet.
  CHECK(takesDrawnPicks(QStringLiteral("drawing.dimension"), QString()));
  CHECK(takesDrawnPicks(QStringLiteral("drawing.dimension"), QStringLiteral("auto")));
  CHECK(takesDrawnPicks(QStringLiteral("drawing.dimension"), QStringLiteral("diameter")));
  CHECK(!takesDrawnPicks(QStringLiteral("drawing.dimension"), QStringLiteral("parallel_to_edge")));
  CHECK(!takesDrawnPicks(QStringLiteral("drawing.dimension"), QStringLiteral("perpendicular_to_edge")));
  CHECK(!takesDrawnPicks(QStringLiteral("drawing.dimension"), QStringLiteral("tangent_near")));
  CHECK(!takesDrawnPicks(QStringLiteral("drawing.dimension"), QStringLiteral("tangent_far")));
  CHECK(takesDrawnPicks(QStringLiteral("drawing.centerline"), QString()));
  CHECK(takesDrawnPicks(QStringLiteral("drawing.center_mark"), QString()));
  // A note's and a balloon's arrow too (mitcad#5682); not a hole callout's
  // or a datum label's, which are of the model's faces and holes.
  CHECK(takesDrawnPicks(QStringLiteral("drawing.note"), QString()));
  CHECK(takesDrawnPicks(QStringLiteral("drawing.balloon"), QString()));
  CHECK(!takesDrawnPicks(QStringLiteral("drawing.hole_callout"), QString()));
  CHECK(!takesDrawnPicks(QStringLiteral("drawing.datum"), QString()));

  // The place clicks that snap to what is drawn (mitcad#5682): Text's and
  // Custom Table's and Inspection Table's always, a table's once its view
  // is picked; not a view's, a hatch's, a fiducial's or a section's depth.
  CHECK(placeSnapsToDrawn(QStringLiteral("drawing.text"), false));
  CHECK(placeSnapsToDrawn(QStringLiteral("drawing.custom_table"), false));
  CHECK(placeSnapsToDrawn(QStringLiteral("drawing.inspection_table"), false));
  CHECK(placeSnapsToDrawn(QStringLiteral("drawing.notebook_page"), false));
  CHECK(placeSnapsToDrawn(QStringLiteral("drawing.parameter_table"), false));
  CHECK(!placeSnapsToDrawn(QStringLiteral("drawing.fiducial"), true));
  CHECK(!placeSnapsToDrawn(QStringLiteral("drawing.hole_table"), false));
  CHECK(placeSnapsToDrawn(QStringLiteral("drawing.hole_table"), true));
  CHECK(placeSnapsToDrawn(QStringLiteral("drawing.parts_list"), true));
  CHECK(placeSnapsToDrawn(QStringLiteral("drawing.bend_table"), true));
  CHECK(!placeSnapsToDrawn(QStringLiteral("drawing.base_view"), false));
  CHECK(!placeSnapsToDrawn(QStringLiteral("drawing.hatch"), false));
  CHECK(!placeSnapsToDrawn(QStringLiteral("drawing.section_view"), true));
  CHECK(!placeSnapsToDrawn(QStringLiteral("drawing.note"), true));
  // The point a place snaps to: a drawn answer's, not a view's.
  const std::optional<QPointF> corner =
      drawnSnapPoint(drawnAnswer(QStringLiteral("end"), QStringLiteral("line"), 60.0, 50.0));
  CHECK(corner.has_value() && *corner == QPointF(60.0, 50.0));
  CHECK(!drawnSnapPoint(viewAnswer(60.0, 50.0)).has_value());
  CHECK(!drawnSnapPoint(QJsonObject{{QStringLiteral("view"), 0}, {QStringLiteral("pick"), QJsonValue()}}).has_value());

  // A drawn answer: view 0 and a pick naming a drawn item.
  CHECK(isDrawnAnswer(drawnAnswer(QStringLiteral("end"), QStringLiteral("line"), 1, 2)));
  CHECK(!isDrawnAnswer(viewAnswer(1, 2)));
  CHECK(!isDrawnAnswer(QJsonObject{{QStringLiteral("view"), 0}, {QStringLiteral("pick"), QJsonValue()}}));
  const QJsonObject drawnPick{{QStringLiteral("item"), 4}, {QStringLiteral("point"), QStringLiteral("start")}};
  CHECK(allDrawnPicks(QJsonArray{drawnPick, QJsonObject{{QStringLiteral("item"), 5}}}));
  CHECK(!allDrawnPicks(QJsonArray{}));
  CHECK(!allDrawnPicks(QJsonArray{drawnPick, viewAnswer(0, 0).value(QStringLiteral("pick"))}));

  // The hover's words of each kind of target.
  CHECK(drawnPickWords(drawnAnswer(QStringLiteral("end"), QStringLiteral("line"), 0, 0)) ==
        QStringLiteral("End of Line on Sheet"));
  CHECK(drawnPickWords(drawnAnswer(QStringLiteral("end"), QStringLiteral("arc"), 0, 0)) ==
        QStringLiteral("End of Arc on Sheet"));
  CHECK(drawnPickWords(drawnAnswer(QStringLiteral("middle"), QStringLiteral("line"), 0, 0)) ==
        QStringLiteral("Midpoint of Line on Sheet"));
  CHECK(drawnPickWords(drawnAnswer(QStringLiteral("center"), QStringLiteral("circle"), 0, 0)) ==
        QStringLiteral("Center of Circle on Sheet"));
  CHECK(drawnPickWords(drawnAnswer(QStringLiteral("center"), QStringLiteral("arc"), 0, 0)) ==
        QStringLiteral("Center of Arc on Sheet"));
  CHECK(drawnPickWords(drawnAnswer(QStringLiteral("quadrant"), QStringLiteral("circle"), 0, 0)) ==
        QStringLiteral("Quadrant of Circle on Sheet"));
  CHECK(drawnPickWords(drawnAnswer(QStringLiteral("intersection"), QStringLiteral("line"), 0, 0)) ==
        QStringLiteral("Intersection on Sheet"));
  CHECK(drawnPickWords(drawnAnswer(QStringLiteral("nearest"), QStringLiteral("circle"), 0, 0)) ==
        QStringLiteral("Point on Circle on Sheet"));
  CHECK(drawnPickWords(drawnAnswer(QStringLiteral("line"), QStringLiteral("line"), 0, 0)) ==
        QStringLiteral("Line on Sheet"));
  CHECK(drawnPickWords(drawnAnswer(QStringLiteral("circle"), QStringLiteral("circle"), 0, 0)) ==
        QStringLiteral("Circle on Sheet"));
  CHECK(drawnPickWords(drawnAnswer(QStringLiteral("arc"), QStringLiteral("arc"), 0, 0)) ==
        QStringLiteral("Arc on Sheet"));

  // The nearer snap: the view's on a tie, either alone, neither.
  const QPointF at(10.0, 10.0);
  CHECK(nearerSnap(viewAnswer(11, 10), drawnAnswer(QStringLiteral("end"), QStringLiteral("line"), 10.5, 10), at) ==
        1);
  CHECK(nearerSnap(viewAnswer(10.2, 10), drawnAnswer(QStringLiteral("end"), QStringLiteral("line"), 11, 10), at) ==
        0);
  CHECK(nearerSnap(viewAnswer(11, 10), drawnAnswer(QStringLiteral("end"), QStringLiteral("line"), 9, 10), at) == 0);
  CHECK(nearerSnap(QJsonObject(), drawnAnswer(QStringLiteral("end"), QStringLiteral("line"), 9, 10), at) == 1);
  CHECK(nearerSnap(viewAnswer(11, 10), QJsonObject(), at) == 0);
  CHECK(nearerSnap(QJsonObject(), QJsonObject(), at) == -1);
  CHECK(nearerSnap(QJsonObject{{QStringLiteral("pick"), QJsonValue()}}, QJsonObject(), at) == -1);

  // The Dimension tool's command of drawn picks: no view, its picks as
  // the model gave them, placed; the workspace names the sheet.
  const DrawingToolDef* dimension = drawingTool(QStringLiteral("drawing.dimension"));
  const DrawingToolDef* centerline = drawingTool(QStringLiteral("drawing.centerline"));
  CHECK(dimension != nullptr && centerline != nullptr);
  if (dimension == nullptr || centerline == nullptr) {
    return failures;
  }
  const QHash<QString, QString> none;
  ToolPicks onSheet;
  onSheet.view = 0;
  onSheet.picks.append(QJsonObject{{QStringLiteral("item"), 3}});
  onSheet.points = {QPointF(60.0, 40.0)};
  QJsonObject command = dimension->command(QStringLiteral("D1"), 0, onSheet, none);
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_annotation"));
  CHECK(!command.contains(QStringLiteral("view")));
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("dimension"));
  CHECK(command.value(QStringLiteral("picks")).toArray() == onSheet.picks);
  CHECK(command.value(QStringLiteral("at")).toArray() == (QJsonArray{60.0, 40.0}));
  // A view's pick with no view still makes nothing.
  ToolPicks noView;
  noView.picks.append(viewAnswer(0, 0).value(QStringLiteral("pick")));
  noView.points = {QPointF(60.0, 40.0)};
  CHECK(dimension->command(QStringLiteral("D1"), 0, noView, none).isEmpty());
  // Centerline between two lines drawn on the sheet.
  ToolPicks twoLines;
  twoLines.picks = QJsonArray{QJsonObject{{QStringLiteral("item"), 3}}, QJsonObject{{QStringLiteral("item"), 5}}};
  command = centerline->command(QStringLiteral("D1"), 0, twoLines, none);
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("centerline"));
  CHECK(!command.contains(QStringLiteral("view")));

  // A note and a balloon on a drawn rectangle's corner (mitcad#5682): no
  // view, the corner's pick, the text's or the circle's place.
  const DrawingToolDef* note = drawingTool(QStringLiteral("drawing.note"));
  const DrawingToolDef* balloon = drawingTool(QStringLiteral("drawing.balloon"));
  CHECK(note != nullptr && balloon != nullptr);
  if (note == nullptr || balloon == nullptr) {
    return failures;
  }
  ToolPicks onCorner;
  onCorner.view = 0;
  onCorner.picks.append(QJsonObject{{QStringLiteral("item"), 4}, {QStringLiteral("point"), QStringLiteral("end")}});
  onCorner.points = {QPointF(72.0, 62.0)};
  QHash<QString, QString> noteText;
  noteText.insert(QStringLiteral("text"), QStringLiteral("CHECK"));
  command = note->command(QStringLiteral("D1"), 0, onCorner, noteText);
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("note"));
  CHECK(!command.contains(QStringLiteral("view")));
  CHECK(command.value(QStringLiteral("text")).toString() == QStringLiteral("CHECK"));
  CHECK(command.value(QStringLiteral("picks")).toArray() == onCorner.picks);
  CHECK(command.value(QStringLiteral("at")).toArray() == (QJsonArray{72.0, 62.0}));
  command = balloon->command(QStringLiteral("D1"), 0, onCorner, none);
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("balloon"));
  CHECK(!command.contains(QStringLiteral("view")));
  CHECK(command.value(QStringLiteral("picks")).toArray() == onCorner.picks);
  // Without its placing click, nothing yet.
  ToolPicks unplaced = onCorner;
  unplaced.points.clear();
  CHECK(balloon->command(QStringLiteral("D1"), 0, unplaced, none).isEmpty());
  return failures;
}

MITCAD_UNIT_TEST(sheetDrawnPicksTests);
