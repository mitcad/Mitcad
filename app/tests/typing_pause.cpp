// SPDX-License-Identifier: MIT
// The search once the typing pauses (mitcad#3997, library/TypingPause.hpp):
// Browse Components' and the component picker's search field ran a whole
// search on every key. Several keys typed run the search once, with the
// text typed last; Return runs it at once and drops the waiting one; flush
// runs a waiting one now and nothing when none waits.
#include "UnitTests.hpp"
#include "library/TypingPause.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QString>
#include <QStringList>
#include <QThread>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "typing_pause.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// The test's pause, and a window three of them long in which nothing runs.
constexpr int kPauseMs = 150;
constexpr int kQuietMs = 3 * kPauseMs;

// The events for `ms` milliseconds.
void wait(int ms) {
  QElapsedTimer clock;
  clock.start();
  while (clock.elapsed() < ms) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 5);
    QThread::msleep(1);
  }
}

// The events until `done` or at most `ms`.
template <typename Done> void waitFor(Done done, int ms) {
  QElapsedTimer clock;
  clock.start();
  while (!done() && clock.elapsed() < ms) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 5);
    QThread::msleep(1);
  }
}

} // namespace

int typingPauseTests() {
  QStringList runs;
  TypingPause pause([&runs](const QString& text) { runs << text; }, nullptr, kPauseMs);

  // "M5x2" typed key by key, quicker than the pause: one search.
  for (const char* text : {"M", "M5", "M5x", "M5x2"}) {
    pause.typed(QString::fromLatin1(text));
    CHECK(pause.waiting());
    wait(5);
  }
  CHECK(runs.isEmpty()); // not on every key
  // Until the pause has run it (mitcad#5182: no longer than it needs).
  waitFor([&runs] { return !runs.isEmpty(); }, 800);
  CHECK(runs == QStringList({QStringLiteral("M5x2")}));
  CHECK(!pause.waiting());

  // Return: at once, the waiting one dropped.
  runs.clear();
  pause.typed(QStringLiteral("washer"));
  pause.now(QStringLiteral("washer"));
  CHECK(runs == QStringList({QStringLiteral("washer")}));
  CHECK(!pause.waiting());
  wait(kQuietMs);
  CHECK(runs.size() == 1);

  // Flush: a waiting one now, nothing when none waits.
  runs.clear();
  pause.flush();
  CHECK(runs.isEmpty());
  pause.typed(QStringLiteral("din 912"));
  pause.flush();
  CHECK(runs == QStringList({QStringLiteral("din 912")}));
  wait(kQuietMs);
  CHECK(runs.size() == 1);

  // Cleared: the empty search runs too.
  runs.clear();
  pause.typed(QString());
  waitFor([&runs] { return !runs.isEmpty(); }, 800);
  CHECK(runs == QStringList({QString()}));
  return failures;
}
MITCAD_UNIT_TEST(typingPauseTests);
