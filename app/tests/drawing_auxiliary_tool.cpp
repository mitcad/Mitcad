// SPDX-License-Identifier: MIT
// Auxiliary View (mitcad#5184) on Qt's offscreen platform: the tool sits in
// the Drawing tab's Create group after Projected View and Command Search
// finds it by "auxiliary", "inclined" and "true shape". Its first click
// takes a straight edge of a view (the workspace finds it); a click where
// no straight edge is waits for another; the second click places the
// view, and the picks become add_drawing_view's auxiliary command. A
// selected auxiliary view's viewing arrow on its parent is dragged along
// its line of sight as a section arrow is.
#include "UnitTests.hpp"
#include "drawings/DrawingSheetView.hpp"
#include "drawings/DrawingTools.hpp"

#include <cmath>
#include <cstdio>
#include <optional>

#include <QApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QLineF>
#include <QMouseEvent>
#include <QPointF>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_auxiliary_tool.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonArray xy(double x, double y) { return QJsonArray{x, y}; }

// An array holding one array. Not QJsonArray{inner}: with a single element
// of its own type, MSVC takes the braces as a copy of the inner array (the
// view's arrow end read as two numbers at the sheet's origin, the 0.93.0
// Windows gate), GCC and Clang as an array of one.
QJsonArray oneOf(const QJsonArray& inner) {
  QJsonArray outer;
  outer.append(inner);
  return outer;
}

// The parent's straight edge (sheet mm): its slanted right side.
const QLineF kEdge(50.0, 30.0, 60.0, 20.0);
// The auxiliary view's arrow on its parent: its tip and its way out.
const QPointF kTip(62.0, 32.0);
const QPointF kOut(0.6, 0.8);

// A sheet with a base view (1) and an auxiliary view (2) of it, whose
// viewing arrow stands beside the base view's slanted side.
QJsonObject sheetWithViews() {
  QJsonArray baseBox;
  baseBox.append(xy(20.0, 10.0));
  baseBox.append(xy(60.0, 30.0));
  QJsonArray auxBox;
  auxBox.append(xy(80.0, 40.0));
  auxBox.append(xy(110.0, 70.0));
  QJsonArray letterBox;
  letterBox.append(xy(70.0, 44.0));
  letterBox.append(xy(73.0, 48.0));
  QJsonArray views;
  views.append(QJsonObject{{QStringLiteral("id"), 1}, {QStringLiteral("type"), QStringLiteral("base")},
                           {QStringLiteral("box"), baseBox}});
  views.append(QJsonObject{
      {QStringLiteral("id"), 2},
      {QStringLiteral("type"), QStringLiteral("auxiliary")},
      {QStringLiteral("parent"), 1},
      {QStringLiteral("letter"), QStringLiteral("A")},
      {QStringLiteral("label"), QStringLiteral("VIEW A")},
      {QStringLiteral("box"), auxBox},
      {QStringLiteral("letter_boxes"), oneOf(letterBox)},
      {QStringLiteral("cut_line"), QJsonObject{{QStringLiteral("kind"), QStringLiteral("view_arrow")},
                                               {QStringLiteral("corners"), QJsonArray()},
                                               {QStringLiteral("ends"), oneOf(xy(kTip.x(), kTip.y()))},
                                               {QStringLiteral("outward"), oneOf(xy(kOut.x(), kOut.y()))}}}});
  return {{QStringLiteral("width"), 297.0},
          {QStringLiteral("height"), 210.0},
          {QStringLiteral("views"), views},
          {QStringLiteral("annotations"), QJsonArray()},
          {QStringLiteral("groups"), QJsonArray()}};
}

void mouse(QWidget& widget, QEvent::Type type, const QPointF& at, Qt::MouseButton button, Qt::MouseButtons buttons) {
  QMouseEvent event(type, at, widget.mapToGlobal(at), button, buttons, Qt::NoModifier);
  QApplication::sendEvent(&widget, &event);
}

void click(mitcad::drawings::DrawingSheetView& sheet, const QPointF& at) {
  const QPointF widget = sheet.toWidget(at);
  mouse(sheet, QEvent::MouseMove, widget, Qt::NoButton, Qt::NoButton);
  mouse(sheet, QEvent::MouseButtonPress, widget, Qt::LeftButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseButtonRelease, widget, Qt::LeftButton, Qt::NoButton);
}

} // namespace

