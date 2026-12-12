// SPDX-License-Identifier: MIT
// A drawing's texts painted on the sheet as wide as the model lays them out
// (mitcad#4412) on Qt's offscreen platform: each text's painted advance is
// the item's `width` (core/model-drawing/src/sheet.rs text_width,
// Helvetica's advances, as the PDF writes it) at every zoom, whatever font
// the platform gives for Helvetica; a dimension's value painted at three
// zooms ends before its tolerance stack, laid out 0.6 mm after it, starts,
// and the stack's upper and lower values start at one place; the hover's
// and the pick's area of a text is that wide too.
#include "UnitTests.hpp"
#include "drawings/DrawingSheetView.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <QColor>
#include <QFontMetricsF>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointF>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_text_width.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kCapHeight = 0.718;

// What the model's text_width gives (core/model-drawing/src/sheet.rs):
// Helvetica's advances per 1000 em of the characters these tests write, an
// em of the height over the cap height.
double modelWidth(const QString& text, double height) {
  double em = 0.0;
  for (const QChar c : text) {
    if (c.isDigit()) {
      em += 556.0;
    } else if (c == QLatin1Char(',') || c == QLatin1Char('.')) {
      em += 278.0;
    } else if (c == QLatin1Char('+')) {
      em += 584.0;
    } else if (c == QLatin1Char('-')) {
      em += 333.0;
    } else if (c == QChar(0x00d8)) { // Ø
      em += 778.0;
    } else {
      em += 556.0;
    }
  }
  return em / 1000.0 * height / kCapHeight;
}

QJsonArray xy(double x, double y) { return QJsonArray{x, y}; }

QJsonObject textItem(const QString& text, double x, double y, double height) {
  return {{QStringLiteral("text"), text},
          {QStringLiteral("at"), xy(x, y)},
          {QStringLiteral("height"), height},
          {QStringLiteral("width"), modelWidth(text, height)},
          {QStringLiteral("angle"), 0.0},
          {QStringLiteral("anchor"), QStringLiteral("start")}};
}

QJsonObject sheetWith(double width, double height, const QJsonObject& item) {
  QJsonArray groups;
  groups.append(QJsonObject{{QStringLiteral("class"), QStringLiteral("dimension")},
                            {QStringLiteral("id"), QStringLiteral("A1")},
                            {QStringLiteral("items"), QJsonArray{item}}});
  return {{QStringLiteral("width"), width},
          {QStringLiteral("height"), height},
          {QStringLiteral("views"), QJsonArray()},
          {QStringLiteral("annotations"), QJsonArray()},
          {QStringLiteral("groups"), groups}};
}

// The columns (widget px) a text's ink covers between its baseline and
// its cap height, as the sheet paints it alone; {1, 0} for none.
struct Ink {
  int left = 1;
  int right = 0;
  bool found() const { return left <= right; }
};

Ink inkOf(mitcad::drawings::DrawingSheetView& sheet, double sheetWidth, double sheetHeight, const QJsonObject& item) {
  sheet.setSheet(sheetWith(sheetWidth, sheetHeight, item));
  const QImage image = sheet.grab().toImage();
  const QJsonArray at = item.value(QStringLiteral("at")).toArray();
  const double x = at.at(0).toDouble();
  const double y = at.at(1).toDouble();
  const double h = item.value(QStringLiteral("height")).toDouble();
  const QPointF base = sheet.toWidget(QPointF(x, y));
  const QPointF top = sheet.toWidget(QPointF(x, y + h));
  // Inside the paper, clear of its edges.
  const int from = std::max(0, static_cast<int>(std::floor(sheet.toWidget(QPointF(0.5, y)).x())));
  const int to =
      std::min(image.width() - 1, static_cast<int>(std::ceil(sheet.toWidget(QPointF(sheetWidth - 0.5, y)).x())));
  const int rowFrom = std::max(0, static_cast<int>(std::floor(std::min(base.y(), top.y()))));
  const int rowTo = std::min(image.height() - 1, static_cast<int>(std::ceil(std::max(base.y(), top.y()))) - 1);
  Ink ink;
  ink.left = to + 1;
  ink.right = from - 1;
  for (int row = rowFrom; row <= rowTo; ++row) {
    for (int col = from; col <= to; ++col) {
      if (qGray(image.pixel(col, row)) < 160) {
        ink.left = std::min(ink.left, col);
        ink.right = std::max(ink.right, col);
      }
    }
  }
  return ink;
}

