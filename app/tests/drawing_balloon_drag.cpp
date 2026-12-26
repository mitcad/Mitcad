// SPDX-License-Identifier: MIT
// A balloon dragged on a drawing's sheet (mitcad#4620) on Qt's offscreen
// platform: while the pointer is held, the sheet draws the model's preview
// of it (its circle, number and leader where the drop puts it) in place of
// the saved balloon and without an outline box, at any zoom; Esc puts the
// saved balloon back, its preview gone, and the release then moves
// nothing; a drag released commits one move.
#include "UnitTests.hpp"
#include "drawings/DrawingSheetView.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <QApplication>
#include <QColor>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPointF>
#include <QRectF>
#include <QWheelEvent>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_balloon_drag.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonArray xy(double x, double y) { return QJsonArray{x, y}; }

constexpr double kRadius = 4.0;
const QPointF kCenter(150.0, 120.0);
const QPointF kTip(110.0, 100.0);

// A balloon's group as the model draws it: its circle at `center`, its
// number in it, its leader from the rim to the arrow at kTip.
QJsonObject balloonGroup(const QPointF& center) {
  const QPointF towards = kTip - center;
  const double length = std::hypot(towards.x(), towards.y());
  const QPointF rim = center + towards * (kRadius / length);
  const QPointF along = towards / length;
  const QPointF across(-along.y(), along.x());
  const QPointF back = kTip - along * 3.0;
  QJsonArray arrow;
  arrow.append(xy(kTip.x(), kTip.y()));
  arrow.append(xy(back.x() + across.x() * 0.6, back.y() + across.y() * 0.6));
  arrow.append(xy(back.x() - across.x() * 0.6, back.y() - across.y() * 0.6));
  QJsonArray items;
  items.append(QJsonObject{{QStringLiteral("arc"),
                            QJsonObject{{QStringLiteral("center"), xy(center.x(), center.y())},
                                        {QStringLiteral("radius"), kRadius},
                                        {QStringLiteral("start"), 0.0},
                                        {QStringLiteral("end"), 2.0 * 3.14159265358979}}},
                           {QStringLiteral("pen"), QStringLiteral("thick")}});
  items.append(QJsonObject{{QStringLiteral("text"), QStringLiteral("3")},
                           {QStringLiteral("at"), xy(center.x(), center.y() - 1.75)},
                           {QStringLiteral("height"), 3.5},
                           {QStringLiteral("angle"), 0.0},
                           {QStringLiteral("anchor"), QStringLiteral("middle")}});
  QJsonArray line;
  line.append(xy(rim.x(), rim.y()));
  line.append(xy(kTip.x(), kTip.y()));
  items.append(QJsonObject{{QStringLiteral("line"), line}, {QStringLiteral("pen"), QStringLiteral("thick")}});
  items.append(QJsonObject{{QStringLiteral("fill"), arrow}});
  return {{QStringLiteral("id"), QStringLiteral("A5")}, {QStringLiteral("items"), items}};
}

QJsonArray boxOf(const QPointF& center) {
  QJsonArray box;
  box.append(xy(center.x() - kRadius, center.y() - kRadius));
  box.append(xy(center.x() + kRadius, center.y() + kRadius));
  return box;
}

// A sheet with a view's line away from the balloon and balloon 5 on it.
QJsonObject sheetWithBalloon() {
  QJsonArray viewLine;
  viewLine.append(xy(20.0, 20.0));
  viewLine.append(xy(60.0, 20.0));
  QJsonArray viewItems;
  viewItems.append(QJsonObject{{QStringLiteral("line"), viewLine}, {QStringLiteral("pen"), QStringLiteral("thick")}});
  QJsonArray groups;
  groups.append(QJsonObject{{QStringLiteral("id"), QStringLiteral("V1")}, {QStringLiteral("items"), viewItems}});
  groups.append(balloonGroup(kCenter));
  QJsonArray viewBox;
  viewBox.append(xy(20.0, 10.0));
  viewBox.append(xy(60.0, 30.0));
  QJsonArray views;
  views.append(QJsonObject{{QStringLiteral("id"), 1}, {QStringLiteral("type"), QStringLiteral("base")},
                           {QStringLiteral("box"), viewBox}});
  QJsonArray annotations;
  annotations.append(QJsonObject{{QStringLiteral("id"), 5},
                                 {QStringLiteral("view"), 1},
                                 {QStringLiteral("type"), QStringLiteral("balloon")},
                                 {QStringLiteral("label"), QStringLiteral("3")},
                                 {QStringLiteral("box"), boxOf(kCenter)}});
  return {{QStringLiteral("width"), 297.0},
          {QStringLiteral("height"), 210.0},
          {QStringLiteral("views"), views},
          {QStringLiteral("annotations"), annotations},
          {QStringLiteral("groups"), groups}};
}

