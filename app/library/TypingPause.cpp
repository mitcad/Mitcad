// SPDX-License-Identifier: MIT
#include "TypingPause.hpp"

#include <utility>

namespace mitcad {

TypingPause::TypingPause(std::function<void(const QString&)> run, QObject* parent, int pause)
    : QObject(parent), m_run(std::move(run)) {
  m_timer.setSingleShot(true);
  m_timer.setInterval(pause);
  connect(&m_timer, &QTimer::timeout, this, [this] {
    if (m_run) {
      m_run(m_text);
    }
  });
}

void TypingPause::typed(const QString& text) {
  m_text = text;
  m_timer.start();
}

void TypingPause::now(const QString& text) {
  m_timer.stop();
  m_text = text;
  if (m_run) {
    m_run(m_text);
  }
}

void TypingPause::flush() {
  if (m_timer.isActive()) {
    now(m_text);
  }
}

} // namespace mitcad
