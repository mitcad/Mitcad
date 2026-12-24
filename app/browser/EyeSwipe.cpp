// SPDX-License-Identifier: MIT
#include "EyeSwipe.hpp"

#include <algorithm>
#include <utility>

namespace mitcad::eye_swipe {

bool sameGroup(const Group& first, const Group& row) { return first.type == row.type && first.parent == row.parent; }

Pass pass(const Row& row, bool show) {
  // Dimmed rows keep their own click's rules (toggleIsolated,
  // showHiddenParents): a swipe passes them by.
  if (row.isolatedOut) {
    return Pass::Isolated;
  }
  if (row.hiddenWithParent) {
    return Pass::HiddenWithParent;
  }
  if (row.shown == show) {
    return Pass::Already;
  }
  if (row.followsCondition) {
    return Pass::Condition;
  }
  return Pass::Set;
}

Label label(const QVector<Kind>& kinds) {
  const auto all = [&kinds](Kind kind) {
    return !kinds.isEmpty() && std::all_of(kinds.begin(), kinds.end(), [kind](Kind each) { return each == kind; });
  };
  if (all(Kind::Body)) {
    return Label::Bodies;
  }
  if (all(Kind::Occurrence)) {
    return Label::Components;
  }
  return Label::Selection;
}

void Passed::start(const QString& first) {
  m_keys.clear();
  m_keys.insert(first);
}

QStringList Passed::take(const QStringList& keys) {
  QStringList taken;
  for (const QString& key : keys) {
    if (!key.isEmpty() && !m_keys.contains(key)) {
      m_keys.insert(key);
      taken << key;
    }
  }
  return taken;
}

QString endLine(const QString& first, bool show, const QStringList& set, const QStringList& left) {
  QString line = QStringLiteral("Eye swipe %1: %2 %3")
                     .arg(first, show ? QStringLiteral("shown") : QStringLiteral("hidden"))
                     .arg(set.size());
  if (!set.isEmpty()) {
    line += QStringLiteral(" (%1)").arg(set.join(QStringLiteral(", ")));
  }
  if (!left.isEmpty()) {
    line += QStringLiteral("; left %1 (%2)").arg(left.size()).arg(left.join(QStringLiteral(", ")));
  }
  return line;
}

QString otherGroupLine(const QString& row) { return QStringLiteral("Eye swipe row %1: other group").arg(row); }

QString takenBackLine(const QString& first, int rows) {
  return QStringLiteral("Eye swipe %1: taken back %2").arg(first).arg(rows);
}

int scrollDirection(int y, int height, int band) {
  if (height <= 0) {
    return 0;
  }
  // A short list's band is at most a third of it: the middle stays still.
  const int edge = std::max(1, std::min(band, height / 3));
  if (y < edge) {
    return -1;
  }
  if (y >= height - edge) {
    return 1;
  }
  return 0;
}

InOrder::InOrder(std::function<bool()> busy, std::function<void(Call)> later)
    : m_busy(std::move(busy)), m_later(std::move(later)) {}

void InOrder::call(Call call) {
  m_calls.push_back(std::move(call));
  run();
}

void InOrder::run() {
  // A call made while another runs waits for it: the loop below takes it.
  if (m_running) {
    return;
  }
  m_running = true;
  while (!m_calls.empty() && !m_busy()) {
    Call next = std::move(m_calls.front());
    m_calls.pop_front();
    next();
  }
  m_running = false;
  // The model busy: the rest once it is idle, in the same order.
  if (!m_calls.empty() && !m_scheduled) {
    m_scheduled = true;
    m_later([this] {
      m_scheduled = false;
      run();
    });
  }
}

} // namespace mitcad::eye_swipe
