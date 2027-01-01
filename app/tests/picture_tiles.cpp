// SPDX-License-Identifier: MIT
// The parts of a paint layer's picture that a paint drew on or changed
// (view/PictureTiles.hpp). A Line's rubber band that follows the pointer over a
// sketch (mitcad#2997) and a simple sketch turned with the camera (mitcad#8170)
// draw on little of the view-sized picture; the layer clears, converts and
// uploads only that, and everything where there is nothing to compare with.
// The tiles go into the picture the view reads only where it can take them
// (writeTiles, mitcad#4675: a conversion that could not allocate its image was
// copied from as if it had rows).
#include "UnitTests.hpp"
#include <cstddef>
#include <cstdio>
#include <cstring>
#include <vector>

#include <QColor>
#include <QImage>
#include <QPainter>
#include <QPen>
#include <QPointF>
#include <QRect>
#include <QRectF>
#include <QSize>

#include "view/PictureTiles.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "picture_tiles.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

using mitcad::PictureTiles;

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

// What a simple sketch's overlay draws: its two axes across the view, turned
// by `turn` pixels at the edges, six values and the badge.
void simpleSketch(QImage& image, double turn) {
  const double w = image.width();
  const double h = image.height();
  rubberBand(image, QPointF(0.0, h / 2.0 - turn), QPointF(w, h / 2.0 + turn));
  rubberBand(image, QPointF(w / 2.0 + turn, 0.0), QPointF(w / 2.0 - turn, h));
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setBrush(QColor(250, 250, 250, 200));
  for (int i = 0; i < 6; ++i) {
    painter.drawRoundedRect(QRectF(w * 0.3 + 90.0 * i + turn, h * 0.35 + turn, 60.0, 20.0), 4.0, 4.0);
  }
  painter.drawRoundedRect(QRectF(14.0, h - 80.0, 260.0, 60.0), 4.0, 4.0);
}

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

PictureTiles changedOf(const QImage& now, const QImage& before) {
  return mitcad::changedTiles(now, mitcad::inkedTiles(now), before, mitcad::inkedTiles(before));
}

void areasOfTiles() {
  // 400 x 300: 7 x 5 tiles, the last ones 16 wide and 44 high.
  PictureTiles tiles(QSize(400, 300));
  CHECK(tiles.empty() && tiles.areas().empty());
  tiles.add(1, 0);
  tiles.add(2, 0);
  tiles.add(1, 1);
  tiles.add(2, 1);
  tiles.add(6, 4);
  const std::vector<QRect> areas = tiles.areas();
  CHECK(areas.size() == 2);
  CHECK(areas.size() == 2 && areas[0] == QRect(64, 0, 128, 128) && areas[1] == QRect(384, 256, 16, 44));
  // Two paints before a frame: the tiles of both go up with it.
  PictureTiles later(QSize(400, 300));
  later.add(0, 3);
  tiles.unite(later);
  CHECK(tiles.has(0, 3) && tiles.has(1, 0) && tiles.areas().size() == 3);
  tiles.addAll();
  CHECK(tiles.areas() == std::vector<QRect>{QRect(0, 0, 400, 300)});
  // Scattered over a large view: one area a row of tiles, which hold them all.
  PictureTiles scattered(QSize(3840, 2160));
  for (int row = 0; row < scattered.rows(); ++row) {
    for (int column = row % 2; column < scattered.columns(); column += 2) {
      scattered.add(column, row);
    }
  }
  const std::vector<QRect> bands = scattered.areas();
  CHECK(bands.size() == static_cast<std::size_t>(scattered.rows()));
  CHECK(!bands.empty() && bands.front().contains(scattered.tile(58, 0)));
}

void changesFound() {
  const QImage empty = canvas();
  CHECK(changedOf(empty, canvas()).empty());
  // No picture before it, another size or another format: everything.
  const std::vector<QRect> all{QRect(0, 0, 400, 300)};
  CHECK(changedOf(empty, QImage()).areas() == all);
  CHECK(changedOf(empty, canvas(400, 200)).areas() == all);
  CHECK(changedOf(empty, empty.convertToFormat(QImage::Format_RGBA8888)).areas() == all);
  // One pixel in the last corner, and one that a paint took away.
  QImage corner = canvas();
  corner.setPixelColor(399, 299, QColor(0, 0, 255, 128));
  CHECK(changedOf(corner, empty).areas() == std::vector<QRect>{QRect(384, 256, 16, 44)});
  CHECK(changedOf(empty, corner).areas() == std::vector<QRect>{QRect(384, 256, 16, 44)});
}

// Paints of the layer as ViewPaintLayer::paint does them, into the picture that
// the view reads.
struct Layer {
  mitcad::PictureCanvases canvases;
  QImage picture;

  // The pixels converted and sent; the picture is `paint`'s, wherever they were.
  template <typename Paint> long long paint(const QSize& size, const Paint& paint, QImage::Format format, int line) {
    QImage& image = canvases.cleared(size);
    paint(image);
    QImage expected = canvas(size.width(), size.height());
    paint(expected);
    check(samePixels(image, expected), "the canvas was clear", line);
    const PictureTiles changed = canvases.changed();
    long long sent = 0;
    if (picture.size() != size) {
      picture = image.convertToFormat(format);
      sent = static_cast<long long>(size.width()) * size.height();
    } else if (!changed.empty()) {
      const uchar* const wrapped = picture.constBits();
      check(mitcad::writeTiles(image, changed, format, picture, wrapped), "the tiles were written", line);
      check(picture.constBits() == wrapped, "in place", line);
      sent = mitcad::pixelsOf(changed.areas());
    }
    if (sent > 0) {
      canvases.painted();
    }
    check(samePixels(picture, expected.convertToFormat(format)), "the picture is the paint", line);
    return sent;
  }
};

