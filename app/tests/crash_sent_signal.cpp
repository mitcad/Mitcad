// SPDX-License-Identifier: MIT
// A crash report says when another program ended MitCad (mitcad#6836: a
// hang ended with SIGABRT from outside read as MitCad's own abort). The
// file's line read back and What happened's words; on Linux and macOS a
// process of this test's own with the application's handlers (the crash
// report's, OCCT's in front of it), ended by a signal from here or by
// itself: only the first is marked.
#include "UnitTests.hpp"
#include "report/ReportText.hpp"

#include <cstdio>

#include <QByteArray>
#include <QString>
#include <QStringList>

#ifndef _WIN32
#include "report/CrashHandler.hpp"

#include <chrono>
#include <csignal>
#include <cstdlib>
#include <memory>
#include <thread>
#include <utility>
#include <vector>

#include <signal.h>
#include <sys/types.h>
#include <unistd.h>
#ifdef __linux__
#include <sys/prctl.h>
#endif

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QProcess>
#include <QProcessEnvironment>
#include <QTemporaryDir>

#include "mitcad/geometry/guard.hpp"
#endif

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "crash_sent_signal.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::report::crashKey;
using mitcad::report::CrashReport;
using mitcad::report::crashWhatHappened;
using mitcad::report::parseCrashReport;

QByteArray reportText(const QByteArray& sentBy) {
  return "MitCad crash report 1\nprocess: app\nversion: 0.95.0\nplatform: Linux 6.8 x86_64\npid: 42\nparent: 0\n"
         "time: 1765900000\nsignal: SIGABRT\naddress: 0x0\n" +
         sentBy +
         "message: \nstack:\n/opt/mitcad/lib/libTKGeomBase.so.8.0(+0x18483f) [0x7f0011223344]\nactions:\nend\n";
}

void wordsTests() {
  const QString application = QStringLiteral("application");
  const CrashReport own = parseCrashReport(reportText(QByteArray()));
  CHECK(own.valid);
  CHECK(!own.sentFromOutside);
  // MitCad's own abort: the words as they were.
  CHECK(crashWhatHappened(own, application, 0) ==
        QStringList({QStringLiteral("MitCad 0.95.0 (application, Linux 6.8 x86_64) crashed: SIGABRT at address 0x0."),
                     QStringLiteral("Time: 2025-12-16T15:46:40Z")}));

  const CrashReport sent = parseCrashReport(reportText("sent-by: another process\n"));
  CHECK(sent.valid);
  CHECK(sent.sentFromOutside);
  CHECK(sent.address == QStringLiteral("0x0"));
  CHECK(sent.stack == own.stack);
  CHECK(crashWhatHappened(sent, application, 2) ==
        QStringList({QStringLiteral("MitCad 0.95.0 (application, Linux 6.8 x86_64) was ended by another program while "
                                    "it was working (SIGABRT). The stack shows what it was doing."),
                     QStringLiteral("Time: 2025-12-16T15:46:40Z"),
                     QStringLiteral("(2 earlier crash(es) not reported)")}));
  // The duplicate key does not depend on who sent it.
  CHECK(crashKey(sent.signal, sent.stack) == crashKey(own.signal, own.stack));

  CrashReport panicked = own;
  panicked.message = QStringLiteral("uncaught exception std::range_error: x");
  CHECK(crashWhatHappened(panicked, application, 0).value(2) == panicked.message);
}

#ifndef _WIN32

// What the process of this test does (set in its environment).
constexpr char kEndVariable[] = "MITCAD_TEST_SENT_SIGNAL";

// The process: the handlers as the application installs them, then it ends
// itself or waits to be ended. Returns only when nothing ended it.
int endedProcess(const QByteArray& end) {
#ifdef __linux__
  prctl(PR_SET_DUMPABLE, 0, 0, 0, 0); // no core dump, as crash::crashNow
#endif
  mitcad::crash::install("app", "test");
  mitcad::geometry::catch_occt_crashes();
  if (end == "abort") {
    std::abort();
  }
  if (end == "kill-itself") {
    ::kill(::getpid(), SIGABRT);
  }
  std::printf("ready\n");
  std::fflush(stdout);
  for (int i = 0; i < 600; ++i) {
    std::this_thread::sleep_for(std::chrono::milliseconds(100));
  }
  return 1;
}

