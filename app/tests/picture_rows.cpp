// SPDX-License-Identifier: MIT
// The rows of a paint layer's picture that a paint changed (mitcad#2997,
// view/PictureRows.hpp). A Line's rubber band that follows the pointer over
// a sketch changes a few rows of the view-sized picture at each move; the
// layer converts and uploads only those, and the whole picture where most
// of it changed (a camera move) or where there is nothing to compare with.
// The rows go into the picture the view reads only where it can take them
// (writeRows, mitcad#4675: a conversion that could not allocate its image
// was copied from as if it had rows).
#include "UnitTests.hpp"
#include <cstddef>
#include <cstdio>
#include <cstring>

#include <QColor>
#include <QImage>
#include <QPainter>
#include <QPen>
#include <QPointF>
#include <QSize>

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

// One paint of the layer as ViewPaintLayer::paint does it: the canvas
// cleared and painted, its changed rows found against the one before, then
// kept as the one before. The rows found are returned.
mitcad::PictureRows paintOnce(mitcad::PictureCanvases& canvases, const QSize& pixels, QPointF from, QPointF to) {
  QImage& image = canvases.canvas(pixels);
  image.fill(Qt::transparent);
  rubberBand(image, from, to);
  const mitcad::PictureRows rows = mitcad::changedRows(image, canvases.previous());
  if (!rows.empty()) {
    canvases.painted();
  }
  return rows;
}

void canvasesKeepThePaintBefore() {
  // mitcad#4322: a sketch curve dragged on a large view. The first paint has
  // nothing to compare with: the whole picture. Every later paint compares
  // with the one before and finds only the moved band's rows; before the
  // fix the paint after a whole picture made a new canvas and dropped the
  // one before, so every paint sent the whole picture.
  mitcad::PictureCanvases canvases;
  const QSize pixels(400, 300);
  const mitcad::PictureRows first = paintOnce(canvases, pixels, QPointF(50.0, 100.0), QPointF(200.0, 100.0));
  CHECK(first.top == 0 && first.bottom == 300);
  CHECK(!mitcad::uploadsRows(first, pixels.height()));
  for (int step = 1; step <= 5; ++step) {
    const double y = 100.0 + 4.0 * step;
    const mitcad::PictureRows rows = paintOnce(canvases, pixels, QPointF(50.0, y), QPointF(200.0, y));
    CHECK(!rows.empty());
    CHECK(rows.top >= static_cast<int>(y) - 9 && rows.bottom <= static_cast<int>(y) + 5);
    CHECK(mitcad::uploadsRows(rows, pixels.height()));
  }
  // The same paint again: nothing changed, nothing goes up.
  CHECK(paintOnce(canvases, pixels, QPointF(50.0, 120.0), QPointF(200.0, 120.0)).empty());
  // The view resized: nothing of its size to compare with, the whole
  // picture; then rows again.
  const QSize larger(500, 300);
  const mitcad::PictureRows resized = paintOnce(canvases, larger, QPointF(50.0, 120.0), QPointF(200.0, 120.0));
  CHECK(resized.top == 0 && resized.bottom == 300);
  const mitcad::PictureRows after = paintOnce(canvases, larger, QPointF(50.0, 124.0), QPointF(200.0, 124.0));
  CHECK(mitcad::uploadsRows(after, larger.height()));
  // Let go (the layer hidden): the next paint has nothing to compare with.
  canvases.clear();
  CHECK(canvases.previous().isNull());
  const mitcad::PictureRows shown = paintOnce(canvases, larger, QPointF(50.0, 124.0), QPointF(200.0, 124.0));
  CHECK(shown.top == 0 && shown.bottom == 300);
}

// The picture the view draws, as ViewPaintLayer keeps it: `painted`
// converted to straight `format`, not shared.
QImage pictureOf(const QImage& painted, QImage::Format format) { return painted.convertToFormat(format); }

bool samePixels(const QImage& a, const QImage& b) {
  if (a.size() != b.size() || a.format() != b.format()) {
    return false;
  }
  for (int y = 0; y < a.height(); ++y) {
    if (std::memcmp(a.constScanLine(y), b.constScanLine(y), static_cast<std::size_t>(a.width()) * 4) != 0) {
      return false;
    }
  }
  return true;
}

