// SPDX-License-Identifier: MIT
#include "MessageLog.hpp"

namespace mitcad {
namespace {

// How much a shown message holds its place against a newer one.
int rank(NoticeLevel level) {
  switch (level) {
  case NoticeLevel::Error:
    return 2;
  case NoticeLevel::Warning:
    return 1;
  default:
    return 0;
  }
}

} // namespace

int MessageLog::lifetime(NoticeLevel level) {
  switch (level) {
  case NoticeLevel::Error:
    return 0;
  case NoticeLevel::Warning:
    return 10000;
  default:
    return 6000;
  }
}

bool MessageLog::add(const QString& text, NoticeLevel level, const QString& feature, const QDateTime& time,
                     const QString& action, const QString& source, const QString& subject,
                     const QJsonArray& places) {
  // A message with a button waits for its answer (mitcad#1416): a hint, a
  // progress line or a cleared status line does not take it away.
  const bool waiting = m_full && !m_full->action.isEmpty() &&
                       (text.isEmpty() || level == NoticeLevel::Hint || level == NoticeLevel::Progress);
  if (text.isEmpty()) {
    if (m_full && !isProblem(m_full->level) && !waiting) {
      m_full.reset();
    }
    return false;
  }
  m_cleared = false; // the stub is this message's again
  if (!m_entries.empty() && m_entries.front().text == text && m_entries.front().level == level &&
      m_entries.front().feature == feature) {
    MessageEntry& same = m_entries.front();
    same.time = time;
    same.action = action;
    same.source = source; // the newest one's (mitcad#1621)
    same.subject = subject; // and refused again (mitcad#2181)
    same.resolved = false;
    same.places = places; // where it is now (mitcad#3273)
    ++same.count;
  } else {
    m_entries.push_front({time, level, text, feature, 1, action, source, subject, false, places});
    while (static_cast<int>(m_entries.size()) > kMaxEntries) {
      m_entries.pop_back();
    }
  }
  if ((m_full && rank(m_full->level) > rank(level)) || waiting) {
    return false; // the problem shown stays; this one is in the history
  }
  m_full = m_entries.front();
  return true;
}

bool MessageLog::expire() {
  if (!m_full || m_full->level == NoticeLevel::Error) {
    return false;
  }
  m_full.reset();
  return true;
}

bool MessageLog::close() {
  if (!m_full) {
    return false;
  }
  m_full.reset();
  return true;
}

bool MessageLog::commandStarted() {
  if (!m_full || m_full->level != NoticeLevel::Error) {
    return false;
  }
  m_full.reset();
  return true;
}

bool MessageLog::clear() {
  const bool changed = shown() != Shown::None;
  m_full.reset();
  m_cleared = true;
  return changed;
}

bool MessageLog::withdraw(const QString& text) {
  if (!m_full || text.isEmpty() || m_full->text != text) {
    return false;
  }
  m_full.reset();
  return true;
}

bool MessageLog::sourceClosed(const QString& source) {
  if (!m_full || !sourceCovers(source, m_full->source)) {
    return false;
  }
  m_full.reset();
  return true;
}

bool MessageLog::sourceCovers(const QString& closing, const QString& raised) {
  if (closing.isEmpty() || raised.isEmpty()) {
    return false;
  }
  return raised == closing ||
         (raised.size() > closing.size() && raised.startsWith(closing) && raised.at(closing.size()) == QLatin1Char('/'));
}

bool MessageLog::resolve(const QString& subject) {
  const Shown before = shown();
  for (MessageEntry& entry : m_entries) {
    if (entry.level == NoticeLevel::Error && sourceCovers(subject, entry.subject)) {
      entry.resolved = true;
    }
  }
  bool changed = false;
  if (m_full && m_full->level == NoticeLevel::Error && sourceCovers(subject, m_full->subject)) {
    m_full.reset();
    changed = true;
  }
  return changed || shown() != before;
}

const MessageEntry* MessageLog::shownError(const QString& prefix) const {
  const MessageEntry* shownEntry = nullptr;
  switch (shown()) {
  case Shown::Full:
    shownEntry = &*m_full;
    break;
  case Shown::Stub:
    shownEntry = &m_entries.front();
    break;
  case Shown::None:
    break;
  }
  if (shownEntry == nullptr || shownEntry->level != NoticeLevel::Error || shownEntry->resolved ||
      !sourceCovers(prefix, shownEntry->subject)) {
    return nullptr;
  }
  return shownEntry;
}

bool MessageLog::leavesStub(const MessageEntry& entry) {
  // A routine notice frees the band's row when it goes (mitcad#3203); a
  // problem, or a message that came with a button, leaves its stub.
  return isProblem(entry.level) || !entry.action.isEmpty();
}

MessageLog::Shown MessageLog::shown() const {
  if (m_full) {
    return Shown::Full;
  }
  // A stub of an error put right is no stub (mitcad#2181), nor one of a
  // routine notice (mitcad#3203).
  return m_entries.empty() || m_cleared || m_entries.front().resolved || !leavesStub(m_entries.front())
             ? Shown::None
             : Shown::Stub;
}

} // namespace mitcad