int drawingAuxiliaryToolTests() {
  using namespace mitcad::drawings;
  failures = 0;

  // The tool: after Projected View in Create, its hint, its place's hint
  // and Command Search's words.
  const DrawingToolDef* tool = drawingTool(QStringLiteral("drawing.auxiliary_view"));
  CHECK(tool != nullptr);
  if (tool == nullptr) {
    return failures;
  }
  CHECK(tool->name == QStringLiteral("Auxiliary View"));
  CHECK(tool->pick == SheetPick::EdgeThenPlace && tool->place && !tool->iconOnly);
  CHECK(tool->hint == QStringLiteral("Click a straight edge on a view, then where the auxiliary view goes"));
  CHECK(toolGroup(*tool) == 0);
  QStringList order;
  for (const DrawingToolDef& each : drawingTools()) {
    order << each.id;
  }
  CHECK(order.indexOf(QStringLiteral("drawing.auxiliary_view")) ==
        order.indexOf(QStringLiteral("drawing.projected_view")) + 1);
  const QStringList words = toolKeywords(QStringLiteral("drawing.auxiliary_view"));
  CHECK(words.contains(QStringLiteral("auxiliary")) && words.contains(QStringLiteral("inclined")) &&
        words.contains(QStringLiteral("true shape")));

  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  sheet.setSheet(sheetWithViews());
  // The workspace's part: the straight edge under a click on view 1, near
  // its slanted side only.
  int asked = 0;
  sheet.setEdgeLine([&asked](int view, const QPointF& at) -> std::optional<QLineF> {
    ++asked;
    const QPointF d = kEdge.p2() - kEdge.p1();
    const QPointF v = at - kEdge.p1();
    const double across = std::abs(d.x() * v.y() - d.y() * v.x()) / kEdge.length();
    if (view == 1 && across < 1.0) {
      return kEdge;
    }
    return std::nullopt;
  });
  QVector<ToolPicks> got;
  QObject::connect(&sheet, &DrawingSheetView::picked, &sheet, [&got](const ToolPicks& picks) { got.append(picks); });
  sheet.setPick(SheetPick::EdgeThenPlace, true);

  // 1. Beside every view: nothing asked, nothing picked.
  click(sheet, QPointF(200.0, 150.0));
  CHECK(asked == 0 && got.isEmpty());
  // 2. On the view but on no straight edge: asked, refused, still waiting
  //    for the edge (the workspace's status says "Click a straight edge").
  click(sheet, QPointF(30.0, 15.0));
  CHECK(asked == 1 && got.isEmpty());
  // 3. On the slanted side, then where the view goes: one pick of view 1,
  //    the edge's click first and the place second.
  const QPointF onEdge = kEdge.center();
  click(sheet, onEdge);
  CHECK(asked == 2 && got.isEmpty());
  const QPointF place(120.0, 80.0);
  click(sheet, place);
  CHECK(got.size() == 1);
  if (got.size() == 1) {
    const ToolPicks& picks = got.first();
    CHECK(picks.view == 1 && picks.points.size() == 2);
    const QJsonObject command = tool->command(QStringLiteral("D1"), 0, picks, {});
    CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_view"));
    CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("auxiliary"));
    CHECK(command.value(QStringLiteral("parent")).toInt() == 1);
    const QJsonArray edge = command.value(QStringLiteral("edge")).toArray();
    const QJsonArray at = command.value(QStringLiteral("at")).toArray();
    CHECK(edge.size() == 2 && std::abs(edge.at(0).toDouble() - onEdge.x()) < 0.1 &&
          std::abs(edge.at(1).toDouble() - onEdge.y()) < 0.1);
    CHECK(at.size() == 2 && std::abs(at.at(0).toDouble() - place.x()) < 0.1 &&
          std::abs(at.at(1).toDouble() - place.y()) < 0.1);
    CHECK(!command.contains(QStringLiteral("letter")));
    const QJsonObject lettered =
        tool->command(QStringLiteral("D1"), 0, picks, {{QStringLiteral("letter"), QStringLiteral(" K ")}});
    CHECK(lettered.value(QStringLiteral("letter")).toString() == QStringLiteral("K"));
  }
  // Nothing without the place.
  ToolPicks edgeOnly;
  edgeOnly.view = 1;
  edgeOnly.points = {onEdge};
  CHECK(tool->command(QStringLiteral("D1"), 0, edgeOnly, {}).isEmpty());

  // 4. The selected auxiliary view's arrow dragged out along its line of
  //    sight by 5 mm: arrow 0 moved by 5.
  sheet.setPick(SheetPick::None);
  sheet.selectView(2);
  int arrowMoves = 0;
  int movedEnd = -1;
  double movedBy = 0.0;
  QObject::connect(&sheet, &DrawingSheetView::sectionArrowMoved, &sheet, [&](int id, int end, double by) {
    ++arrowMoves;
    movedEnd = end;
    movedBy = by;
    CHECK(id == 2);
  });
  const QPointF to = kTip + kOut * 5.0;
  mouse(sheet, QEvent::MouseButtonPress, sheet.toWidget(kTip), Qt::LeftButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseMove, sheet.toWidget(kTip + kOut * 2.5), Qt::NoButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseMove, sheet.toWidget(to), Qt::NoButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseButtonRelease, sheet.toWidget(to), Qt::LeftButton, Qt::NoButton);
  CHECK(arrowMoves == 1 && movedEnd == 0);
  CHECK(std::abs(movedBy - 5.0) < 0.2);
  return failures;
}

MITCAD_UNIT_TEST(drawingAuxiliaryToolTests);
