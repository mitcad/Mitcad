// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>
#include <cstddef>
#include <cstring>
#include <utility>
#include <vector>

#include <QImage>
#include <QRect>
#include <QSize>
#include <QtGlobal>

namespace mitcad {

// Square parts of a paint layer's picture (view/ViewPaintLayer.hpp), the last
// ones of a row or a column cut at the picture's edge: those that a paint drew
// on, or those that it changed.
//
// A layer's picture has the view's size, and most of it is empty: a sketch's
// curves are OCCT's, the overlay draws thin lines, small symbols and texts.
// Clearing, converting and uploading all of it takes time by the view's pixels,
// whatever is drawn: at each pointer move before mitcad#2997, and at each step
// of the camera in sketch mode before mitcad#8170. The layer handles only the
// tiles with something on them.
class PictureTiles {
public:
  static constexpr int kSide = 64; // pixels
  // More areas than this go up as one for each row of tiles: each is a call to
  // the driver.
  static constexpr std::size_t kMostAreas = 64;

  PictureTiles() = default;
  explicit PictureTiles(const QSize& picture)
      : m_picture(picture), m_columns((picture.width() + kSide - 1) / kSide),
        m_rows((picture.height() + kSide - 1) / kSide),
        m_has(static_cast<std::size_t>(m_columns) * static_cast<std::size_t>(m_rows), 0) {}

  const QSize& picture() const { return m_picture; }
  int columns() const { return m_columns; }
  int rows() const { return m_rows; }
  bool has(int column, int row) const { return m_has[index(column, row)] != 0; }
  void add(int column, int row) { m_has[index(column, row)] = 1; }
  void addAll() { std::fill(m_has.begin(), m_has.end(), static_cast<unsigned char>(1)); }
  bool empty() const {
    return std::none_of(m_has.begin(), m_has.end(), [](unsigned char one) { return one != 0; });
  }
  // These and those of `other`, tiles of a picture of the same size.
  void unite(const PictureTiles& other) {
    if (m_picture != other.m_picture) {
      *this = other;
      return;
    }
    for (std::size_t i = 0; i < m_has.size(); ++i) {
      m_has[i] = static_cast<unsigned char>(m_has[i] | other.m_has[i]);
    }
  }
  // A tile's pixels.
  QRect tile(int column, int row) const {
    const int x = column * kSide;
    const int y = row * kSide;
    return QRect(x, y, std::min(kSide, m_picture.width() - x), std::min(kSide, m_picture.height() - y));
  }
  // Their pixels in few areas that do not overlap: tiles side by side as one,
  // and those below them of the same width with them. Areas over kMostAreas
  // hold the tiles between them too.
  std::vector<QRect> areas() const {
    std::vector<QRect> all;
    for (int row = 0; row < m_rows; ++row) {
      for (int column = 0; column < m_columns; ++column) {
        if (!has(column, row)) {
          continue;
        }
        QRect run = tile(column, row);
        while (column + 1 < m_columns && has(column + 1, row)) {
          ++column;
          run = run.united(tile(column, row));
        }
        const auto above = std::find_if(all.begin(), all.end(), [&run](const QRect& one) {
          return one.bottom() + 1 == run.top() && one.left() == run.left() && one.right() == run.right();
        });
        if (above != all.end()) {
          above->setBottom(run.bottom());
        } else {
          all.push_back(run);
        }
      }
    }
    return all.size() > kMostAreas ? bands() : all;
  }

private:
  std::size_t index(int column, int row) const {
    return static_cast<std::size_t>(row) * static_cast<std::size_t>(m_columns) + static_cast<std::size_t>(column);
  }
  // For each row of tiles, from its first to its last one.
  std::vector<QRect> bands() const {
    std::vector<QRect> all;
    for (int row = 0; row < m_rows; ++row) {
      QRect band;
      for (int column = 0; column < m_columns; ++column) {
        if (has(column, row)) {
          band = band.united(tile(column, row));
        }
      }
      if (!band.isNull()) {
        all.push_back(band);
      }
    }
    return all;
  }

