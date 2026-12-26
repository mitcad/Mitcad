// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>
#include <vector>

#include <QCoreApplication>
#include <QString>
#include <QStringList>
#include <QThread>
#include <QtGlobal>

namespace mitcad {

// The timed parts of the UI tests' driver step in progress (mitcad#5772),
// beside its pick place searches (PickSearchNotes, mitcad#5766): each
// ScopedTiming of the UI thread (framework/Diagnostics.hpp: the design's
// opening, a display, the joint holder query, a command's pick checks, ...)
// adds its milliseconds under its name while a test driver runs
// (MITCAD_TEST_INPUT), whether or not MITCAD_LOG_TIMING logs them. The
// driver takes the record when a step ends and adds it to the step's slow
// line (TestDriver::endStep), so that the check's table of the UI tests'
// slow steps (check-logs/ui-slow-steps.tsv) names where a slow step's time
// went outside the searches too.
//
// Beside them each query of the document's snapshot that took over
// kSlowQueryMs on the UI thread (mitcad#6624, DocumentSnapshot::read), by
// its name: the snapshot's time alone does not tell which of its queries it
// went to.
//
// Header only (ScopedTiming is in a header used by several targets); the
// UI thread's only: a part timed on another thread is not added.
class StepTimings {
public:
  // One part: its name and milliseconds, added to the parts of that name.
  static void add(const QString& part, qint64 milliseconds) {
    if (!enabled() || !onUiThread()) {
      return;
    }
    std::vector<Part>& parts = record();
    const auto known =
        std::find_if(parts.begin(), parts.end(), [&part](const Part& entry) { return entry.name == part; });
    if (known != parts.end()) {
      known->totalMs += milliseconds;
      ++known->count;
      return;
    }
    parts.push_back(Part{part, milliseconds, 1});
  }

  // One query of the snapshot, kept when it took over kSlowQueryMs
  // (mitcad#6624).
  static void addQuery(const QString& query, qint64 milliseconds) {
    if (enabled() && onUiThread()) {
      noteQuery(queries(), query, milliseconds);
    }
  }

  // The parts added since the last take(), as a note to append to a step's
  // text (note(), queryNote()); the record starts again. `every`, when
  // given, gets all of them, however short (listed(), mitcad#6552), and the
  // slow queries.
  static QString take(QString* every = nullptr) {
    std::vector<Part>& parts = record();
    std::vector<Part>& slow = queries();
    const QString text = note(parts) + queryNote(slow);
    if (every != nullptr) {
      *every = listed(parts) + queryNote(slow);
    }
    parts.clear();
    slow.clear();
    return text;
  }

  // Whether parts are timed at all: only while a test driver runs.
  static bool enabled() {
    static const bool driven = !qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT");
    return driven || forTest();
  }
  // Timed without a driver, for the unit tests.
  static void setEnabledForTest(bool on) { forTest() = on; }

  struct Part {
    QString name;
    qint64 totalMs = 0;
    int count = 0;
  };

  // " (timed: open 2104 ms; display 640 ms, 3 times)": the parts of at
  // least kShownMs in all, the costliest first (of two equal, the one added
  // first), at most kShownParts of them; empty when none is that long.
  static QString note(std::vector<Part> parts) {
    parts.erase(std::remove_if(parts.begin(), parts.end(), [](const Part& part) { return part.totalMs < kShownMs; }),
                parts.end());
    if (parts.empty()) {
      return QString();
    }
    std::stable_sort(parts.begin(), parts.end(),
                     [](const Part& a, const Part& b) { return a.totalMs > b.totalMs; });
    if (parts.size() > kShownParts) {
      parts.resize(kShownParts);
    }
    return QStringLiteral(" (timed: %1)").arg(listed(parts));
  }

  // Adds a query of the snapshot to those known, when it was slow.
  static void noteQuery(std::vector<Part>& known, const QString& query, qint64 milliseconds) {
    if (milliseconds <= kSlowQueryMs) {
      return;
    }
    const auto entry =
        std::find_if(known.begin(), known.end(), [&query](const Part& part) { return part.name == query; });
    if (entry != known.end()) {
      entry->totalMs += milliseconds;
      ++entry->count;
      return;
    }
    known.push_back(Part{query, milliseconds, 1});
  }

  // " (snapshot queries: sheet_bodies 822 ms; profiles 69 ms)": every one
  // of them, the costliest first; empty without any.
  static QString queryNote(std::vector<Part> slow) {
    if (slow.empty()) {
      return QString();
    }
    std::stable_sort(slow.begin(), slow.end(), [](const Part& a, const Part& b) { return a.totalMs > b.totalMs; });
    return QStringLiteral(" (snapshot queries: %1)").arg(listed(slow));
  }

  // "open 2104 ms; display 640 ms, 3 times": the parts in the order given,
  // one timed more than once with its count.
  static QString listed(const std::vector<Part>& parts) {
    QStringList words;
    for (const Part& part : parts) {
      QString word = QStringLiteral("%1 %2 ms").arg(part.name).arg(part.totalMs);
      if (part.count > 1) {
        word += QStringLiteral(", %1 times").arg(part.count);
      }
      words << word;
    }
    return words.join(QStringLiteral("; "));
  }

  // A part shorter than this in all is left out of the note (a hover's or
  // a frame's few milliseconds would hide the long ones).
  static constexpr qint64 kShownMs = 50;
  static constexpr std::size_t kShownParts = 6;
  // A query of the snapshot is named when it took longer than this.
  static constexpr qint64 kSlowQueryMs = 20;

private:
  static std::vector<Part>& record() {
    static std::vector<Part> parts;
    return parts;
  }

  static std::vector<Part>& queries() {
    static std::vector<Part> slow;
    return slow;
  }

  static bool& forTest() {
    static bool on = false;
    return on;
  }

  static bool onUiThread() {
    const QCoreApplication* application = QCoreApplication::instance();
    return application != nullptr && QThread::currentThread() == application->thread();
  }
};

} // namespace mitcad
