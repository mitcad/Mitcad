// SPDX-License-Identifier: MIT
#pragma once

// The 2D sketch editor's readouts at the view's lower corner (mitcad#4493,
// GitHub mitcad/Mitcad#1573): the pointer's place, the view's size (Show
// viewport size, mitcad#3234) and the solve status badge. They follow the
// app's theme, Light or Dark, whatever background the 3D view has, all
// three in one text color, and are one width, the widest row's. Plain Qt
// (QtGui's colors and Qt Core's geometry) with the theme's role table:
// the app's unit tests take this file with Theme.cpp.

#include <QColor>
#include <QPointF>
#include <QRectF>

namespace mitcad::sketch {

// The readouts' colors in the light (`dark` false) or the dark theme, from
// the theme's roles: the fill (Surface, translucent), the words of every
// row (Text), the boxes' outline (PopupBorder) and the badge's outline
// while constraints conflict (ErrorBorder, drawn wider).
struct ReadoutLook {
  QColor fill;
  QColor text;
  QColor outline;
  QColor conflict;
};
ReadoutLook readoutLook(bool dark);

// The width of the conflict's outline and of the others, in pixels.
constexpr double kReadoutOutline = 1.0;
constexpr double kReadoutConflictOutline = 2.0;

// The fill as it is seen over `background` (its alpha blended).
QColor readoutFillOver(const ReadoutLook& look, const QColor& background);

// The rows laid out one above the other, each the same width: the
// pointer's place on top, the view's size under it (an empty rectangle
// when that row is not shown) and the badge at the bottom, `gap` pixels
// apart. `width` is the widest row's (readoutWidth).
struct ReadoutRows {
  QRectF pointer;
  QRectF size;
  QRectF badge;
};

// The width every shown row takes: the widest of the badge's, the
// pointer's place's and, when `sizeShown`, the view size's.
double readoutWidth(double badge, double pointer, double size, bool sizeShown);

// The rows from the block's top left (Floating: the block placed clear of
// the cards) and from the badge's bottom right (Docked: at the view's
// lower right).
ReadoutRows readoutRowsFromTop(const QPointF& topLeft, double width, double rowHeight, bool sizeShown, double gap);
ReadoutRows readoutRowsFromBottomRight(const QPointF& bottomRight, double width, double rowHeight, bool sizeShown,
                                       double gap);

} // namespace mitcad::sketch
