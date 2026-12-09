// SPDX-License-Identifier: MIT
#pragma once

// What the screen shows of a widget that lies in scroll areas, and a scroll
// that brings it into their views (mitcad#3801: a tutorial step's target
// on a command panel's input scrolled out of the panel's page outlined the
// timeline under the place the input would have had). Plain Qt Widgets,
// header only (app.unit's guide_input_view tests them).

#include <QPoint>
#include <QRect>
#include <QScrollArea>
#include <QScrollBar>
#include <QWidget>

namespace mitcad {

// `area` of `widget` (in the widget's own coordinates) as the screen shows
// it, in global coordinates: clipped by every widget it lies in up to its
// window (a long panel's page, the card or dock it is in), so that a control
// scrolled out of a page's view has none of it and a control half in view
// has that half. Null when the widget is not shown or none of it is in view.
inline QRect shownPart(const QWidget* widget, const QRect& area) {
  if (widget == nullptr || !widget->isVisible() || area.isEmpty()) {
    return QRect();
  }
  QRect shown(widget->mapToGlobal(area.topLeft()), area.size());
  for (const QWidget* above = widget; !above->isWindow();) {
    above = above->parentWidget();
    if (above == nullptr) {
      break;
    }
    shown &= QRect(above->mapToGlobal(QPoint(0, 0)), above->size());
    if (shown.isEmpty()) {
      return QRect();
    }
  }
  return shown;
}

// Scrolls every scroll area `widget` lies in, the innermost first,
// vertically and as little as it takes to show the widget whole with `room`
// pixels of what is round it (from its top when it is higher than the
// view). Never sideways: a panel's page does not scroll sideways
// (CommandDockWidth.cpp). True when a scroll bar moved.
inline bool scrollIntoView(const QWidget* widget, int room) {
  bool moved = false;
  if (widget == nullptr) {
    return moved;
  }
  for (QWidget* above = widget->parentWidget(); above != nullptr; above = above->parentWidget()) {
    auto* area = qobject_cast<QScrollArea*>(above);
    if (area == nullptr || area->widget() == nullptr || !area->widget()->isAncestorOf(widget)) {
      continue;
    }
    const int view = area->viewport()->height();
    if (view <= 0) {
      continue;
    }
    // In the page's own coordinates, which a scroll does not change; the
    // view shows [value, value + view) of them.
    const int top = widget->mapTo(area->widget(), QPoint(0, 0)).y();
    const int bottom = top + widget->height();
    QScrollBar* bar = area->verticalScrollBar();
    const int was = bar->value();
    int value = was;
    if (bottom + room > value + view) {
      value = bottom + room - view;
    }
    if (top - room < value) {
      value = top - room;
    }
    bar->setValue(value); // kept within the bar's range by the bar
    moved = moved || bar->value() != was;
  }
  return moved;
}

} // namespace mitcad
