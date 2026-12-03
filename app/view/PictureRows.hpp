// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <cstring>

#include <QImage>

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

} // namespace mitcad
