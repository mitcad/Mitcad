// SPDX-License-Identifier: MIT
#include "HeldKeyWatch.hpp"

#include <QEvent>
#include <QKeyEvent>
#include <QTimer>

namespace mitcad {

HeldKeyWatch::HeldKeyWatch(QObject* parent) : QObject(parent) {}

void HeldKeyWatch::note(const QKeyEvent& event) {
  if (event.type() == QEvent::KeyRelease) {
    if (!event.isAutoRepeat()) {
      m_releasedKey = event.key();
      m_releasedAt = event.timestamp();
    }
    return;
  }
  if (event.type() != QEvent::KeyPress && event.type() != QEvent::ShortcutOverride) {
    return;
  }
  m_repeating = event.isAutoRepeat() ||
                (event.timestamp() != 0 && event.key() == m_releasedKey && event.timestamp() == m_releasedAt);
  if (m_repeating && !m_clearQueued) {
    m_clearQueued = true;
    // Its shortcut runs while the press is handled; later starts are not
    // the press's.
    QTimer::singleShot(0, this, [this] {
      m_clearQueued = false;
      m_repeating = false;
    });
  }
}

bool HeldKeyWatch::eventFilter(QObject* watched, QEvent* event) {
  const QEvent::Type type = event->type();
  if (type == QEvent::KeyPress || type == QEvent::KeyRelease || type == QEvent::ShortcutOverride) {
    note(*static_cast<const QKeyEvent*>(event));
  }
  return QObject::eventFilter(watched, event);
}

} // namespace mitcad
