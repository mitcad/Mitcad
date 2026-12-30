// SPDX-License-Identifier: MIT
#include "MessageLog.hpp"

#include <algorithm>

#include <QJsonDocument>
#include <QJsonValue>
#include <QRegularExpression>
#include <QStringList>
#include <QUrl>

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

QString MessageDetails::text() const {
  QStringList lines{title};
  for (const auto& [heading, entries] : sections) {
    lines << QString();
    if (!heading.isEmpty()) {
      lines << heading;
    }
    lines << entries;
  }
  return lines.join(QLatin1Char('\n'));
}

int MessageLog::lifetime(NoticeLevel level, MessageBandTime time) {
  if (level == NoticeLevel::Error || time == MessageBandTime::UntilClosed) {
    return 0;
  }
  const bool extended = time == MessageBandTime::Long; // mitcad#6253
  if (level == NoticeLevel::Warning) {
    return extended ? 25000 : 10000;
  }
  return extended ? 15000 : 6000;
}

int MessageLog::fullLifetime() const {
  // A message with a button stays until it is answered (mitcad#1416).
  return m_full && m_full->action.isEmpty() ? lifetime(m_full->level, m_bandTime) : 0;
}

bool MessageLog::setBandTime(MessageBandTime time) {
  if (m_bandTime == time) {
    return false;
  }
  m_bandTime = time;
  return true;
}

bool MessageLog::add(const QString& text, NoticeLevel level, const QString& feature, const QDateTime& time,
                     const QString& action, const QString& source, const QString& subject,
                     const QJsonArray& places, const MessageDetails& details, bool notice, bool refusal,
                     const QStringList& files) {
  // A message with a button waits for its answer (mitcad#1416): a hint, a
  // progress line or a cleared status line does not take it away. A
  // progress line with Cancel beside it (mitcad#6426) is no question: the
  // next progress line of the work, or its "Canceling …", takes its place.
  const bool progressed = m_full && m_full->level == NoticeLevel::Progress && level == NoticeLevel::Progress;
  const bool waiting = m_full && !m_full->action.isEmpty() && !progressed &&
                       (text.isEmpty() || level == NoticeLevel::Hint || level == NoticeLevel::Progress);
  if (text.isEmpty()) {
    // Kept until closed (mitcad#6253), a cleared status line leaves it.
    if (m_full && !isProblem(m_full->level) && !waiting && m_bandTime != MessageBandTime::UntilClosed) {
      m_full.reset();
    }
    return false;
  }
  // A hint kept out of the band (mitcad#4535): to the history only; the
  // band, its stub and a cleared band (clear) stay as they are. A hint with
  // a button or a notice is shown as any message.
  const bool quiet = !m_hintsShown && level == NoticeLevel::Hint && action.isEmpty() && !notice;
  if (!quiet) {
    m_cleared = false; // the stub is this message's again
  }
  if (!m_entries.empty() && m_entries.front().text == text && m_entries.front().level == level &&
      m_entries.front().feature == feature) {
    MessageEntry& same = m_entries.front();
    // Shown once, it is no quiet entry: the stub stays the band's latest.
    same.quiet = same.quiet && quiet;
    same.time = time;
    same.action = action;
    same.source = source; // the newest one's (mitcad#1621)
    same.subject = subject; // and refused again (mitcad#2181)
    same.resolved = false;
    same.places = places; // where it is now (mitcad#3273)
    same.details = details; // the newest send's (mitcad#4397)
    same.refusal = same.refusal || refusal; // in the warning history (mitcad#4510)
    same.files = files; // mitcad#7827
    ++same.count;
  } else {
    m_entries.push_front(
        {time, level, text, feature, 1, action, source, subject, false, places, ++m_numbered, details, quiet,
         refusal, files});
    while (static_cast<int>(m_entries.size()) > kMaxEntries) {
      m_entries.pop_back();
    }
  }
  if (quiet) {
    return false; // in the history only
  }
  if ((m_full && rank(m_full->level) > rank(level)) || waiting) {
    return false; // the problem shown stays; this one is in the history
  }
  m_full = m_entries.front();
  return true;
}

bool MessageLog::setHintsShown(bool shown) {
  if (m_hintsShown == shown) {
    return false;
  }
  m_hintsShown = shown;
  return true;
}