void onlyWhatIsDrawnGoesUp() {
  for (const QImage::Format format : {QImage::Format_ARGB32, QImage::Format_RGBA8888}) {
    // The camera moves over a simple sketch on a large view: at every step a
    // small part of the view's pixels, not all of them (mitcad#8170).
    Layer layer;
    const QSize large(2560, 1440);
    const long long pixels = 2560LL * 1440;
    CHECK(layer.paint(large, [](QImage& image) { simpleSketch(image, 0.0); }, format, __LINE__) == pixels);
    for (int step = 1; step <= 4; ++step) {
      const double turn = 25.0 * step;
      const long long sent = layer.paint(large, [turn](QImage& image) { simpleSketch(image, turn); }, format, __LINE__);
      CHECK(sent > 0 && sent * 4 < pixels);
    }
    // The same paint again: nothing goes up.
    CHECK(layer.paint(large, [](QImage& image) { simpleSketch(image, 100.0); }, format, __LINE__) == 0);
    // A rubber band, on a view of another size: whole once, then its tiles,
    // from the second paint on (mitcad#4322).
    const QSize small(400, 300);
    const auto band = [](double y) {
      return [y](QImage& image) { rubberBand(image, QPointF(50.0, 100.0), QPointF(200.0, y)); };
    };
    CHECK(layer.paint(small, band(100.0), format, __LINE__) == 400LL * 300);
    for (int step = 1; step <= 4; ++step) {
      const long long sent = layer.paint(small, band(100.0 + 4.0 * step), format, __LINE__);
      CHECK(sent > 0 && sent <= 4LL * 2 * PictureTiles::kSide * PictureTiles::kSide);
    }
    // Let go (the layer hidden): nothing to compare with.
    layer.canvases.clear();
    CHECK(layer.canvases.previous().isNull());
    CHECK(layer.paint(small, band(116.0), format, __LINE__) == 400LL * 300);
  }
}

void refusedWhereThePictureCannotTakeThem() {
  QImage before = canvas();
  rubberBand(before, QPointF(50.0, 100.0), QPointF(200.0, 100.0));
  QImage now = canvas();
  rubberBand(now, QPointF(50.0, 100.0), QPointF(210.0, 104.0));
  const PictureTiles tiles = changedOf(now, before);
  const QImage::Format format = QImage::Format_ARGB32;
  QImage picture = before.convertToFormat(format);
  const QImage original = picture.copy();
  const uchar* wrapped = picture.constBits();
  // Each refusal leaves the picture as it was, in the same memory: the
  // layer then sends the whole picture.
  const auto untouched = [&] { return picture.constBits() == wrapped && samePixels(picture, original); };
  // A canvas that could not be allocated (a null image) or of another
  // size or format.
  CHECK(!mitcad::writeTiles(QImage(), tiles, format, picture, wrapped));
  CHECK(!mitcad::writeTiles(canvas(400, 200), tiles, format, picture, wrapped));
  CHECK(!mitcad::writeTiles(now.convertToFormat(QImage::Format_ARGB32), tiles, format, picture, wrapped));
  // A picture of another format than asked for, or none.
  CHECK(!mitcad::writeTiles(now, tiles, QImage::Format_RGBA8888, picture, wrapped));
  QImage none;
  CHECK(!mitcad::writeTiles(now, tiles, format, none, nullptr));
  // No tiles, or those of another picture.
  CHECK(!mitcad::writeTiles(now, PictureTiles(now.size()), format, picture, wrapped));
  PictureTiles other(QSize(500, 300));
  other.addAll();
  CHECK(!mitcad::writeTiles(now, other, format, picture, wrapped));
  CHECK(untouched());
  // Memory the view does not read.
  const QImage elsewhere = before.convertToFormat(format);
  CHECK(!mitcad::writeTiles(now, tiles, format, picture, elsewhere.constBits()));
  CHECK(!mitcad::writeTiles(now, tiles, format, picture, nullptr));
  // Pixels shared with another image: writing would copy them first, and
  // the view would go on reading the old ones (then freed with the other
  // image).
  {
    const QImage holder = picture;
    CHECK(!mitcad::writeTiles(now, tiles, format, picture, wrapped));
    CHECK(holder.constBits() == wrapped);
  }
  CHECK(untouched());
  // Taken again once nothing else holds them.
  CHECK(mitcad::writeTiles(now, tiles, format, picture, wrapped));
  CHECK(picture.constBits() == wrapped && samePixels(picture, now.convertToFormat(format)));
}

} // namespace

int pictureTilesTests() {
  areasOfTiles();
  changesFound();
  onlyWhatIsDrawnGoesUp();
  refusedWhereThePictureCannotTakeThem();
  return failures;
}
MITCAD_UNIT_TEST(pictureTilesTests);
