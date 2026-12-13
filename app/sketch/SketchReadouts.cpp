// SPDX-License-Identifier: MIT
#include "SketchReadouts.hpp"

#include <algorithm>

#include "../framework/Theme.hpp"

namespace mitcad::sketch {

namespace {

// How opaque the readouts' fill is: the view shows a little through it.
constexpr int kReadoutFillAlpha = 220;

} // namespace

ReadoutLook readoutLook(bool dark) {
  ReadoutLook look;
  look.fill = themeColor(ColorRole::Surface, dark);
  look.fill.setAlpha(kReadoutFillAlpha);
  look.text = themeColor(ColorRole::Text, dark);
  look.outline = themeColor(ColorRole::PopupBorder, dark);
  look.conflict = themeColor(ColorRole::ErrorBorder, dark);
  return look;
}

QColor readoutFillOver(const ReadoutLook& look, const QColor& background) {
  const double a = look.fill.alphaF();
  const auto mix = [a](double over, double under) { return a * over + (1.0 - a) * under; };
  return QColor::fromRgbF(static_cast<float>(mix(look.fill.redF(), background.redF())),
                          static_cast<float>(mix(look.fill.greenF(), background.greenF())),
                          static_cast<float>(mix(look.fill.blueF(), background.blueF())));
}

double readoutWidth(double badge, double pointer, double size, bool sizeShown) {
  return std::max({badge, pointer, sizeShown ? size : 0.0});
}

ReadoutRows readoutRowsFromTop(const QPointF& topLeft, double width, double rowHeight, bool sizeShown, double gap) {
  ReadoutRows rows;
  rows.pointer = QRectF(topLeft.x(), topLeft.y(), width, rowHeight);
  double below = rows.pointer.bottom() + gap;
  if (sizeShown) {
    rows.size = QRectF(topLeft.x(), below, width, rowHeight);
    below = rows.size.bottom() + gap;
  }
  rows.badge = QRectF(topLeft.x(), below, width, rowHeight);
  return rows;
}

ReadoutRows readoutRowsFromBottomRight(const QPointF& bottomRight, double width, double rowHeight, bool sizeShown,
                                       double gap) {
  ReadoutRows rows;
  const double left = bottomRight.x() - width;
  rows.badge = QRectF(left, bottomRight.y() - rowHeight, width, rowHeight);
  double above = rows.badge.top() - gap;
  if (sizeShown) {
    rows.size = QRectF(left, above - rowHeight, width, rowHeight);
    above = rows.size.top() - gap;
  }
  rows.pointer = QRectF(left, above - rowHeight, width, rowHeight);
  return rows;
}

} // namespace mitcad::sketch
