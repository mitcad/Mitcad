// SPDX-License-Identifier: MIT
#include "EndFollower.hpp"

#include <QAbstractSlider>
#include <QScrollBar>

namespace mitcad {

EndFollower::EndFollower(QScrollBar* bar) : QObject(bar), m_bar(bar), m_last(bar->value()) {
  connect(bar, &QAbstractSlider::rangeChanged, this, [this](int, int) {
    if (m_following) {
      moveToEnd();
    }
  });
  connect(bar, &QAbstractSlider::valueChanged, this, [this](int value) { moved(value); });
}

void EndFollower::follow() {
  m_following = true;
  moveToEnd();
}

void EndFollower::moveToEnd() {
  m_moving = true;
  m_bar->setValue(m_bar->maximum());
  m_moving = false;
  m_last = m_bar->value();
}

void EndFollower::moved(int value) {
  const int last = m_last;
  m_last = value;
  if (m_moving) {
    return;
  }
  if (value >= m_bar->maximum()) {
    // At the very end (also where a shorter list put the bar).
    m_following = true;
  } else if (value < last) {
    // Scrolled back, even by a little (a trackpad's first pixels): the
    // reader's place is held.
    m_following = false;
  } else if (value >= m_bar->maximum() - kNearEnd) {
    // Back down to the end.
    m_following = true;
  }
}

} // namespace mitcad