const MessageEntry* MessageLog::banded() const {
  for (const MessageEntry& entry : m_entries) {
    if (!entry.quiet) {
      return &entry;
    }
  }
  return nullptr;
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

bool MessageLog::dismiss() {
  // Only the stub: a message shown in full is closed (close), not dismissed.
  if (shown() != Shown::Stub) {
    return false;
  }
  m_cleared = true; // until the next message that the band shows (add)
  return true;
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
    shownEntry = banded();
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

QString MessageLog::commandSubject(const QJsonObject& command) {
  const QString name = command.value(QStringLiteral("cmd")).toString();
  if (name.isEmpty()) {
    return QString();
  }
  // The fields that name what a command acts on, in a fixed order; its
  // values (a new name's, a distance's) are not part of it.
  static const char* const kTargetKeys[] = {
      "uid",   "uids",     "feature", "features", "sketch", "body",  "bodies", "occurrence", "occurrences",
      "component", "path", "joint",   "drawing",  "sheet",  "setup", "operation", "study",    "analysis",
      "view",  "part",     "name",    "names",    "id",     "ids",   "items",  "target"};
  QStringList target;
  for (const char* key : kTargetKeys) {
    const QString field = QString::fromLatin1(key);
    const QJsonValue value = command.value(field);
    if (value.isUndefined() || value.isNull()) {
      continue;
    }
    QString text;
    if (value.isString()) {
      text = value.toString();
    } else if (value.isArray()) {
      text = QString::fromUtf8(QJsonDocument(value.toArray()).toJson(QJsonDocument::Compact));
    } else if (value.isObject()) {
      text = QString::fromUtf8(QJsonDocument(value.toObject()).toJson(QJsonDocument::Compact));
    } else {
      text = value.toVariant().toString();
    }
    // One path segment: a target with a slash (an occurrence's path) does
    // not cover another (sourceCovers).
    target << QString::fromLatin1(QUrl::toPercentEncoding(field + QLatin1Char('=') + text));
  }
  return QStringLiteral("command/%1/%2")
      .arg(name, target.isEmpty() ? QStringLiteral("design") : target.join(QLatin1Char(',')));
}

bool MessageLog::commandUnreadable(const QString& modelError) {
  // The model's own words where it reads a command (`parse` in
  // core/model-api/src/lib.rs): "invalid command: …", "invalid sketch
  // command: …", and a definition read apart from its command.
  static const QRegularExpression unread(
      QStringLiteral("^invalid (?:[A-Za-z0-9]+ )*(?:command|feature definition|sheet rules): "));
  return unread.match(modelError).hasMatch();
}

QString MessageLog::unreadableSubject(const QJsonObject& command) {
  // No target is written so: it is `design` or has a percent-encoded `=`
  // (commandSubject).
  const QString name = command.value(QStringLiteral("cmd")).toString();
  return name.isEmpty() ? QString() : QStringLiteral("command/%1/unreadable").arg(name);
}

QString MessageLog::refusalSubject(const QJsonObject& command, const QString& modelError) {
  return commandUnreadable(modelError) ? unreadableSubject(command) : commandSubject(command);
}

QStringList MessageLog::subjectsPutRight(const QJsonObject& command) {
  const QString subject = commandSubject(command);
  return subject.isEmpty() ? QStringList() : QStringList{subject, unreadableSubject(command)};
}

bool MessageLog::inWarningHistory(const MessageEntry& entry) {
  return entry.level == NoticeLevel::Warning || entry.refusal;
}

std::vector<const MessageEntry*> MessageLog::warningHistory() const {
  std::vector<const MessageEntry*> listed;
  for (const MessageEntry& entry : m_entries) {
    if (inWarningHistory(entry)) {
      listed.push_back(&entry);
    }
  }
  // Newest first by time; the same time keeps the history's order.
  std::stable_sort(listed.begin(), listed.end(),
                   [](const MessageEntry* a, const MessageEntry* b) { return a->time > b->time; });
  return listed;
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
  // routine notice (mitcad#3203). A hint kept out of the band is not its
  // latest message (mitcad#4535).
  const MessageEntry* latest = banded();
  return latest == nullptr || m_cleared || latest->resolved || !leavesStub(*latest) ? Shown::None : Shown::Stub;
}

} // namespace mitcad
