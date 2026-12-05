// SPDX-License-Identifier: MIT
#include "framework/BodyCycle.hpp"

namespace mitcad {

QString BodyCycle::stepId(Step step) {
  switch (step) {
  case Step::FocusedSeeThrough:
    return QStringLiteral("focused");
  case Step::OthersSeeThrough:
    return QStringLiteral("others");
  case Step::Highlight:
    break;
  }
  return QStringLiteral("highlight");
}

BodyCycle::Step BodyCycle::stepOf(const QString& id) {
  if (id == QLatin1String("focused")) {
    return Step::FocusedSeeThrough;
  }
  if (id == QLatin1String("others")) {
    return Step::OthersSeeThrough;
  }
  return Step::Highlight;
}

BodyCycle::Move BodyCycle::advance(const QVector<CyclePlace>& shown) {
  if (!isActive()) {
    if (shown.isEmpty()) {
      return Move::Empty;
    }
    m_visited.clear();
    m_current = shown.constFirst();
    m_visited.insert(m_current.key());
    return Move::Started;
  }
  // After the current one while it is still shown, else from the start:
  // what came before it was focused already.
  const qsizetype at = shown.indexOf(m_current);
  for (qsizetype i = at < 0 ? 0 : at + 1; i < shown.size(); ++i) {
    const CyclePlace& next = shown.at(i);
    if (!m_visited.contains(next.key())) {
      m_current = next;
      m_visited.insert(next.key());
      return Move::Moved;
    }
  }
  end();
  return Move::Ended;
}

bool BodyCycle::end() {
  if (!isActive()) {
    return false;
  }
  m_current = CyclePlace();
  m_visited.clear();
  return true;
}

bool BodyCycle::seeThrough(const QString& body, const QString& occurrence, bool own) const {
  if (!isActive()) {
    return own;
  }
  const bool focused = m_current.body == body && m_current.occurrence == occurrence;
  switch (m_step) {
  case Step::FocusedSeeThrough:
    return focused || own;
  case Step::OthersSeeThrough:
    return !focused;
  case Step::Highlight:
    break;
  }
  return own;
}

} // namespace mitcad
