// SPDX-License-Identifier: MIT
// The rows of a paint layer's picture that a paint changed (mitcad#2997,
// view/PictureRows.hpp). A Line's rubber band that follows the pointer over
// a sketch changes a few rows of the view-sized picture at each move; the
// layer converts and uploads only those, and the whole picture where most
// of it changed (a camera move) or where there is nothing to compare with.
#include "UnitTests.hpp"
#include <cstddef>
#include <cstdio>
#include <cstring>

#include <QColor>
#include <QImage>
#include <QPainter>
#include <QPen>
#include <QPointF>

#include "view/PictureRows.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "picture_rows.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

// A view-sized canvas as the layer paints it: premultiplied, cleared.
QImage canvas(int width = 400, int height = 300) {
  QImage image(width, height, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::transparent);
  return image;
}

// A Line's rubber band from `from` to `to`, antialiased, as the overlay
// draws a tool's preview.
void rubberBand(QImage& image, QPointF from, QPointF to) {
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setPen(QPen(QColor(20, 90, 200), 2.0));
  painter.drawLine(from, to);
}

void unchangedAndNothingToCompare() {
  const QImage a = canvas();
  const QImage b = canvas();
  // The same picture: nothing goes up.
  CHECK(mitcad::changedRows(a, b).empty());
  CHECK(mitcad::changedRows(a, b).count() == 0);
  // No picture before it, another size or another format: every row.
  const mitcad::PictureRows none = mitcad::changedRows(a, QImage());
  CHECK(none.top == 0 && none.bottom == 300);
  const mitcad::PictureRows resized = mitcad::changedRows(a, canvas(400, 200));
  CHECK(resized.top == 0 && resized.bottom == 300);
  const mitcad::PictureRows other = mitcad::changedRows(a, a.convertToFormat(QImage::Format_RGBA8888));
  CHECK(other.top == 0 && other.bottom == 300);
}

void rubberBandMoves() {
  // The pointer moves from (200, 100) to (210, 104): the band's rows then
  // and now changed, from just above the start to just below the new end;
  // nothing else.
  QImage before = canvas();
  rubberBand(before, QPointF(50.0, 100.0), QPointF(200.0, 100.0));
  QImage now = canvas();
  rubberBand(now, QPointF(50.0, 100.0), QPointF(210.0, 104.0));
  const mitcad::PictureRows rows = mitcad::changedRows(now, before);
  CHECK(!rows.empty());
  CHECK(rows.top >= 96 && rows.top <= 100);
  CHECK(rows.bottom >= 105 && rows.bottom <= 109);
  CHECK(mitcad::uploadsRows(rows, now.height()));
  // Every row outside them is the same in both.
  for (int y = 0; y < now.height(); ++y) {
    if (y < rows.top || y >= rows.bottom) {
      CHECK(std::memcmp(now.constScanLine(y), before.constScanLine(y), static_cast<std::size_t>(now.width()) * 4) == 0);
    }
  }
  // One changed pixel in the first and one in the last row.
  QImage edges = canvas();
  edges.setPixelColor(0, 0, QColor(255, 0, 0));
  edges.setPixelColor(399, 299, QColor(0, 0, 255));
  const mitcad::PictureRows ends = mitcad::changedRows(edges, canvas());
  CHECK(ends.top == 0 && ends.bottom == 300);
  QImage last = canvas();
  last.setPixelColor(399, 299, QColor(0, 0, 255, 128));
  const mitcad::PictureRows lastRow = mitcad::changedRows(last, canvas());
  CHECK(lastRow.top == 299 && lastRow.bottom == 300 && lastRow.count() == 1);
}

void wholePictureWhenMostChanged() {
  // A camera move redraws everything: the whole picture goes up.
  CHECK(!mitcad::uploadsRows(mitcad::PictureRows{0, 300}, 300));
  CHECK(!mitcad::uploadsRows(mitcad::PictureRows{0, 226}, 300));
  CHECK(mitcad::uploadsRows(mitcad::PictureRows{0, 225}, 300));
  CHECK(mitcad::uploadsRows(mitcad::PictureRows{140, 160}, 300));
  CHECK(!mitcad::uploadsRows(mitcad::PictureRows{}, 300));
  CHECK(!mitcad::uploadsRows(mitcad::PictureRows{0, 1}, 0));
}

void rowsWaitingTogether() {
  // Two paints before a frame: the rows of both go up with it.
  const mitcad::PictureRows a{10, 20};
  const mitcad::PictureRows b{50, 60};
  const mitcad::PictureRows both = a.united(b);
  CHECK(both.top == 10 && both.bottom == 60);
  CHECK(b.united(a).top == 10 && b.united(a).bottom == 60);
  CHECK(a.united(mitcad::PictureRows{}).top == 10 && a.united(mitcad::PictureRows{}).bottom == 20);
  CHECK(mitcad::PictureRows{}.united(b).top == 50 && mitcad::PictureRows{}.united(b).bottom == 60);
}

} // namespace

int pictureRowsTests() {
  unchangedAndNothingToCompare();
  rubberBandMoves();
  wholePictureWhenMostChanged();
  rowsWaitingTogether();
  return failures;
}
MITCAD_UNIT_TEST(pictureRowsTests);
