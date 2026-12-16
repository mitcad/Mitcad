// SPDX-License-Identifier: MIT
#include "CompactCaret.hpp"

#include <QBrush>
#include <QPainter>
#include <QPen>

namespace mitcad {

QPainterPath compactCaretPath(const QPointF& center) {
  QPainterPath caret;
  caret.moveTo(center + QPointF(-3, -1.5));
  caret.lineTo(center + QPointF(0, 1.5));
  caret.lineTo(center + QPointF(3, -1.5));
  return caret;
}

QColor compactCaretInk(const QPalette& palette, bool enabled) {
  QColor ink = palette.color(QPalette::WindowText);
  ink.setAlpha(enabled ? 190 : 90);
  return ink;
}

void paintCompactCaret(QPainter& painter, const QPalette& palette, const QPointF& center, bool enabled) {
  const QPen pen = painter.pen();
  const QBrush brush = painter.brush();
  painter.setPen(QPen(compactCaretInk(palette, enabled), kCompactCaretPen, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
  painter.setBrush(Qt::NoBrush);
  painter.drawPath(compactCaretPath(center));
  painter.setPen(pen);
  painter.setBrush(brush);
}

} // namespace mitcad
