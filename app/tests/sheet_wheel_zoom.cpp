// SPDX-License-Identifier: MIT
// The drawing sheet's wheel follows Navigation's Reverse the zoom
// direction (mitcad#5407): a forward wheel zooms in with the setting off
// (and with no reader set), out with it on, by 1.15 per notch about the
// pointer, within the zoom limits; the setting is read at each wheel event,
// so a change applies to the next one; the direction is logged once each
// time the read value is new.
#include "UnitTests.hpp"

#include <cmath>
#include <cstdio>

#include <QApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QPoint>
#include <QPointF>
#include <QString>
#include <QStringList>
#include <QWheelEvent>
#include <QtGlobal>

#include "drawings/DrawingSheetView.hpp"

namespace {

int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "sheet_wheel_zoom.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

bool nearly(double a, double b, double tolerance = 1e-9) { return std::abs(a - b) <= tolerance; }
bool nearly(const QPointF& a, const QPointF& b, double tolerance) {
  return nearly(a.x(), b.x(), tolerance) && nearly(a.y(), b.y(), tolerance);
}

QStringList& logged() {
  static QStringList messages;
  return messages;
}

void keepLog(QtMsgType, const QMessageLogContext&, const QString& message) { logged() << message; }

int countOf(const QString& line) { return static_cast<int>(logged().count(line)); }

QJsonObject blankSheet(double width, double height) {
  return {{QStringLiteral("width"), width},
          {QStringLiteral("height"), height},
          {QStringLiteral("views"), QJsonArray()},
          {QStringLiteral("annotations"), QJsonArray()},
          {QStringLiteral("groups"), QJsonArray()}};
}

// `steps` notches: positive rolls the wheel forward (away from the user).
void wheel(QWidget& widget, const QPointF& at, int steps) {
  QWheelEvent event(at, widget.mapToGlobal(at), QPoint(), QPoint(0, 120 * steps), Qt::NoButton, Qt::NoModifier,
                    Qt::NoScrollPhase, false);
  QApplication::sendEvent(&widget, &event);
}

void wheelTests() {
  using mitcad::drawings::DrawingSheetView;
  const QString offLine = QStringLiteral("Drawing sheet: wheel zoom reversed off");
  const QString onLine = QStringLiteral("Drawing sheet: wheel zoom reversed on");
  const QPointF pointer(250.0, 180.0);

  // No reader: a forward notch zooms in by 1.15, about the pointer.
  {
    DrawingSheetView sheet;
    sheet.resize(800, 600);
    sheet.show();
    sheet.setSheet(blankSheet(297.0, 210.0));
    const double zoom = sheet.zoom();
    const QPointF under = sheet.toSheet(pointer);
    wheel(sheet, pointer, 1);
    CHECK(nearly(sheet.zoom(), zoom * 1.15, 1e-9 * zoom));
    CHECK(nearly(sheet.toSheet(pointer), under, 1e-6));
  }

  bool reversed = false;
  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  sheet.setSheet(blankSheet(297.0, 210.0));
  sheet.setReverseZoomReader([&reversed] { return reversed; });

  // Off: forward zooms in, backward out, about the pointer.
  double zoom = sheet.zoom();
  QPointF under = sheet.toSheet(pointer);
  wheel(sheet, pointer, 1);
  CHECK(sheet.zoom() > zoom);
  CHECK(nearly(sheet.zoom(), zoom * 1.15, 1e-9 * zoom));
  CHECK(nearly(sheet.toSheet(pointer), under, 1e-6));
  zoom = sheet.zoom();
  wheel(sheet, pointer, -1);
  CHECK(nearly(sheet.zoom(), zoom / 1.15, 1e-9 * zoom));

  // Turned on while the sheet is open: the next forward notch zooms out,
  // a backward one in, still about the pointer.
  reversed = true;
  zoom = sheet.zoom();
  under = sheet.toSheet(pointer);
  wheel(sheet, pointer, 1);
  CHECK(sheet.zoom() < zoom);
  CHECK(nearly(sheet.zoom(), zoom / 1.15, 1e-9 * zoom));
  CHECK(nearly(sheet.toSheet(pointer), under, 1e-6));
  zoom = sheet.zoom();
  wheel(sheet, pointer, -2);
  CHECK(nearly(sheet.zoom(), zoom * 1.15 * 1.15, 1e-9 * zoom));

  // The limits hold in the reversed direction too.
  for (int i = 0; i < 20; ++i) {
    wheel(sheet, pointer, 10);
  }
  CHECK(sheet.zoom() == 0.05);
  for (int i = 0; i < 20; ++i) {
    wheel(sheet, pointer, -10);
  }
  CHECK(sheet.zoom() == 200.0);

  // Turned off again: forward zooms in once more (from below the upper
  // limit).
  reversed = false;
  wheel(sheet, pointer, -1);
  zoom = sheet.zoom();
  wheel(sheet, pointer, 1);
  CHECK(nearly(sheet.zoom(), zoom * 1.15, 1e-9 * zoom));

  // Logged once per change of the read value, not per notch.
  CHECK(countOf(offLine) == 3); // the sheet without a reader, then twice here
  CHECK(countOf(onLine) == 1);
}

} // namespace

int sheetWheelZoomTests() {
  logged().clear();
  const QtMessageHandler previous = qInstallMessageHandler(keepLog);
  wheelTests();
  qInstallMessageHandler(previous);
  return failures;
}
MITCAD_UNIT_TEST(sheetWheelZoomTests);