struct EndedCase {
  const char* end = "";  // what the process does
  int signal = 0;        // the signal it ends by
  const char* name = ""; // the signal's name in the report
  bool outside = false;  // sent from here
  QTemporaryDir crashes;
  QProcess process;
};

void startCase(EndedCase& one) {
  CHECK(one.crashes.isValid());
  QProcessEnvironment environment = QProcessEnvironment::systemEnvironment();
  environment.insert(QStringLiteral("MITCAD_CRASH_DIR"), one.crashes.path());
  environment.insert(QString::fromLatin1(kEndVariable), QString::fromLatin1(one.end));
  one.process.setProcessEnvironment(environment);
  one.process.start(QCoreApplication::applicationFilePath(),
                    QStringList{QStringLiteral("--test"), QStringLiteral("sentSignalTests")});
}

void finishCase(EndedCase& one) {
  std::printf("a process ended by %s, %s\n", one.name, one.outside ? "sent from outside" : one.end);
  CHECK(one.process.waitForStarted(30000));
  if (one.outside) {
    QByteArray output = one.process.readAllStandardOutput();
    while (!output.contains("ready") && one.process.waitForReadyRead(30000)) {
      output += one.process.readAllStandardOutput();
    }
    CHECK(output.contains("ready"));
    const auto pid = static_cast<pid_t>(one.process.processId());
    CHECK(pid > 0);
    if (pid > 0) { // 0 would be this test's own process group
      CHECK(::kill(pid, one.signal) == 0);
    }
  }
  const bool finished = one.process.state() == QProcess::NotRunning || one.process.waitForFinished(30000);
  CHECK(finished);
  if (!finished) {
    one.process.kill();
    one.process.waitForFinished(10000);
    return;
  }
  // It still ends by the signal, as without the report.
  CHECK(one.process.exitStatus() == QProcess::CrashExit);
  CHECK(one.process.exitCode() == one.signal);

  const QDir folder(one.crashes.path());
  const QStringList files = folder.entryList(QStringList{QStringLiteral("*.crash")}, QDir::Files);
  CHECK(files.size() == 1);
  QFile file(folder.filePath(files.value(0)));
  CHECK(file.open(QIODevice::ReadOnly));
  const QByteArray text = file.readAll();
  CHECK(text.contains("\nsent-by: another process\n") == one.outside);
  const CrashReport report = parseCrashReport(text);
  CHECK(report.valid);
  CHECK(report.signal == QLatin1String(one.name));
  CHECK(report.sentFromOutside == one.outside);
  CHECK(report.address == QStringLiteral("0x0")); // never the sender's ids
  CHECK(!report.stack.isEmpty());
  const QString begin = QStringLiteral("MitCad test (application, %1) ").arg(report.platform);
  CHECK(crashWhatHappened(report, QStringLiteral("application"), 0).value(0) ==
        begin + (one.outside ? QStringLiteral("was ended by another program while it was working (%1). The stack "
                                              "shows what it was doing.")
                                   .arg(report.signal)
                             : QStringLiteral("crashed: %1 at address 0x0.").arg(report.signal)));
}

void processTests() {
  std::vector<std::unique_ptr<EndedCase>> cases;
  const auto add = [&cases](const char* end, int signal, const char* name, bool outside) {
    auto one = std::make_unique<EndedCase>();
    one->end = end;
    one->signal = signal;
    one->name = name;
    one->outside = outside;
    cases.push_back(std::move(one));
  };
  add("wait", SIGABRT, "SIGABRT", true);
  add("abort", SIGABRT, "SIGABRT", false);
  // The same way of sending as from outside, with its own process id.
  add("kill-itself", SIGABRT, "SIGABRT", false);
#ifdef __linux__
  // Another signal: its "address" would be the sender's ids. (macOS gives a
  // sent SIGSEGV as a fault.)
  add("wait", SIGSEGV, "SIGSEGV", true);
#endif
  // Side by side: each is a start of this program.
  for (const auto& one : cases) {
    startCase(*one);
  }
  for (const auto& one : cases) {
    finishCase(*one);
  }
}

#endif

} // namespace

int sentSignalTests() {
#ifndef _WIN32
  const QByteArray end = qgetenv(kEndVariable);
  if (!end.isEmpty()) {
    return endedProcess(end);
  }
#endif
  failures = 0;
  wordsTests();
#ifndef _WIN32
  processTests();
#endif
  return failures;
}

MITCAD_UNIT_TEST(sentSignalTests);