// The face's painted advance against the model's width, at sizes that
// round up and down to whole pixels.
void faceTests() {
  using mitcad::drawings::sheetTextFace;
  const QString diameter = QString(QChar(0x00d8)) + QStringLiteral("38,8");
  for (const QString& text : {QStringLiteral("38,7"), QStringLiteral("+0,3"), QStringLiteral("-0,3"),
                              QStringLiteral("0"), diameter, QStringLiteral("+1")}) {
    for (const double pixels : {4.9, 7.3, 12.6, 25.1, 61.7}) {
      const double width = modelWidth(text, pixels * kCapHeight); // px: a height in px per em
      const mitcad::drawings::SheetTextFace face = sheetTextFace(text, pixels, width);
      const double painted = QFontMetricsF(face.font).horizontalAdvance(text) * face.stretchX;
      CHECK(std::abs(painted - width) < 1e-6 * std::max(1.0, width));
      CHECK(std::abs(face.advance - width) < 1e-9 * std::max(1.0, width));
      // Its em as tall as asked.
      CHECK(std::abs(face.font.pixelSize() * face.stretchY - pixels) < 1e-9);
      CHECK(!face.font.kerning());
    }
  }
  // Without a width: as wide as the font writes it, unstretched sideways
  // against its height.
  const mitcad::drawings::SheetTextFace own = sheetTextFace(QStringLiteral("38,7"), 12.6, 0.0);
  CHECK(std::abs(own.stretchX - own.stretchY) < 1e-12);
  CHECK(std::abs(own.advance - QFontMetricsF(own.font).horizontalAdvance(QStringLiteral("38,7")) * own.stretchY) <
        1e-9);
}

// The reporter's case (GitHub #1525): Ø 38,7 +0,3/-0,3 and +0,3/0, the
// stack 0.6 mm after the value, its upper and lower at one x, at three
// zooms (the sheet fitted at three sizes).
void stackTests() {
  using mitcad::drawings::DrawingSheetView;
  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  constexpr double kValue = 3.5;
  constexpr double kStack = 2.5;
  constexpr double kX = 4.0;
  constexpr double kY = 10.0;
  const QString value = QStringLiteral("38,7");
  const double stackX = kX + modelWidth(value, kValue) + 0.6;
  for (const double size : {120.0, 50.0, 25.0}) {
    const double sheetHeight = size * 0.7;
    const Ink main = inkOf(sheet, size, sheetHeight, textItem(value, kX, kY, kValue));
    const Ink upper = inkOf(sheet, size, sheetHeight, textItem(QStringLiteral("+0,3"), stackX, kY + 1.2, kStack));
    const Ink lower = inkOf(sheet, size, sheetHeight, textItem(QStringLiteral("-0,3"), stackX, kY - 1.2, kStack));
    const Ink zero = inkOf(sheet, size, sheetHeight, textItem(QStringLiteral("0"), stackX, kY - 1.2, kStack));
    CHECK(main.found() && upper.found() && lower.found() && zero.found());
    const double start = sheet.toWidget(QPointF(kX, kY)).x();
    const double end = sheet.toWidget(QPointF(kX + modelWidth(value, kValue), kY)).x();
    const double stack = sheet.toWidget(QPointF(stackX, kY)).x();
    // The value's ink within its laid-out width (a pixel of smoothing
    // beyond it at most).
    CHECK(main.left >= std::floor(start) - 1.0);
    CHECK(main.right <= std::ceil(end) + 1.0);
    // The stack's ink from its laid-out start on, clear of the value's
    // last digit: point 1 of the report.
    for (const Ink& part : {upper, lower, zero}) {
      CHECK(part.left >= std::floor(stack) - 1.0);
      CHECK(part.left > main.right);
    }
    // The lower value starting where the upper one starts (their glyphs'
    // own side bearings apart): point 2 of the report.
    const double em = kStack / kCapHeight * sheet.zoom();
    CHECK(std::abs(zero.left - upper.left) <= 0.08 * em + 1.5);
    CHECK(std::abs(lower.left - upper.left) <= 0.08 * em + 1.5);
  }
}

// The hover's and the pick's area of a text: as wide as the model's width,
// whatever the font measures.
void areaTests() {
  using mitcad::drawings::DrawingSheetView;
  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  constexpr double kHeight = 3.5;
  const QString value = QStringLiteral("38,7");
  const double width = modelWidth(value, kHeight);
  QJsonObject item = textItem(value, 40.0, 50.0, kHeight);
  QJsonArray groups;
  groups.append(QJsonObject{{QStringLiteral("class"), QStringLiteral("dimension")},
                            {QStringLiteral("id"), QStringLiteral("A1")},
                            {QStringLiteral("items"), QJsonArray{item}}});
  QJsonArray box;
  box.append(xy(30.0, 40.0));
  box.append(xy(70.0, 60.0));
  QJsonArray annotations;
  annotations.append(QJsonObject{{QStringLiteral("id"), 1},
                                 {QStringLiteral("type"), QStringLiteral("linear")},
                                 {QStringLiteral("view"), 0},
                                 {QStringLiteral("box"), box}});
  sheet.setSheet({{QStringLiteral("width"), 297.0},
                  {QStringLiteral("height"), 210.0},
                  {QStringLiteral("views"), QJsonArray()},
                  {QStringLiteral("annotations"), annotations},
                  {QStringLiteral("groups"), groups}});
  CHECK(sheet.annotations().size() == 1);
  if (sheet.annotations().size() == 1) {
    const QRectF area = sheet.annotations().first().areas.isEmpty()
                            ? QRectF()
                            : sheet.annotations().first().areas.first().boundingRect();
    CHECK(std::abs(area.left() - 40.0) < 1e-6);
    CHECK(std::abs(area.width() - width) < 1e-6);
    CHECK(std::abs(area.height() - kHeight) < 1e-6);
  }
}

} // namespace

int drawingTextWidthTests() {
  faceTests();
  stackTests();
  areaTests();
  return failures;
}
MITCAD_UNIT_TEST(drawingTextWidthTests);
