// SPDX-License-Identifier: MIT
#pragma once

// The users' names in the application's log lines (mitcad#6885).
//
// A report's log must hold no design's, project's, component's or file's
// name, while the log itself, its files, the UI tests and an agent's ui_log
// show them. So a line's code says where the name is, by wrapping it:
//
//   qInfo().noquote() << QStringLiteral("Save question: %1").arg(logname::design(name));
//
// The log ring's handler (mcp/LogRing.hpp) takes the marks out before the
// line goes anywhere and keeps where the names are beside the line's text
// (LogLine::names); a report's masker (report/ReportText.hpp, LogMasker)
// puts <file>, <project> or <component> there, whatever the line's words
// are. A renamed label therefore changes nothing, and a name with any
// characters in it is masked whole. The light check log-names
// (tools/light-checks/log-names.py) finds a new line without the mark.
//
// Names that reach the log in other ways (a browser row's path, a picked
// item, a message of the model) are remembered where the application reads
// them (remember), as is every name marked once: the masker looks for them
// in every line.
//
// Without the ring (the workers, most unit tests) nothing is marked: the
// functions return the name as it is. Only for lines written with
// noquote(): QDebug's quoting would write the marks as escapes. Header
// only, so that every program that has a logging file links.

#include <atomic>
#include <vector>

#include <QHash>
#include <QMutex>
#include <QMutexLocker>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QtGlobal>

namespace mitcad::logname {

enum class Kind {
  File,      // a file's or a folder's name or path
  Design,    // a design as its tab names it
  Project,   // a project, a MitCad Cloud space or folder
  Component, // a component
  Text,      // words that may hold any of them: an echo of another line
};

// Where a name is in a line's text.
struct Span {
  Kind kind = Kind::File;
  qsizetype from = 0;
  qsizetype length = 0;
};

namespace detail {

// Unicode's noncharacters, never in a text: a mark's start is kFirst + its
// kind, its end kEnd.
constexpr char16_t kFirst = 0xFDD0;
constexpr int kKinds = 5;
constexpr char16_t kEnd = kFirst + kKinds;

// Whether a handler takes the marks out (the log ring is installed).
inline std::atomic<bool> g_marking{false};

// The names the application has read in this run, by kind.
struct Remembered {
  QMutex mutex;
  QHash<int, QSet<QString>> names;
};

inline Remembered& remembered() {
  static Remembered instance;
  return instance;
}

// At most this many of a kind: a bound for a run of days, not a budget.
constexpr qsizetype kMostRemembered = 50000;

} // namespace detail

// Remembers a name the application read or marked, for the lines that hold
// it without a mark. From any thread.
inline void remember(Kind kind, const QString& name) {
  if (name.isEmpty()) {
    return;
  }
  detail::Remembered& all = detail::remembered();
  const QMutexLocker lock(&all.mutex);
  QSet<QString>& names = all.names[static_cast<int>(kind)];
  if (names.size() < detail::kMostRemembered) {
    names.insert(name);
  }
}

namespace detail {

inline QString marked(Kind kind, const QString& name) {
  if (name.isEmpty() || !g_marking.load()) {
    return name;
  }
  if (kind != Kind::Text) {
    remember(kind, name);
  }
  return QChar(static_cast<char16_t>(kFirst + static_cast<int>(kind))) + name + QChar(kEnd);
}

inline QStringList marked(Kind kind, const QStringList& names) {
  QStringList all;
  all.reserve(names.size());
  for (const QString& name : names) {
    all.append(marked(kind, name));
  }
  return all;
}

} // namespace detail

// The name marked for the log line it is put into; a list's names each.
inline QString file(const QString& name) { return detail::marked(Kind::File, name); }
inline QStringList file(const QStringList& names) { return detail::marked(Kind::File, names); }
inline QString design(const QString& name) { return detail::marked(Kind::Design, name); }
inline QStringList design(const QStringList& names) { return detail::marked(Kind::Design, names); }
inline QString project(const QString& name) { return detail::marked(Kind::Project, name); }
inline QStringList project(const QStringList& names) { return detail::marked(Kind::Project, names); }
inline QString component(const QString& name) { return detail::marked(Kind::Component, name); }
inline QStringList component(const QStringList& names) { return detail::marked(Kind::Component, names); }
inline QString text(const QString& words) { return detail::marked(Kind::Text, words); }

// The names of a kind remembered in this run.
inline QStringList rememberedNames(Kind kind) {
  detail::Remembered& all = detail::remembered();
  const QMutexLocker lock(&all.mutex);
  return all.names.value(static_cast<int>(kind)).values();
}

// A logged message without its marks, and where its names are, in order. A
// name inside another belongs to the outer one; a mark whose end was cut
// off (an elided text) goes to the message's end. `position`, when given,
// is a place in the message, moved to the same place in the text.
struct Unmarked {
  QString text;
  std::vector<Span> names;
};

inline Unmarked unmarked(const QString& message, qsizetype* position = nullptr) {
  const auto isMark = [](QChar c) { return c.unicode() >= detail::kFirst && c.unicode() <= detail::kEnd; };
  Unmarked found;
  qsizetype first = 0;
  while (first < message.size() && !isMark(message.at(first))) {
    ++first;
  }
  if (first == message.size()) {
    found.text = message;
    return found;
  }
  const qsizetype place = position != nullptr ? *position : -1;
  found.text = message.left(first);
  found.text.reserve(message.size());
  int depth = 0;
  for (qsizetype at = first; at < message.size(); ++at) {
    const QChar c = message.at(at);
    if (!isMark(c)) {
      found.text.append(c);
      continue;
    }
    if (at < place) {
      --*position;
    }
    if (c.unicode() == detail::kEnd) {
      if (depth > 0 && --depth == 0) {
        found.names.back().length = found.text.size() - found.names.back().from;
      }
    } else if (depth++ == 0) {
      found.names.push_back(Span{static_cast<Kind>(c.unicode() - detail::kFirst), found.text.size(), 0});
    }
  }
  if (depth > 0) {
    found.names.back().length = found.text.size() - found.names.back().from;
  }
  return found;
}

} // namespace mitcad::logname
