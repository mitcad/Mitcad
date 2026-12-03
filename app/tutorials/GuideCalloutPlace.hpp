// SPDX-License-Identifier: MIT
#pragma once

// The guide step's callout moved by hand (mitcad#3133, GitHub
// mitcad/Mitcad#1086, docs/tutorials.md "Moving the callout"): a left drag on
// the callout (not on its Leave Tutorial) puts it where the user wants it,
// for that step only; a double-click on it, or the next step, places it
// beside the target again. The chosen place is kept as chosen and moved into
// the window each time it is placed, so a smaller window keeps the whole
// callout shown and a larger one gives the chosen place back. Plain Qt Core.

#include <algorithm>

#include <QPoint>
#include <QSize>

namespace mitcad {

// The top-left corner `at` of a `size` rectangle moved into an `area` of
// that size at the origin (to its top-left where it does not fit).
inline QPoint guideKeptIn(const QPoint& at, const QSize& size, const QSize& area) {
  return QPoint(std::clamp(at.x(), 0, std::max(0, area.width() - size.width())),
                std::clamp(at.y(), 0, std::max(0, area.height() - size.height())));
}

class GuideCalloutPlace {
public:
  // A new step, or a double-click on the callout: placed beside the target
  // again, a press under way forgotten.
  void reset() {
    m_moved = false;
    m_pressed = false;
    m_dragging = false;
  }
  // Whether the user moved the callout during this step.
  bool moved() const { return m_moved; }
  // Whether a left press on the callout is under way.
  bool pressed() const { return m_pressed; }
  // Whether that press has become a drag.
  bool dragging() const { return m_dragging; }

  // A left press at `global` (screen coordinates) with the callout's
  // top-left at `topLeft` (its window's coordinates).
  void press(const QPoint& global, const QPoint& topLeft) {
    m_pressed = true;
    m_dragging = false;
    m_press = global;
    m_origin = topLeft;
  }
  // The pointer at `global` with the button held: true when the callout
  // follows it, once it moved `threshold` pixels (the system's drag
  // distance) from the press; a smaller move leaves it where it is.
  bool move(const QPoint& global, int threshold) {
    if (!m_pressed) {
      return false;
    }
    const QPoint delta = global - m_press;
    if (!m_dragging && delta.manhattanLength() < threshold) {
      return false;
    }
    m_dragging = true;
    m_moved = true;
    m_chosen = m_origin + delta;
    return true;
  }
  // The button went up: true when the press was a drag.
  bool release() {
    const bool dragged = m_pressed && m_dragging;
    m_pressed = false;
    m_dragging = false;
    return dragged;
  }

  // Where a `size` callout goes in an `area` window while moved(): the
  // chosen place, moved into the window.
  QPoint place(const QSize& size, const QSize& area) const { return guideKeptIn(m_chosen, size, area); }

private:
  bool m_moved = false;
  bool m_pressed = false;
  bool m_dragging = false;
  QPoint m_press;
  QPoint m_origin;
  QPoint m_chosen;
};

} // namespace mitcad
