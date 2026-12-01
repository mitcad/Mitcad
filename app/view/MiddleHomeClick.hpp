// SPDX-License-Identifier: MIT
#pragma once

#include <cmath>
#include <optional>

#include <QPointF>
#include <Qt>

namespace mitcad {

// A middle-button double-click in the 3D view shows the home view
// (mitcad#2663, GitHub mitcad/Mitcad#762), as Home does, in every
// navigation scheme: two clicks of the middle button alone, without keys,
// neither of them moved farther than a drag starts. The second press is
// held back from the view's navigation until its release (the home view)
// or until it moves or another button comes (a drag: the view gets the
// held press then, where it was pressed, and the navigation goes on as for
// any middle drag). A single middle click, a middle drag and the gestures
// with keys reach the view's navigation as before, and the double-click
// picks nothing. Plain logic, without the view, for the unit test.
class MiddleHomeClick {
public:
  enum class Step {
    Pass, // the view takes the event as before
    Hold, // the double-click's second press or its move within the drag distance: not for the view
    Home, // the double-click released where it was pressed: the home view
    Drag, // the held press becomes a drag: the view gets it first (heldAt()), then this event
  };

  // `dragPixels`: how far a click may move and still be a click (the view
  // gives its own, kDragPixels of OcctViewer.cpp).
  explicit MiddleHomeClick(double dragPixels = 4.0) : m_dragPixels(dragPixels) {}

  // A press, `doubleClick` for Qt's double-click press (the second press
  // within the system's double-click time and distance).
  Step press(bool doubleClick, Qt::MouseButton button, Qt::MouseButtons buttons, Qt::KeyboardModifiers keys,
             const QPointF& at) {
    if (m_holding) {
      // Another button with the held one: a gesture of two buttons.
      m_holding = false;
      forgetClick();
      return Step::Drag;
    }
    const auto anyKey = Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier;
    const bool plainMiddle = button == Qt::MiddleButton && buttons == Qt::MiddleButton && !(keys & anyKey);
    if (!plainMiddle) {
      forgetClick();
      return Step::Pass;
    }
    if (doubleClick && m_stillClick) {
      forgetClick();
      m_holding = true;
      m_heldAt = at;
      return Step::Hold;
    }
    // A first click, or a press Qt does not take for a double-click.
    m_stillClick = false;
    m_firstPress = at;
    return Step::Pass;
  }

  // A move with `buttons` held.
  Step move(const QPointF& at, Qt::MouseButtons buttons) {
    if (m_holding) {
      if (!buttons.testFlag(Qt::MiddleButton)) {
        cancel(); // a release the view did not get
        return Step::Pass;
      }
      if (beyond(at, m_heldAt)) {
        m_holding = false;
        return Step::Drag;
      }
      return Step::Hold;
    }
    if (m_firstPress && beyond(at, *m_firstPress)) {
      m_firstPress.reset(); // a drag, not a click
    }
    return Step::Pass;
  }

  // A release; `buttons` are the ones still held.
  Step release(Qt::MouseButton button, Qt::MouseButtons buttons, const QPointF& at) {
    if (button != Qt::MiddleButton) {
      if (!m_holding) {
        forgetClick();
      }
      return Step::Pass;
    }
    if (m_holding) {
      m_holding = false;
      return beyond(at, m_heldAt) ? Step::Drag : Step::Home;
    }
    m_stillClick = m_firstPress && buttons == Qt::NoButton && !beyond(at, *m_firstPress);
    m_firstPress.reset();
    return Step::Pass;
  }

  // The gesture cut off (a lost release, the window deactivated).
  void cancel() {
    m_holding = false;
    forgetClick();
  }

  bool holding() const { return m_holding; }
  // Where the held press was, also after a Drag ended the hold.
  QPointF heldAt() const { return m_heldAt; }

private:
  bool beyond(const QPointF& at, const QPointF& from) const {
    return std::hypot(at.x() - from.x(), at.y() - from.y()) > m_dragPixels;
  }
  void forgetClick() {
    m_firstPress.reset();
    m_stillClick = false;
  }

  double m_dragPixels;
  // The first click's press, while it may still be a click.
  std::optional<QPointF> m_firstPress;
  // The last middle click was released where it was pressed.
  bool m_stillClick = false;
  bool m_holding = false;
  QPointF m_heldAt;
};

} // namespace mitcad
