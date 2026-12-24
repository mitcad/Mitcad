// SPDX-License-Identifier: MIT
// Snap to Grid for a new view's placing click, a viewing arrow's drag and
// Auxiliary View's edge hover (mitcad#5970) on Qt's offscreen platform:
// - Base View's preview (setViewPlacingPreview, mitcad#5931) lands on the
//   grid point nearest the pointer (viewLanding, where the landing cross is
//   drawn); Shift or Alt, no grid in the answer or a revolved
//   cross-section: no landing; the click itself is as before (the model
//   snaps it);
// - Projected View's lands on the grid along its parent's line, and not
//   over a view;
// - Auxiliary View asks what is under the pointer before its first click
//   (hoverRequested) without asking for the edge (the edge's question is
//   the click's, whose status says what to click), and its place click
//   lands on the grid once the edge is clicked;
// - a viewing arrow dragged moves by what the arrow snap answers, stays
//   when that is nothing, and moves as dragged with Shift at the release.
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
#include <QRectF>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_grid_place.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonArray xy(double x, double y) { return QJsonArray{x, y}; }

// An array holding one array (not QJsonArray{inner}, which MSVC takes as a
// copy of the inner one).
QJsonArray oneOf(const QJsonArray& inner) {
  QJsonArray outer;
  outer.append(inner);
  return outer;
}

QJsonArray corners(double x0, double y0, double x1, double y1) {
  QJsonArray box;
  box.append(xy(x0, y0));
  box.append(xy(x1, y1));
  return box;
}

// The parent's straight edge (sheet mm): its slanted right side.
const QLineF kEdge(50.0, 30.0, 60.0, 20.0);
// The auxiliary view's arrow on its parent: its tip and its way out.
const QPointF kTip(62.0, 32.0);
const QPointF kOut(0.6, 0.8);

