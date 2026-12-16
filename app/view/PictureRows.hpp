// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <cstring>
#include <utility>

#include <QImage>
#include <QSize>

namespace mitcad {

// The rows of a paint layer's picture that a paint changed (mitcad#2997,
// view/ViewPaintLayer.hpp): from `top` to one before `bottom`.
//
// A sketch tool's preview that follows the pointer (a Line's rubber band,
// its fields' places, the pointer's place over the badge) changes a few
// rows of the view-sized picture at each move. Converting and uploading the
// whole picture for each move cost the same as a camera move, in pixels of
// the view: on a large screen milliseconds per move on the UI thread and the
// bus, and the preview trailed fast pointer moves. The layer finds the rows
// that changed and converts and uploads only those.
struct PictureRows {
  int top = 0;
  int bottom = 0; // one past the last changed row

  bool empty() const { return bottom <= top; }
  int count() const { return empty() ? 0 : bottom - top; }
  // These rows and those of `other` (and those between them).
  PictureRows united(const PictureRows& other) const {
    if (empty()) {
      return other;
    }
    if (other.empty()) {
      return *this;
    }
    return PictureRows{top < other.top ? top : other.top, bottom > other.bottom ? bottom : other.bottom};
  }
};

// The rows in which `now` differs from `before`, compared byte for byte:
// none when the two are the same; every row of `now` when they differ in
// size or format or `before` is null (nothing to compare with).
inline PictureRows changedRows(const QImage& now, const QImage& before) {
  const int height = now.height();
  if (now.isNull() || before.isNull() || now.size() != before.size() || now.format() != before.format()) {
    return PictureRows{0, height};
  }
  const auto bytes =
      (static_cast<std::size_t>(now.width()) * static_cast<std::size_t>(now.depth()) + 7) / static_cast<std::size_t>(8);
  const auto same = [&](int row) {
    return std::memcmp(now.constScanLine(row), before.constScanLine(row), bytes) == 0;
  };
  int top = 0;
  while (top < height && same(top)) {
    ++top;
  }
  if (top == height) {
    return PictureRows{};
  }
  int bottom = height;
  while (bottom > top + 1 && same(bottom - 1)) {
    --bottom;
  }
  return PictureRows{top, bottom};
}

// Whether changed rows go up on their own (true) or with the whole picture
// (false): when most of the picture changed, as at a camera move, the whole
// picture goes up as before (one conversion and upload, no comparison
// saved).
inline bool uploadsRows(const PictureRows& rows, int height) {
  return !rows.empty() && height > 0 && static_cast<long long>(rows.count()) * 4 <= static_cast<long long>(height) * 3;
}

// The canvas a paint layer paints into and the one it painted before
// (mitcad#2997, mitcad#4322): two pictures of the view's size, kept while
// the layer is shown and painted in turn, so that changedRows() compares
// each paint with the one before it.
//
// The one painted before is dropped only when its size is not the view's.
// Before mitcad#4322 a new canvas also dropped it: the paint after a whole
// picture went up (the first one, with no picture before it to swap in)
// made a new canvas, so it had nothing to compare with and sent the whole
// picture again, and so on at every paint; a sketch curve's drag uploaded
// the whole view-sized picture at each step.
class PictureCanvases {
public:
  // The canvas for a paint of `pixels`, not cleared: the one painted two
  // paints ago when it has that size, else a new one.
  QImage& canvas(const QSize& pixels) {
    if (m_previous.size() != pixels) {
      m_previous = QImage();
    }
    if (m_canvas.size() != pixels) {
      m_canvas = QImage(pixels, QImage::Format_ARGB32_Premultiplied);
    }
    return m_canvas;
  }
  // The one painted before the canvas (null when there is none of the
  // canvas's size).
  const QImage& previous() const { return m_previous; }
  // The canvas just painted becomes the one painted before; the older one
  // is the next paint's canvas.
  void painted() { std::swap(m_canvas, m_previous); }
  // Both let go (the layer hidden or drawn as a widget).
  void clear() {
    m_canvas = QImage();
    m_previous = QImage();
  }

private:
  QImage m_canvas;
  QImage m_previous;
};

// The rows `rows` of `canvas` (premultiplied ARGB32, as the layer paints)
// converted to `format` (straight ARGB32, B, G, R, A in memory on
// little-endian machines, or RGBA8888) and written into `picture` in place
// (mitcad#2997, mitcad#4675): `picture` is the picture the view draws, of
// the canvas's size and in `format`, and `wrapped` the memory the view's
// texture reads (the picture's own pixels, which the layer gave OCCT).
//
// False, with `picture` untouched, where it cannot take them, so that the
// layer sends the whole picture instead: no canvas or picture, another size
// or format, rows not packed, rows outside the picture, a picture whose
// pixels are shared or are not the memory the view reads (writing them
// would copy them first, and the view would go on reading the old ones),
// or a conversion that gave no image. That last one is the case of
// mitcad#4675: a conversion that cannot allocate its image gives a null
// one, whose rows are null pointers, and copying from them faulted inside
// the repaint (an access violation in the C runtime's memory copy).
inline bool writeRows(const QImage& canvas, const PictureRows& rows, QImage::Format format, QImage& picture,
                      const uchar* wrapped) {
  if (canvas.isNull() || canvas.format() != QImage::Format_ARGB32_Premultiplied || picture.isNull() ||
      picture.size() != canvas.size() || picture.format() != format || picture.depth() != 32 ||
      picture.bytesPerLine() != static_cast<qsizetype>(picture.width()) * 4 || rows.empty() || rows.top < 0 ||
      rows.bottom > picture.height() || !picture.isDetached() || wrapped == nullptr ||
      picture.constBits() != wrapped) {
    return false;
  }
  const QImage band(canvas.constScanLine(rows.top), canvas.width(), rows.count(), canvas.bytesPerLine(),
                    QImage::Format_ARGB32_Premultiplied);
  const QImage straight = band.convertToFormat(format);
  const auto bytes = static_cast<std::size_t>(picture.width()) * 4;
  if (straight.isNull() || straight.size() != band.size() || straight.format() != format ||
      static_cast<std::size_t>(straight.bytesPerLine()) < bytes) {
    return false;
  }
  // Not shared and not read-only: bits() copies nothing, so these are the
  // pixels the view reads.
  uchar* const pixels = picture.bits();
  if (pixels != wrapped) {
    return false;
  }
  const auto rowBytes = static_cast<std::size_t>(picture.bytesPerLine());
  for (int row = 0; row < rows.count(); ++row) {
    std::memcpy(pixels + static_cast<std::size_t>(rows.top + row) * rowBytes, straight.constScanLine(row), bytes);
  }
  return true;
}

} // namespace mitcad
