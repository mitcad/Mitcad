// SPDX-License-Identifier: MIT
// Where the Simulate workspace's cards over the 3D view go (mitcad#6074;
// app/simulate/README.md "Labels and the legend"): a label beside the point
// it names, on the side its arrow points to so that it never lies on its own
// arrow, and on another side where it would cover an earlier label; that point's
// own mark; and the legend in the free area's lower left corner, clear of the
// cards there.
// Plain Qt, in the view's logical pixels with y down; read by the unit test
// view_label_place.
#pragma once

#include <optional>
#include <vector>

#include <QColor>
#include <QImage>
#include <QPoint>
#include <QPointF>
#include <QRect>
#include <QRectF>
#include <QSize>
#include <QSizeF>
#include <QString>

class QPainter;
class QPalette;

namespace mitcad {

// FarAbove and FarBelow: past the labels beside the same point.
enum class LabelSide { Right, Left, Above, Below, FarAbove, FarBelow };
// "right", "left", "above", "below", the far ones as the near: for the log.
QString labelSideName(LabelSide side);

// Between a label and the point it names: past a marker's dot.
constexpr qreal kLabelGap = 9.0;

// A point's own mark: a flat dot, or a ring whose middle shows what is under it.
enum class ViewMark { None, Dot, Ring };

// The mark in its color with a thin edge in `edge` around it, so that it is told
// from a surface of the same color; the point in the middle of the square image,
// cleared elsewhere. `radius` is the mark's without its edge, in logical pixels.
QImage viewMarkImage(ViewMark mark, const QColor& color, const QColor& edge, qreal radius, qreal ratio);
// The same drawn with the painter, its middle at `middle` (a report's picture,
// mitcad#6974).
void drawViewMark(QPainter& painter, const QPointF& middle, ViewMark mark, const QColor& color, const QColor& edge,
                  qreal radius);

// A card over the view, as the view's banner draws one: the window's
// colour a little see-through, a rounded border.
void drawViewCard(QPainter& painter, const QRectF& rect, const QPalette& palette);

// A label to place.
struct LabelSpot {
  QPointF at;    // the point it names, on the view
  QPointF along; // the way its arrow goes to that point; null: it has none
  QSizeF size;
};

// The label's box on that side of its point.
QRectF labelBox(const QPointF& at, const QSizeF& size, LabelSide side);

// A side for each label, in order: the first of its sides (where its arrow
// points, then across it, then back; without an arrow right, left, above,
// below; last a label's height farther above and below) that lies in `area`,
// off the boxes `keepOff` and off the labels before it. Where there is none,
// the first that is off the labels before it, else its first side.
std::vector<LabelSide> placeLabels(const std::vector<LabelSpot>& spots, const QRectF& area,
                                   const std::vector<QRectF>& keepOff);

// The top left corner of a card of `size` in the lower left corner of `free`,
// `margin` from its edges and from the cards `obstacles`: right of one that
// starts in the upper half (the Browser's rows), above one that starts lower
// (the navigation bar); else at the nearest place that is clear. The plain
// corner where there is none.
QPoint lowerLeftPlace(const QSize& size, const QRect& free, const std::vector<QRect>& obstacles, int margin);

// The top left corner of a card of `size` nearest to `wanted` in `free`, `margin`
// from its edges and from the cards `obstacles`; none where they leave no room
// (mitcad#8158: the color bar dragged in the view).
std::optional<QPoint> nearestPlace(const QSize& size, const QRect& free, const std::vector<QRect>& obstacles, int margin,
                                   const QPoint& wanted);

} // namespace mitcad
