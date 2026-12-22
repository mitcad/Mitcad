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

  // The parts added since the last take(), as a note to append to a step's
  // text (note()); the record starts again.
  static QString take() {
    std::vector<Part>& parts = record();
    const QString text = note(parts);
    parts.clear();
    return text;
  }

  // Whether parts are timed at all: only while a test driver runs.
  static bool enabled() {
    static const bool driven = !qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT");
    return driven;
  }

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
    QStringList words;
    for (const Part& part : parts) {
      QString word = QStringLiteral("%1 %2 ms").arg(part.name).arg(part.totalMs);
      if (part.count > 1) {
        word += QStringLiteral(", %1 times").arg(part.count);
      }
      words << word;
    }
    return QStringLiteral(" (timed: %1)").arg(words.join(QStringLiteral("; ")));
  }

  // A part shorter than this in all is left out of the note (a hover's or
  // a frame's few milliseconds would hide the long ones).
  static constexpr qint64 kShownMs = 50;
  static constexpr std::size_t kShownParts = 6;

private:
  static std::vector<Part>& record() {
    static std::vector<Part> parts;
    return parts;
  }

  static bool onUiThread() {
    const QCoreApplication* application = QCoreApplication::instance();
    return application != nullptr && QThread::currentThread() == application->thread();
  }
};

} // namespace mitcad