// A sheet with a base view (1) and an auxiliary view (2) of it, whose
// viewing arrow stands beside the base view's slanted side.
QJsonObject sheetWithViews() {
  QJsonArray views;
  views.append(QJsonObject{{QStringLiteral("id"), 1},
                           {QStringLiteral("type"), QStringLiteral("base")},
                           {QStringLiteral("box"), corners(20.0, 10.0, 60.0, 30.0)}});
  views.append(QJsonObject{
      {QStringLiteral("id"), 2},
      {QStringLiteral("type"), QStringLiteral("auxiliary")},
      {QStringLiteral("parent"), 1},
      {QStringLiteral("letter"), QStringLiteral("A")},
      {QStringLiteral("label"), QStringLiteral("VIEW A")},
      {QStringLiteral("box"), corners(80.0, 40.0, 110.0, 70.0)},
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

void mouse(QWidget& widget, QEvent::Type type, const QPointF& at, Qt::MouseButton button, Qt::MouseButtons buttons,
           Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  QMouseEvent event(type, at, widget.mapToGlobal(at), button, buttons, modifiers);
  QApplication::sendEvent(&widget, &event);
}

void move(mitcad::drawings::DrawingSheetView& sheet, const QPointF& at,
          Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  mouse(sheet, QEvent::MouseMove, sheet.toWidget(at), Qt::NoButton, Qt::NoButton, modifiers);
}

void click(mitcad::drawings::DrawingSheetView& sheet, const QPointF& at) {
  const QPointF widget = sheet.toWidget(at);
  mouse(sheet, QEvent::MouseMove, widget, Qt::NoButton, Qt::NoButton);
  mouse(sheet, QEvent::MouseButtonPress, widget, Qt::LeftButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseButtonRelease, widget, Qt::LeftButton, Qt::NoButton);
}

// The selected auxiliary view's arrow dragged out by `by` mm, Shift held
// from the second move on when asked.
void dragArrow(mitcad::drawings::DrawingSheetView& sheet, double by, bool shift) {
  const Qt::KeyboardModifiers held = shift ? Qt::ShiftModifier : Qt::NoModifier;
  const QPointF to = kTip + kOut * by;
  mouse(sheet, QEvent::MouseButtonPress, sheet.toWidget(kTip), Qt::LeftButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseMove, sheet.toWidget(kTip + kOut * (by / 2.0)), Qt::NoButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseMove, sheet.toWidget(to), Qt::NoButton, Qt::LeftButton, held);
  mouse(sheet, QEvent::MouseButtonRelease, sheet.toWidget(to), Qt::LeftButton, Qt::NoButton, held);
}

bool samePoint(const QPointF& a, const QPointF& b) { return std::abs(a.x() - b.x()) < 1e-6 && std::abs(a.y() - b.y()) < 1e-6; }

bool landsAt(const std::optional<QPointF>& landing, const QPointF& at) {
  return landing.has_value() && samePoint(*landing, at);
}

// A preview as the model answers it for a click at `place` on the 5 mm
// grid: its box 30 x 20 mm about the place.
mitcad::drawings::ViewPlacingPreview previewAt(const QPointF& place,
                                               mitcad::drawings::ViewPlacingPreview::Motion motion,
                                               const QPointF& along = QPointF()) {
  mitcad::drawings::ViewPlacingPreview preview;
  preview.type = QStringLiteral("base");
  preview.view = 3;
  preview.place = place;
  preview.box = QRectF(place - QPointF(15.0, 10.0), QSizeF(30.0, 20.0));
  preview.scale = 1.0;
  preview.grid = 5.0;
  preview.motion = motion;
  preview.along = along;
  return preview;
}

} // namespace

int drawingGridPlaceTests() {
  using namespace mitcad::drawings;
  failures = 0;

  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  sheet.setSheet(sheetWithViews());
  QVector<ToolPicks> got;
  QObject::connect(&sheet, &DrawingSheetView::picked, &sheet, [&got](const ToolPicks& picks) { got.append(picks); });

  // 1. Base View (a Point pick): its preview lands on the grid point
  //    nearest the pointer.
  sheet.setPick(SheetPick::Point, false);
  const QPointF beside(200.3, 151.7);
  move(sheet, beside);
  CHECK(!sheet.viewLanding(false));
  sheet.setViewPlacingPreview(previewAt(beside, ViewPlacingPreview::Motion::Free));
  CHECK(landsAt(sheet.viewLanding(false), QPointF(200.0, 150.0)));
  move(sheet, QPointF(203.1, 147.4));
  CHECK(landsAt(sheet.viewLanding(false), QPointF(205.0, 145.0)));
  // Shift or Alt: where it is clicked, no landing.
  CHECK(!sheet.viewLanding(true));
  // Snap to Grid off (no grid in the answer) or a revolved cross-section
  // (it stays on its line): no landing.
  ViewPlacingPreview off = previewAt(beside, ViewPlacingPreview::Motion::Free);
  off.grid = 0.0;
  sheet.setViewPlacingPreview(off);
  CHECK(!sheet.viewLanding(false));
  sheet.setViewPlacingPreview(previewAt(beside, ViewPlacingPreview::Motion::Fixed));
  CHECK(!sheet.viewLanding(false));
  // The click is as before: where it is clicked, the model snaps it.
  click(sheet, beside);
  CHECK(got.size() == 1);
  if (got.size() == 1) {
    CHECK(got.first().points.size() == 1 && samePoint(got.first().points.first(), beside));
  }

  // 2. Projected View from view 1, kept in line with it: on the grid along
  //    its line through the answer's place; over a view no landing.
  sheet.setPick(SheetPick::OutOfView, false);
  sheet.setParentView(1);
  move(sheet, QPointF(152.6, 23.4));
  sheet.setViewPlacingPreview(
      previewAt(QPointF(150.0, 20.0), ViewPlacingPreview::Motion::Along, QPointF(1.0, 0.0)));
  CHECK(landsAt(sheet.viewLanding(false), QPointF(155.0, 20.0)));
  move(sheet, QPointF(40.0, 20.0));
  CHECK(!sheet.viewLanding(false));

  // 3. Auxiliary View: before its first click the pointer over a view asks
  //    what is under it, never the edge itself; after the edge's click its
  //    place click lands on the grid.
  int edgeAsked = 0;
  sheet.setEdgeLine([&edgeAsked](int view, const QPointF& at) -> std::optional<QLineF> {
    ++edgeAsked;
    const QPointF d = kEdge.p2() - kEdge.p1();
    const QPointF v = at - kEdge.p1();
    const double across = std::abs(d.x() * v.y() - d.y() * v.x()) / kEdge.length();
    if (view == 1 && across < 1.0) {
      return kEdge;
    }
    return std::nullopt;
  });
  int hovers = 0;
  int hoverView = -2;
  QObject::connect(&sheet, &DrawingSheetView::hoverRequested, &sheet, [&hovers, &hoverView](int view, QPointF) {
    ++hovers;
    hoverView = view;
  });
  sheet.setPick(SheetPick::EdgeThenPlace, true);
  move(sheet, kEdge.center());
  CHECK(hovers >= 1 && hoverView == 1);
  CHECK(edgeAsked == 0);
  CHECK(!sheet.viewLanding(false));
  click(sheet, kEdge.center());
  CHECK(edgeAsked == 1 && sheet.isPlacing());
  const QPointF place(151.2, 118.9);
  move(sheet, place);
  const std::optional<ToolPicks> placing = sheet.placingViewPicks();
  CHECK(placing && placing->view == 1 && placing->points.size() == 2 && samePoint(placing->points.last(), place));
  sheet.setViewPlacingPreview(previewAt(place, ViewPlacingPreview::Motion::Free));
  CHECK(landsAt(sheet.viewLanding(false), QPointF(150.0, 120.0)));
  sheet.cancelPicks();

  // 4. The auxiliary view's arrow with the grid's 5 mm steps.
  sheet.setPick(SheetPick::None);
  sheet.selectView(2);
  int snapsAsked = 0;
  sheet.setArrowSnap([&snapsAsked](int view, int end, double by) -> std::optional<double> {
    ++snapsAsked;
    if (view != 2 || end != 0) {
      return std::nullopt;
    }
    return std::round(by / 5.0) * 5.0;
  });
  int arrowMoves = 0;
  double movedBy = 0.0;
  QObject::connect(&sheet, &DrawingSheetView::sectionArrowMoved, &sheet, [&](int id, int end, double by) {
    ++arrowMoves;
    movedBy = by;
    CHECK(id == 2 && end == 0);
  });
  // 7.3 mm out: 5 mm, one step.
  dragArrow(sheet, 7.3, false);
  CHECK(snapsAsked > 0);
  CHECK(arrowMoves == 1 && std::abs(movedBy - 5.0) < 1e-6);
  CHECK(sheet.arrowSnapped());
  // 2.1 mm: less than half a step, it stays.
  dragArrow(sheet, 2.1, false);
  CHECK(arrowMoves == 1);
  // Shift at the release: as dragged.
  dragArrow(sheet, 7.3, true);
  CHECK(arrowMoves == 2 && std::abs(movedBy - 7.3) < 0.2);
  CHECK(!sheet.arrowSnapped());
  return failures;
}

MITCAD_UNIT_TEST(drawingGridPlaceTests);