  QSize m_picture = QSize(0, 0);
  int m_columns = 0;
  int m_rows = 0;
  std::vector<unsigned char> m_has;
};

// The pixels of `areas` together.
inline long long pixelsOf(const std::vector<QRect>& areas) {
  long long pixels = 0;
  for (const QRect& area : areas) {
    pixels += static_cast<long long>(area.width()) * area.height();
  }
  return pixels;
}

// The tiles of `image` (32 bits a pixel, clear pixels all zero) that are not
// clear.
inline PictureTiles inkedTiles(const QImage& image) {
  PictureTiles tiles(image.size());
  const auto clear = [](const uchar* pixels, int count) {
    quint64 any = 0;
    int pixel = 0;
    for (; pixel + 1 < count; pixel += 2) {
      quint64 two = 0;
      std::memcpy(&two, pixels + static_cast<std::size_t>(pixel) * 4, sizeof(two));
      any |= two;
    }
    if (pixel < count) {
      quint32 last = 0;
      std::memcpy(&last, pixels + static_cast<std::size_t>(pixel) * 4, sizeof(last));
      any |= last;
    }
    return any == 0;
  };
  for (int y = 0; y < image.height(); ++y) {
    const uchar* const line = image.constScanLine(y);
    const int row = y / PictureTiles::kSide;
    for (int column = 0; column < tiles.columns(); ++column) {
      if (tiles.has(column, row)) {
        continue;
      }
      const int x = column * PictureTiles::kSide;
      if (!clear(line + static_cast<std::size_t>(x) * 4, std::min(PictureTiles::kSide, image.width() - x))) {
        tiles.add(column, row);
      }
    }
  }
  return tiles;
}

// The tiles in which `now` differs from `before`, where only `nowInk` and
// `beforeInk` of them are not clear: every tile when there is nothing to
// compare with (no picture before, another size or format).
inline PictureTiles changedTiles(const QImage& now, const PictureTiles& nowInk, const QImage& before,
                                 const PictureTiles& beforeInk) {
  PictureTiles changed(now.size());
  if (now.isNull() || before.isNull() || now.size() != before.size() || now.format() != before.format() ||
      nowInk.picture() != now.size() || beforeInk.picture() != now.size()) {
    changed.addAll();
    return changed;
  }
  for (int row = 0; row < changed.rows(); ++row) {
    for (int column = 0; column < changed.columns(); ++column) {
      if (!nowInk.has(column, row) && !beforeInk.has(column, row)) {
        continue;
      }
      const QRect tile = changed.tile(column, row);
      const std::size_t from = static_cast<std::size_t>(tile.x()) * 4;
      const std::size_t bytes = static_cast<std::size_t>(tile.width()) * 4;
      for (int y = tile.top(); y <= tile.bottom(); ++y) {
        if (std::memcmp(now.constScanLine(y) + from, before.constScanLine(y) + from, bytes) != 0) {
          changed.add(column, row);
          break;
        }
      }
    }
  }
  return changed;
}

// The canvas a paint layer paints into and the one it painted before
// (mitcad#2997, mitcad#4322): two pictures of the view's size, kept while the
// layer is shown and painted in turn, so that each paint is compared with the
// one before it. The one painted before is dropped only when its size is not
// the view's.
class PictureCanvases {
public:
  // The canvas for a paint of `pixels`, cleared: the one painted two paints
  // ago when it has that size, else a new one; null without memory for it.
  QImage& cleared(const QSize& pixels) {
    if (m_previous.image.size() != pixels) {
      m_previous = Canvas();
    }
    if (m_canvas.image.size() != pixels) {
      m_canvas = Canvas();
      m_canvas.image = QImage(pixels, QImage::Format_ARGB32_Premultiplied);
    }
    QImage& image = m_canvas.image;
    if (image.isNull()) {
      return image;
    }
    if (m_canvas.inkKnown) {
      for (const QRect& area : m_canvas.ink.areas()) {
        for (int y = area.top(); y <= area.bottom(); ++y) {
          std::memset(image.scanLine(y) + static_cast<std::size_t>(area.x()) * 4, 0,
                      static_cast<std::size_t>(area.width()) * 4);
        }
      }
    } else {
      image.fill(Qt::transparent);
    }
    m_canvas.inkKnown = false; // it is painted now
    return image;
  }
  // The tiles that the paint into the canvas changed from the one before.
  PictureTiles changed() {
    m_canvas.ink = inkedTiles(m_canvas.image);
    m_canvas.inkKnown = true;
    return changedTiles(m_canvas.image, m_canvas.ink, m_previous.image, m_previous.ink);
  }
  // The one painted before the canvas (null when there is none of the
  // canvas's size).
  const QImage& previous() const { return m_previous.image; }
  // The canvas just painted becomes the one painted before; the older one
  // is the next paint's canvas.
  void painted() {
    if (!m_canvas.inkKnown) {
      m_canvas.ink = PictureTiles(m_canvas.image.size());
      m_canvas.ink.addAll(); // not looked for (changed): anywhere
      m_canvas.inkKnown = true;
    }
    std::swap(m_canvas, m_previous);
  }
  // Both let go (the layer hidden or drawn as a widget).
  void clear() {
    m_canvas = Canvas();
    m_previous = Canvas();
  }

private:
  struct Canvas {
    QImage image;
    PictureTiles ink;      // the tiles that are not clear
    bool inkKnown = false; // of what the image holds now
  };
  Canvas m_canvas;
  Canvas m_previous;
};

// The tiles `tiles` of `canvas` (premultiplied ARGB32, as the layer paints)
// converted to `format` (straight ARGB32, B, G, R, A in memory on
// little-endian machines, or RGBA8888) and written into `picture` in place
// (mitcad#2997, mitcad#4675): `picture` is the picture the view draws, of
// the canvas's size and in `format`, and `wrapped` the memory the view's
// texture reads (the picture's own pixels, which the layer gave OCCT).
//
// False where it cannot take them, so that the layer sends the whole picture
// instead. With `picture` untouched: no canvas, picture or tiles, another size
// or format, rows not packed, or a picture whose pixels are shared or are not
// the memory the view reads (writing them would copy them first, and the view
// would go on reading the old ones). With some areas written: a conversion that
// gave no image, for it could not allocate one (mitcad#4675: its rows are null
// pointers, and copying from them faulted inside the repaint).
inline bool writeTiles(const QImage& canvas, const PictureTiles& tiles, QImage::Format format, QImage& picture,
                       const uchar* wrapped) {
  if (canvas.isNull() || canvas.format() != QImage::Format_ARGB32_Premultiplied || picture.isNull() ||
      picture.size() != canvas.size() || picture.format() != format || picture.depth() != 32 ||
      picture.bytesPerLine() != static_cast<qsizetype>(picture.width()) * 4 || tiles.picture() != canvas.size() ||
      tiles.empty() || !picture.isDetached() || wrapped == nullptr || picture.constBits() != wrapped) {
    return false;
  }
  // Not shared and not read-only: bits() copies nothing, so these are the
  // pixels the view reads.
  uchar* const pixels = picture.bits();
  if (pixels != wrapped) {
    return false;
  }
  const auto rowBytes = static_cast<std::size_t>(picture.bytesPerLine());
  for (const QRect& area : tiles.areas()) {
    const std::size_t from = static_cast<std::size_t>(area.x()) * 4;
    const std::size_t bytes = static_cast<std::size_t>(area.width()) * 4;
    const QImage part(canvas.constScanLine(area.y()) + from, area.width(), area.height(), canvas.bytesPerLine(),
                      QImage::Format_ARGB32_Premultiplied);
    const QImage straight = part.convertToFormat(format);
    if (straight.isNull() || straight.size() != part.size() || straight.format() != format ||
        static_cast<std::size_t>(straight.bytesPerLine()) < bytes) {
      return false;
    }
    for (int row = 0; row < area.height(); ++row) {
      std::memcpy(pixels + static_cast<std::size_t>(area.y() + row) * rowBytes + from, straight.constScanLine(row),
                  bytes);
    }
  }
  return true;
}

} // namespace mitcad