void mouse(QWidget& widget, QEvent::Type type, const QPointF& at, Qt::MouseButton button, Qt::MouseButtons buttons) {
  QMouseEvent event(type, at, widget.mapToGlobal(at), button, buttons, Qt::NoModifier);
  QApplication::sendEvent(&widget, &event);
}

// Pixels about a balloon's place (its circle widened by 2 mm, sheet mm)
// that are ink: darker than the paper; and that are coloured away from
// its number (an outline box, 1 mm outside the circle, not black ink; the
// number's glyphs, within 3 mm of the center, may be drawn with coloured
// subpixel edges on the widget).
struct Ink {
  int dark = 0;
  int coloured = 0;
};

constexpr double kNumberReach = 3.0;

Ink inkIn(const mitcad::drawings::DrawingSheetView& sheet, const QImage& image, const QPointF& center,
          const char* what = nullptr) {
  const QRectF box = QRectF(sheet.toWidget(center + QPointF(-kRadius - 2.0, kRadius + 2.0)),
                            sheet.toWidget(center + QPointF(kRadius + 2.0, -kRadius - 2.0)))
                         .normalized();
  const QPointF middle = sheet.toWidget(center);
  const double pixelsPerMm = std::abs(sheet.toWidget(center + QPointF(1.0, 0.0)).x() - middle.x());
  Ink ink;
  int numberColoured = 0;
  for (int y = std::max(0, static_cast<int>(box.top())); y <= std::min(image.height() - 1, static_cast<int>(box.bottom()));
       ++y) {
    for (int x = std::max(0, static_cast<int>(box.left())); x <= std::min(image.width() - 1, static_cast<int>(box.right()));
         ++x) {
      const QColor c(image.pixel(x, y));
      if (qGray(c.rgb()) < 200) {
        ++ink.dark;
      }
      if (std::max({c.red(), c.green(), c.blue()}) - std::min({c.red(), c.green(), c.blue()}) <= 60) {
        continue;
      }
      const double mm = std::hypot(x + 0.5 - middle.x(), y + 0.5 - middle.y()) / std::max(pixelsPerMm, 1e-9);
      if (mm <= kNumberReach) {
        ++numberColoured;
        continue;
      }
      if (what != nullptr && ink.coloured < 5) {
        std::fprintf(stderr, "drawing_balloon_drag: %s: coloured pixel %d,%d (%.2f mm from the center) rgb %d,%d,%d\n",
                     what, x, y, mm, c.red(), c.green(), c.blue());
      }
      ++ink.coloured;
    }
  }
  if (what != nullptr) {
    std::fprintf(stderr, "drawing_balloon_drag: %s: %d dark, %d coloured away from the number, %d in it\n", what,
                 ink.dark, ink.coloured, numberColoured);
  }
  return ink;
}

} // namespace

