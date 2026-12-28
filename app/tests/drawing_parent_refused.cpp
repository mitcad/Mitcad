// SPDX-License-Identifier: MIT
// A tool's first click on a view it makes no view from (mitcad#6960:
// DrawingSheetView::setParentRefused) on the sheet view: Section, Projected
// and Auxiliary View ask at the press and pick nothing there, neither by the
// click nor by a drag out of the view; another view is picked as before, and
// a view that takes a detail is not asked again after the first click.
// Which views show the drafting: showsModelSpace (ViewName.hpp).
#include <cstdio>
#include <optional>

#include <QApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QLineF>
#include <QMouseEvent>
#include <QPointF>
#include <QVector>

#include "UnitTests.hpp"
#include "drawings/DrawingSheetView.hpp"
#include "drawings/ViewName.hpp"

namespace {

int failures = 0;

void check(bool ok, const char* what, int line) {
  if (!ok) {
    std::fprintf(stderr, "drawing_parent_refused.cpp:%d: check failed: %s\n", line, what);
    ++failures;
  }
}

#define CHECK(expr) check(static_cast<bool>(expr), #expr, __LINE__)

QJsonArray corners(double left, double bottom, double right, double top) {
  return QJsonArray{QJsonArray{left, bottom}, QJsonArray{right, top}};
}

// A view of the design (1) and beside it a model space view (2).
QJsonObject sheetWithViews() {
  const QJsonObject design{{QStringLiteral("id"), 1},
                           {QStringLiteral("type"), QStringLiteral("base")},
                           {QStringLiteral("box"), corners(20.0, 20.0, 80.0, 80.0)}};
  const QJsonObject window{{QStringLiteral("type"), QStringLiteral("model_space")}};
  const QJsonObject drafting{{QStringLiteral("id"), 2},
                             {QStringLiteral("type"), QStringLiteral("base")},
                             {QStringLiteral("subject"), window},
                             {QStringLiteral("box"), corners(120.0, 20.0, 180.0, 80.0)}};
  return {{QStringLiteral("width"), 297.0},
          {QStringLiteral("height"), 210.0},
          {QStringLiteral("views"), QJsonArray{design, drafting}},
          {QStringLiteral("annotations"), QJsonArray()},
          {QStringLiteral("groups"), QJsonArray()}};
}

void mouse(QWidget& widget, QEvent::Type type, const QPointF& at, Qt::MouseButton button, Qt::MouseButtons buttons) {
  QMouseEvent event(type, at, widget.mapToGlobal(at), button, buttons, Qt::NoModifier);
  QApplication::sendEvent(&widget, &event);
}

// Pressed at `from` and let go at `to`, both on the sheet.
void drag(mitcad::drawings::DrawingSheetView& sheet, const QPointF& from, const QPointF& to) {
  mouse(sheet, QEvent::MouseMove, sheet.toWidget(from), Qt::NoButton, Qt::NoButton);
  mouse(sheet, QEvent::MouseButtonPress, sheet.toWidget(from), Qt::LeftButton, Qt::LeftButton);
  if (from != to) {
    mouse(sheet, QEvent::MouseMove, sheet.toWidget(to), Qt::NoButton, Qt::LeftButton);
  }
  mouse(sheet, QEvent::MouseButtonRelease, sheet.toWidget(to), Qt::LeftButton, Qt::NoButton);
}

void click(mitcad::drawings::DrawingSheetView& sheet, const QPointF& at) { drag(sheet, at, at); }

} // namespace

int drawingParentRefusedTests() {
  using namespace mitcad::drawings;
  failures = 0;

  // A model space view and a detail of one show the drafting.
  CHECK(!showsModelSpace(QJsonObject{{QStringLiteral("type"), QStringLiteral("detail")}}));
  CHECK(showsModelSpace(
      QJsonObject{{QStringLiteral("type"), QStringLiteral("detail")}, {QStringLiteral("model_space"), true}}));

  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  sheet.setSheet(sheetWithViews());
  QVector<ToolPicks> got;
  QObject::connect(&sheet, &DrawingSheetView::picked, &sheet, [&got](const ToolPicks& picks) { got.append(picks); });
  QVector<int> asked;
  sheet.setParentRefused([&](int view) {
    asked.append(view);
    return showsModelSpace(sheet.view(view)->json);
  });
  int edges = 0;
  sheet.setEdgeLine([&edges](int, const QPointF& at) -> std::optional<QLineF> {
    ++edges;
    return QLineF(at, at + QPointF(10.0, 0.0));
  });

  const QPointF onDesign(50.0, 50.0);
  const QPointF onDrafting(150.0, 50.0);
  const QPointF blank(220.0, 150.0);

  // Section View: the line does not start on the model space view; its next
  // clicks there start none either.
  sheet.setPick(SheetPick::Line, true);
  click(sheet, onDrafting);
  click(sheet, onDrafting + QPointF(10.0, 0.0));
  click(sheet, blank);
  CHECK(got.isEmpty());
  CHECK(asked == QVector<int>({2, 2}));
  // On the view of the design as before: two points, then the place, which
  // may lie on any view.
  asked.clear();
  click(sheet, onDesign);
  click(sheet, onDesign + QPointF(15.0, 0.0));
  click(sheet, onDrafting);
  CHECK(asked == QVector<int>({1}));
  CHECK(got.size() == 1 && got.first().view == 1 && got.first().points.size() == 3);

  // Projected View: neither a click nor a drag out of it takes it.
  got.clear();
  sheet.setPick(SheetPick::OutOfView, false);
  click(sheet, onDrafting);
  click(sheet, blank);
  drag(sheet, onDrafting, blank);
  CHECK(got.isEmpty());
  drag(sheet, onDesign, blank);
  CHECK(got.size() == 1 && got.first().view == 1);

  // Auxiliary View: no edge is asked of it.
  got.clear();
  sheet.setPick(SheetPick::EdgeThenPlace, true);
  click(sheet, onDrafting);
  click(sheet, blank);
  CHECK(got.isEmpty());
  CHECK(edges == 0);
  click(sheet, onDesign);
  click(sheet, blank);
  CHECK(edges == 1);
  CHECK(got.size() == 1 && got.first().view == 1);
  return failures;
}

MITCAD_UNIT_TEST(drawingParentRefusedTests);
