// SPDX-License-Identifier: MIT
// The files and links the system asks MitCad to open (files/FileOpenFilter.hpp)
// while a design opens (mitcad#6763, GitHub mitcad/Mitcad#1943: a second file
// delivered in a turn of the event loop inside the first one's open ended
// MitCad): they wait for the end of the step and go to the handler one at a
// time, in the order they came; so they do while the application says it is
// busy; and a ModelBusy out of the handler drops that file alone, caught
// before Qt's frames (on macOS too, where none passes through them).
#include "UnitTests.hpp"
#include "files/FileOpenFilter.hpp"
#include "framework/BusyTurns.hpp"
#include "framework/ModelBusy.hpp"

#include <cstdio>
#include <functional>

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFileOpenEvent>
#include <QString>
#include <QStringList>
#include <QUrl>
#include <QtLogging>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "file_open_filter.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QStringList g_lines;
QtMessageHandler g_previous = nullptr;

void collect(QtMsgType, const QMessageLogContext&, const QString& message) { g_lines << message; }

// As the window system delivers it: to the application object.
void systemOpens(const QString& file) {
  QFileOpenEvent event(file);
  QCoreApplication::sendEvent(QCoreApplication::instance(), &event);
}

void systemOpensLink(const QString& link) {
  const QUrl url(link);
  QFileOpenEvent event(url);
  QCoreApplication::sendEvent(QCoreApplication::instance(), &event);
}

// Turns the event loop until `done`; false when it was not within 5 s.
bool turnUntil(const std::function<bool()>& done) {
  QElapsedTimer clock;
  clock.start();
  while (!done()) {
    if (clock.elapsed() > 5000) {
      return false;
    }
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
  }
  return true;
}

QString first() { return QStringLiteral("/designs/first.mitcad"); }
QString second() { return QStringLiteral("/designs/second.mitcad"); }
QString link() { return QStringLiteral("mitcad://cloud/open?project=x"); }

// The reported order: the first file's own open turns the event loop, and
// the second file and a link come in those turns.
void duringAnOpen() {
  using mitcad::BusyTurns;
  mitcad::FileOpenFilter filter;
  QCoreApplication::instance()->installEventFilter(&filter);
  QStringList opened;
  bool nested = false;
  bool opening = false;
  filter.setHandler([&](const QString& path) {
    nested = nested || opening;
    opening = true;
    if (path == first()) {
      const BusyTurns::Scope step(QStringLiteral("open first.mitcad"), 0);
      systemOpens(second());
      systemOpensLink(link());
      for (int turn = 0; turn < 20; ++turn) {
        BusyTurns::turnIfDue();
      }
      CHECK(opened.isEmpty());
    }
    opened << path;
    opening = false;
  });
  systemOpens(first());
  CHECK(filter.received());
  CHECK(opened.isEmpty()); // never inside the system's event
  CHECK(turnUntil([&] { return opened.size() == 3; }));
  CHECK(!nested);
  CHECK(opened == (QStringList{first(), second(), link()}));
  CHECK(g_lines.contains(QStringLiteral("File open event waits: 2 to open")));
  QCoreApplication::instance()->removeEventFilter(&filter);
}

// The step is not an open the filter started: the files wait for its end.
void duringAnotherStep() {
  using mitcad::BusyTurns;
  mitcad::FileOpenFilter filter;
  QCoreApplication::instance()->installEventFilter(&filter);
  QStringList opened;
  filter.setHandler([&](const QString& path) { opened << path; });
  {
    const BusyTurns::Scope step(QStringLiteral("a step"), 0);
    systemOpens(first());
    systemOpens(second());
    for (int turn = 0; turn < 20; ++turn) {
      BusyTurns::turnIfDue();
    }
    CHECK(opened.isEmpty());
  }
  CHECK(opened.isEmpty()); // queued, not opened inside the step's end
  CHECK(turnUntil([&] { return opened.size() == 2; }));
  CHECK(opened == (QStringList{first(), second()}));
  QCoreApplication::instance()->removeEventFilter(&filter);
}

// The application says it is busy (a design opens in a job's wait).
void whileBusy() {
  mitcad::FileOpenFilter filter;
  QCoreApplication::instance()->installEventFilter(&filter);
  QStringList opened;
  bool busy = true;
  int asked = 0;
  filter.setBusy([&] {
    ++asked;
    return busy;
  });
  filter.setHandler([&](const QString& path) { opened << path; });
  systemOpens(first());
  systemOpens(second());
  CHECK(turnUntil([&] { return asked >= 2; })); // asked again
  CHECK(opened.isEmpty());
  busy = false;
  CHECK(turnUntil([&] { return opened.size() == 2; }));
  CHECK(opened == (QStringList{first(), second()}));
  QCoreApplication::instance()->removeEventFilter(&filter);
}

// A handler that meets a computing model all the same.
void droppedWhenTheModelComputes() {
  mitcad::FileOpenFilter filter;
  QCoreApplication::instance()->installEventFilter(&filter);
  QStringList opened;
  int called = 0;
  filter.setHandler([&](const QString& path) {
    ++called;
    if (path == first()) {
      throw mitcad::ModelBusy();
    }
    opened << path;
  });
  g_lines.clear();
  systemOpens(first());
  systemOpens(second());
  CHECK(turnUntil([&] { return called == 2; }));
  CHECK(opened == QStringList{second()});
  CHECK(g_lines.count(QStringLiteral("Input dropped while the model computes: a file or link the system opens")) == 1);
  QCoreApplication::instance()->removeEventFilter(&filter);
}

} // namespace

int fileOpenFilterTests() {
  failures = 0;
  g_lines.clear();
  g_previous = qInstallMessageHandler(collect);
  duringAnOpen();
  duringAnotherStep();
  whileBusy();
  droppedWhenTheModelComputes();
  qInstallMessageHandler(g_previous);
  g_previous = nullptr;
  return failures;
}
MITCAD_UNIT_TEST(fileOpenFilterTests);
