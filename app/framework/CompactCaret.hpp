// SPDX-License-Identifier: MIT
// The top bar's ˅ (mitcad#5008, docs/ui-conventions.md "12. The top bar"):
// one thin caret drawn the same way by every button of the bar that shows
// one, the compact project, account and assistant indicators after their
// icon and the open designs' list button after the tabs, instead of a copy
// of it in each, or a character of the platform's font whose shape and
// size differ from the indicators'.
#pragma once

#include <QColor>
#include <QPainterPath>
#include <QPalette>
#include <QPointF>

class QPainter;

namespace mitcad {

// The caret's room after a compact indicator's icon, in pixels.
inline constexpr int kCompactCaretRoom = 12;
// The caret's pen width, in pixels.
inline constexpr qreal kCompactCaretPen = 1.5;

// The caret's line: a ˅ 6 px wide and 3 px high, centered on `center`, from
// its upper left end through its tip to its upper right end.
QPainterPath compactCaretPath(const QPointF& center);

// The caret's ink: the palette's window text, a little quieter than the
// text (alpha 190), and quieter still (alpha 90) on a disabled button.
QColor compactCaretInk(const QPalette& palette, bool enabled = true);

// Draws the caret centered on `center`: its line in a round-capped,
// round-joined pen of kCompactCaretPen in compactCaretInk, without a fill.
// The painter's pen and brush are restored afterwards.
void paintCompactCaret(QPainter& painter, const QPalette& palette, const QPointF& center, bool enabled = true);

} // namespace mitcad
