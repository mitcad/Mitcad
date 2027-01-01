// SPDX-License-Identifier: MIT
// A slow start (mitcad#8097): the log's line of where its time went, whether a
// start shows the splash screen, the splash that gives way to a dialog and
// comes back, and a second start that hands over to the MitCad still starting
// while that one's UI thread stands still, but not once its window shows.
#include "UnitTests.hpp"
#include "cloud/StartupHandover.hpp"
#include "framework/StartupSplash.hpp"
#include "framework/StartupTimes.hpp"

#include <atomic>
#include <cstdio>
#include <memory>

#include <QCoreApplication>
#include <QDialog>
#include <QElapsedTimer>
#include <QLocalSocket>
#include <QSettings>
#include <QTemporaryDir>
#include <QThread>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "startup.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// Turns the event loop until `done`, at most 5 s.
template <typename Done> bool waitFor(Done done) {
  QElapsedTimer clock;
  clock.start();
  while (!done() && clock.elapsed() < 5000) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 10);
  }
  return done();
}

void timesTests() {
  qint64 now = 0;
  StartupTimes times([&now] { return now; });
  now = 60;
  times.mark(QStringLiteral("before QApplication"));
  now = 1300;
  times.mark(QStringLiteral("window"));
  times.mark(QStringLiteral("launch file"));
  CHECK(times.total() == 1300);
  CHECK(times.line() == QStringLiteral("Start-up: first window after 1300 ms: before QApplication 60 ms, "
                                       "window 1240 ms, launch file 0 ms"));
}

void choiceTests() {
  QTemporaryDir folder;
  QSettings settings(folder.filePath(QStringLiteral("start.ini")), QSettings::IniFormat);
  const auto shows = [&settings](bool chosen) {
    return splashSkipped(true, chosen, savedFirstWindowMs(settings)).isEmpty();
  };
  CHECK(shows(true)); // the first start after an install
  saveFirstWindowMs(settings, 1000);
  CHECK(!shows(true));
  saveFirstWindowMs(settings, 1001);
  CHECK(shows(true));
  CHECK(!shows(false));
  CHECK(!splashSkipped(false, true, savedFirstWindowMs(settings)).isEmpty());
}

void splashTests() {
  StartupSplash splash;
  splash.present();
  CHECK(splash.isVisible());
  QDialog question;
  question.open();
  CHECK(!splash.isVisible()); // covers no prompt
  question.reject();
  CHECK(waitFor([&splash] { return splash.isVisible(); }));
  QDialog last;
  last.open();
  splash.finish();
  last.reject();
  QCoreApplication::processEvents();
  CHECK(!splash.isVisible());
}

void handoverTests() {
  const QString name = QStringLiteral("mitcad-start-test-%1").arg(QCoreApplication::applicationPid());
  int front = 0;
  StartupHandover first(name);
  first.setFront([&front] { ++front; });
  CHECK(first.claim() == StartupHandover::Claim::Mine);
  StartupHandover second(name);
  CHECK(second.claim() == StartupHandover::Claim::Other);
  // This thread is the first one's UI thread too, and turns no event loop.
  CHECK(second.handOver());
  CHECK(waitFor([&front] { return front == 1; }));
  first.finish();
  CHECK(!second.handOver());
  CHECK(front == 1 && first.taken() == 1);
}

// A later start that connects while the starting one still makes its socket.
// On Windows clients get in before listen() returns; this one tries without a
// pause from before the socket is there, so that it is such a client.
void earlyHandoverTests() {
  const QString name = QStringLiteral("mitcad-start-early-%1").arg(QCoreApplication::applicationPid());
  bool answered = true;
  for (int round = 0; answered && round < 5; ++round) {
    StartupHandover first(name);
    QByteArray answer;
    std::atomic<bool> trying{false};
    const std::unique_ptr<QThread> later(QThread::create([&name, &answer, &trying] {
      QElapsedTimer clock;
      clock.start();
      std::unique_ptr<QLocalSocket> socket;
      do {
        socket = std::make_unique<QLocalSocket>();
        socket->connectToServer(name);
        trying = true;
      } while (!socket->waitForConnected(0) && clock.elapsed() < 2000);
      socket->write("start\n");
      socket->flush();
      while (!socket->canReadLine() && socket->state() == QLocalSocket::ConnectedState && clock.elapsed() < 2000) {
        socket->waitForReadyRead(100);
      }
      answer = socket->readLine();
    }));
    later->start();
    while (!trying) {
      QThread::yieldCurrentThread();
    }
    CHECK(first.claim() == StartupHandover::Claim::Mine);
    later->wait();
    first.finish(); // the answering thread counts only after its "ok"
    answered = answer == "ok\n" && first.taken() == 1;
    CHECK(answered);
  }
}

} // namespace

int startupTests() {
  failures = 0;
  timesTests();
  choiceTests();
  splashTests();
  handoverTests();
  earlyHandoverTests();
  return failures;
}

MITCAD_UNIT_TEST(startupTests);