int drawingBalloonDragTests() {
  using mitcad::drawings::DrawingSheetView;
  failures = 0;
  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  sheet.setSheet(sheetWithBalloon());
  // The workspace's part: each drag asks the model, whose preview is the
  // balloon moved by the drag (as drawing_snap answers it off the grid).
  int asked = 0;
  int moved = 0;
  int cancelled = 0;
  int dragCancelled = 0;
  int tipMoved = 0;
  QPointF movedBy;
  QObject::connect(&sheet, &DrawingSheetView::annotationDragged, &sheet, [&](int id, QPointF delta, bool) {
    ++asked;
    const QPointF center = kCenter + delta;
    sheet.setDragSnap(false, delta, QString(),
                      QJsonObject{{QStringLiteral("group"), balloonGroup(center)},
                                  {QStringLiteral("box"), boxOf(center)}});
    CHECK(id == 5);
  });
  QObject::connect(&sheet, &DrawingSheetView::annotationMoved, &sheet, [&](int id, QPointF delta) {
    ++moved;
    movedBy = delta;
    CHECK(id == 5);
  });
  QObject::connect(&sheet, &DrawingSheetView::toolCancelled, &sheet, [&] { ++cancelled; });
  QObject::connect(&sheet, &DrawingSheetView::dragCancelled, &sheet, [&] { ++dragCancelled; });
  QObject::connect(&sheet, &DrawingSheetView::annotationTipMoved, &sheet, [&] { ++tipMoved; });

  // Straight up: the preview's leader keeps off the saved balloon's place.
  const QPointF delta(0.0, 40.0);
  const QPointF target = kCenter + delta;
  const QPointF grip = kCenter + QPointF(kRadius, 0.0); // on the circle
  Ink here = inkIn(sheet, sheet.grab().toImage(), kCenter, "the saved balloon");
  CHECK(here.dark > 10);
  CHECK(here.coloured == 0);
  CHECK(inkIn(sheet, sheet.grab().toImage(), target).dark == 0);

  // 1. Held at the drop's place: the preview there, the saved balloon gone
  //    from its place, no outline box about the preview.
  mouse(sheet, QEvent::MouseButtonPress, sheet.toWidget(grip), Qt::LeftButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseMove, sheet.toWidget(grip + delta * 0.5), Qt::NoButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseMove, sheet.toWidget(grip + delta), Qt::NoButton, Qt::LeftButton);
  CHECK(asked >= 1);
  QImage image = sheet.grab().toImage();
  CHECK(inkIn(sheet, image, kCenter).dark == 0);
  const Ink there = inkIn(sheet, image, target, "the held preview");
  CHECK(there.dark > 10);
  CHECK(there.coloured == 0);

  // 2. Esc: the saved balloon back, the preview gone; no tool's Esc. The
  //    pointer moved on and released: nothing moves.
  QKeyEvent escape(QEvent::KeyPress, Qt::Key_Escape, Qt::NoModifier);
  QApplication::sendEvent(&sheet, &escape);
  CHECK(cancelled == 0);
  CHECK(dragCancelled == 1);
  image = sheet.grab().toImage();
  CHECK(inkIn(sheet, image, kCenter).dark > 10);
  CHECK(inkIn(sheet, image, target).dark == 0);
  const int askedBefore = asked;
  mouse(sheet, QEvent::MouseMove, sheet.toWidget(grip + delta * 1.5), Qt::NoButton, Qt::LeftButton);
  CHECK(asked == askedBefore);
  CHECK(inkIn(sheet, sheet.grab().toImage(), kCenter + delta * 1.5).dark == 0);
  mouse(sheet, QEvent::MouseButtonRelease, sheet.toWidget(grip + delta * 1.5), Qt::LeftButton, Qt::NoButton);
  CHECK(moved == 0);
  CHECK(tipMoved == 0);
  CHECK(inkIn(sheet, sheet.grab().toImage(), kCenter).dark > 10);

  // 3. Dragged again, zoomed in while held: the preview where the pointer
  //    is at the new zoom; the release commits one move by the drag.
  mouse(sheet, QEvent::MouseButtonPress, sheet.toWidget(grip), Qt::LeftButton, Qt::LeftButton);
  mouse(sheet, QEvent::MouseMove, sheet.toWidget(grip + delta * 0.5), Qt::NoButton, Qt::LeftButton);
  const QPointF wheelAt = sheet.toWidget(grip + delta * 0.5);
  QWheelEvent wheel(wheelAt, sheet.mapToGlobal(wheelAt), QPoint(), QPoint(0, 240), Qt::LeftButton, Qt::NoModifier,
                    Qt::NoScrollPhase, false);
  QApplication::sendEvent(&sheet, &wheel);
  mouse(sheet, QEvent::MouseMove, sheet.toWidget(grip + delta), Qt::NoButton, Qt::LeftButton);
  image = sheet.grab().toImage();
  CHECK(inkIn(sheet, image, kCenter).dark == 0);
  const Ink zoomed = inkIn(sheet, image, target, "the preview zoomed in");
  CHECK(zoomed.dark > 10);
  CHECK(zoomed.coloured == 0);
  mouse(sheet, QEvent::MouseButtonRelease, sheet.toWidget(grip + delta), Qt::LeftButton, Qt::NoButton);
  CHECK(moved == 1);
  CHECK(std::abs(movedBy.x() - delta.x()) < 1e-3 && std::abs(movedBy.y() - delta.y()) < 1e-3);
  return failures;
}

MITCAD_UNIT_TEST(drawingBalloonDragTests);