void rowsWrittenIntoThePicture() {
  // mitcad#4675: Sketch Dimension's preview follows the pointer after an
  // undo; each paint's changed rows are converted and written into the
  // picture the view reads, in place. The result is the whole new paint
  // converted, in BGRA (ARGB32) and in RGBA, in the same memory.
  for (const QImage::Format format : {QImage::Format_ARGB32, QImage::Format_RGBA8888}) {
    QImage before = canvas();
    rubberBand(before, QPointF(50.0, 100.0), QPointF(200.0, 100.0));
    QImage now = canvas();
    rubberBand(now, QPointF(50.0, 100.0), QPointF(210.0, 104.0));
    QImage picture = pictureOf(before, format);
    const uchar* wrapped = picture.constBits();
    const mitcad::PictureRows rows = mitcad::changedRows(now, before);
    CHECK(!rows.empty());
    CHECK(mitcad::writeRows(now, rows, format, picture, wrapped));
    CHECK(picture.constBits() == wrapped);
    CHECK(samePixels(picture, now.convertToFormat(format)));
  }
}

void rowsRefusedWhereThePictureCannotTakeThem() {
  QImage before = canvas();
  rubberBand(before, QPointF(50.0, 100.0), QPointF(200.0, 100.0));
  QImage now = canvas();
  rubberBand(now, QPointF(50.0, 100.0), QPointF(210.0, 104.0));
  const mitcad::PictureRows rows = mitcad::changedRows(now, before);
  const QImage::Format format = QImage::Format_ARGB32;
  QImage picture = pictureOf(before, format);
  const QImage original = picture.copy();
  const uchar* wrapped = picture.constBits();
  // Each refusal leaves the picture as it was, in the same memory: the
  // layer then sends the whole picture.
  const auto untouched = [&] { return picture.constBits() == wrapped && samePixels(picture, original); };
  // A canvas that could not be allocated (a null image) or of another
  // size or format.
  CHECK(!mitcad::writeRows(QImage(), rows, format, picture, wrapped));
  CHECK(!mitcad::writeRows(canvas(400, 200), mitcad::PictureRows{0, 10}, format, picture, wrapped));
  CHECK(!mitcad::writeRows(now.convertToFormat(QImage::Format_ARGB32), rows, format, picture, wrapped));
  CHECK(untouched());
  // A picture of another format than asked for, or none.
  CHECK(!mitcad::writeRows(now, rows, QImage::Format_RGBA8888, picture, wrapped));
  QImage none;
  CHECK(!mitcad::writeRows(now, rows, format, none, nullptr));
  CHECK(none.isNull());
  // No rows, or rows outside the picture.
  CHECK(!mitcad::writeRows(now, mitcad::PictureRows{}, format, picture, wrapped));
  CHECK(!mitcad::writeRows(now, mitcad::PictureRows{-1, 10}, format, picture, wrapped));
  CHECK(!mitcad::writeRows(now, mitcad::PictureRows{290, 301}, format, picture, wrapped));
  CHECK(untouched());
  // Memory the view does not read: writing would put the rows where the
  // view's texture never looks.
  QImage elsewhere = pictureOf(before, format);
  CHECK(!mitcad::writeRows(now, rows, format, picture, elsewhere.constBits()));
  CHECK(!mitcad::writeRows(now, rows, format, picture, nullptr));
  CHECK(untouched());
  // Pixels shared with another image: writing would copy them first, and
  // the view would go on reading the old ones (then freed with the other
  // image). Neither image changes.
  {
    const QImage holder = picture;
    CHECK(!mitcad::writeRows(now, rows, format, picture, wrapped));
    CHECK(holder.constBits() == wrapped);
  }
  CHECK(untouched());
  // Taken again once nothing else holds them.
  CHECK(mitcad::writeRows(now, rows, format, picture, wrapped));
  CHECK(picture.constBits() == wrapped);
  CHECK(samePixels(picture, now.convertToFormat(format)));
}

} // namespace

int pictureRowsTests() {
  unchangedAndNothingToCompare();
  rubberBandMoves();
  wholePictureWhenMostChanged();
  rowsWaitingTogether();
  canvasesKeepThePaintBefore();
  rowsWrittenIntoThePicture();
  rowsRefusedWhereThePictureCannotTakeThem();
  return failures;
}
MITCAD_UNIT_TEST(pictureRowsTests);
