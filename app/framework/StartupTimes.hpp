// SPDX-License-Identifier: MIT
#pragma once

// Where a start's time went (mitcad#8097), and whether the next one shows the
// splash screen (StartupSplash.hpp).
//
// One line in the log at the first presented window, from the process's own
// start: "Start-up: first window after 1240 ms: before QApplication 60 ms,
// QApplication 180 ms, …, launch file 0 ms, present 90 ms". The parts follow
// each other without gaps, so they add up to the whole.
//
// The whole is kept in the settings (start/firstWindowMs, this computer's
// own: neither synced nor exported) by an interactive start, for the next
// start's splash.

#include <functional>
#include <optional>

#include <QList>
#include <QPair>
#include <QString>

class QSettings;

namespace mitcad {

// How long this process has run, in milliseconds, as the system tells it;
// nullopt where it does not.
std::optional<qint64> processAgeMs();

class StartupTimes {
public:
  // From the process's start (from now where the system does not tell it).
  StartupTimes();
  // `now`: the milliseconds since the start (tests).
  explicit StartupTimes(std::function<qint64()> now);

  // What ran since the last mark (at first: since the start) was `part`.
  void mark(const QString& part);
  // From the start to the last mark.
  qint64 total() const { return m_last; }
  QString line() const;

private:
  std::function<qint64()> m_now;
  qint64 m_last = 0;
  QList<QPair<QString, qint64>> m_parts;
};

// A start whose previous one took longer than this shows the splash screen.
inline constexpr qint64 kSplashAfterMs = 1000;

// The previous interactive start's time to its first window; nullopt when
// there was none (the first start after an install).
std::optional<qint64> savedFirstWindowMs(const QSettings& settings);
void saveFirstWindowMs(QSettings& settings, qint64 milliseconds);

// Why this start shows no splash screen, for the log; empty: it shows one.
// `chosen` is Preferences' Show splash screen at startup, `attended` false for
// a start no person looks at (a screenshot, a script, a test).
QString splashSkipped(bool attended, bool chosen, std::optional<qint64> previousMs);

} // namespace mitcad
