// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QObject>
#include <QPointF>
#include <QPointer>

class QMouseEvent;
class QWidget;

namespace mitcad {

// A double-click in the 3D view whose first click brought a card up under
// the pointer (mitcad#7652): the Floating layout's selection card comes over
// what was just selected when that lies where the card stands, and the
// second press then reached the card, which took it (a word of its text was
// selected) while the view's double-click did nothing. The second press
// belongs to the view, as its first did: it goes there, and the moves and
// the release that follow it do too.
//
// Only a left double-click whose first press the view took, and only from a
// GlassCard of the view's own window: a double-click that began on a card, a
// popup's and a dialog's stay where they are.
class CardSecondPress : public QObject {
public:
  explicit CardSecondPress(QWidget* view, QObject* parent = nullptr);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void pass(QMouseEvent* event);

  QPointer<QWidget> m_view;
  // Where the view took the latest left press (global); none after a press
  // anywhere else.
  std::optional<QPointF> m_press;
  // The second press went to the view: so does what follows, to its release.
  bool m_held = false;
  // The view's copy is on its way.
  bool m_passing = false;
};

} // namespace mitcad
