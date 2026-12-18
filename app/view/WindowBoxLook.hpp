// SPDX-License-Identifier: MIT
#pragma once

// How a window selection's box looks while it is dragged (mitcad#3651 on
// the drawing sheet, mitcad#5419 in the 3D view and sketch mode): one look
// for both, so that the two do not drift apart. The line type tells the
// directions apart, not the colour (docs/ui-conventions.md, "4. Colors"):
//   - dragged to the right (a window: what lies inside) a solid line;
//   - dragged to the left (a crossing: also what it crosses) a dashed line;
// both in the selection's colour, 1 logical pixel wide, over a faint fill
// of the same colour.

#include <QColor>
#include <QString>
#include <Qt>

namespace mitcad {

// The fill's alpha (of 255) over the view or the sheet.
constexpr int kWindowBoxFillAlpha = 30;
// The outline's width in logical pixels (times the device pixel ratio
// where the drawing takes device pixels).
constexpr double kWindowBoxLineWidth = 1.0;

struct WindowBoxLook {
  bool crossing = false;
  QColor line;
  QColor fill;

  Qt::PenStyle penStyle() const { return crossing ? Qt::DashLine : Qt::SolidLine; }
  // The log's word for the direction ("window" or "crossing").
  QString name() const { return crossing ? QStringLiteral("crossing") : QStringLiteral("window"); }
  // The log's word for the line ("solid" or "dashed").
  QString lineName() const { return crossing ? QStringLiteral("dashed") : QStringLiteral("solid"); }
};

// The look of a box dragged from x = from to x = to in the given selection
// colour: a crossing while the pointer is left of where the press was.
inline bool windowBoxCrossing(double from, double to) { return to < from; }

inline WindowBoxLook windowBoxLook(const QColor& selection, bool crossing) {
  WindowBoxLook look;
  look.crossing = crossing;
  look.line = QColor(selection.rgb()); // opaque
  look.fill = look.line;
  look.fill.setAlpha(kWindowBoxFillAlpha);
  return look;
}

} // namespace mitcad
