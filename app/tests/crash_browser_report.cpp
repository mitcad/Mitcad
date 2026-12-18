// SPDX-License-Identifier: MIT
// A crash inside the web browser component's runtime (mitcad#5139,
// report/ReportText): the crash report's "browser:" line read back, a
// stack with a frame of CEF's library told apart, and the end of CEF's log
// the report carries (the fatal check's line first, Chromium's prefix left
// out, a later run's log not taken).
#include "UnitTests.hpp"
#include "report/ReportText.hpp"

#include <cstdio>

#include <QByteArray>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "crash_browser_report.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::report::browserLogTail;
using mitcad::report::crashBrowserDiagnostics;
using mitcad::report::crashInBrowserRuntime;
using mitcad::report::CrashReport;
using mitcad::report::parseCrashReport;

// The reported stack's shape (Windows, 0.90.0): CEF's frames over the
// module's pump, on Qt's timer.
const QStringList kWindowsStack = {
    QStringLiteral("C:\\Program Files\\MitCad\\web\\libcef.dll+0x225df6b"),
    QStringLiteral("C:\\Program Files\\MitCad\\web\\libcef.dll+0x1375f91"),
    QStringLiteral("C:\\Program Files\\MitCad\\web\\mitcad-webbrowser.dll!mitcad_create_component_browser+0x77fd"),
    QStringLiteral("C:\\Program Files\\MitCad\\Qt6Core.dll!QObject::qt_static_metacall+0x1653"),
};

void parsedTests() {
  const QByteArray text =
      "MitCad crash report 1\nprocess: app\nversion: 0.90.0\nplatform: Windows x86_64\npid: 42\nparent: 0\n"
      "browser: Component browser: CEF 156.0.27 | WebGL: off, a tutorial's page\n"
      "time: 1765900000\nsignal: EXCEPTION_BREAKPOINT\naddress: 0x7ffc1a10df6b\nmessage: \nstack:\n"
      "C:\\p\\libcef.dll+0x225df6b\nactions:\nhelp.tutorials\nend\n";
  const CrashReport report = parseCrashReport(text);
  CHECK(report.valid);
  CHECK(report.browser == QStringLiteral("Component browser: CEF 156.0.27 | WebGL: off, a tutorial's page"));
  CHECK(report.signal == QStringLiteral("EXCEPTION_BREAKPOINT"));
  CHECK(report.stack.size() == 1);
  // An earlier report without the line: none.
  const CrashReport older = parseCrashReport("MitCad crash report 1\nprocess: app\nsignal: SIGSEGV\nstack:\nend\n");
  CHECK(older.valid);
  CHECK(older.browser.isEmpty());
}

void runtimeTests() {
  CHECK(crashInBrowserRuntime(kWindowsStack));
  CHECK(crashInBrowserRuntime({QStringLiteral("/opt/mitcad/web/libcef.so(+0x5a1f3c2) [0x7f0011223344]")}));
  CHECK(crashInBrowserRuntime(
      {QStringLiteral("12  Chromium Embedded Framework  0x000000011a2b3c4d cef_time_from_basetime + 52")}));
  // The module's own frames, Qt's and MitCad's are not CEF's.
  CHECK(!crashInBrowserRuntime(
      {QStringLiteral("C:\\p\\mitcad-webbrowser.dll!mitcad_create_component_browser+0x77fd"),
       QStringLiteral("/usr/lib/libQt6Core.so.6(_ZN7QObject5eventEP6QEvent+0x1a) [0x7f0000001000]"),
       QStringLiteral("C:\\p\\mitcad.exe+0x999382f")}));
  CHECK(!crashInBrowserRuntime({}));
}

void tailTests() {
  const QByteArray log =
      "[100:200:1216/171950.001:WARNING:gpu/command_buffer/service/x.cc(12)] an early warning\n"
      "[100:200:1216/171959.123:FATAL:content/browser/browser_context.cc(345)] Check failed: !contexts_.empty().\n"
      "[100:200:1216/171959.124:ERROR:a.cc(1)] one\n"
      "[100:200:1216/171959.125:ERROR:a.cc(2)] two\n"
      "\n"
      "[100:200:1216/171959.126:ERROR:a.cc(3)] three\n";
  // The last two, the fatal check before them first, the prefix left out.
  const QStringList two = browserLogTail(log, 2);
  CHECK(two.size() == 3);
  CHECK(two.value(0) == QStringLiteral("FATAL content/browser/browser_context.cc(345): Check failed: !contexts_.empty()."));
  CHECK(two.value(1) == QStringLiteral("ERROR a.cc(2): two"));
  CHECK(two.value(2) == QStringLiteral("ERROR a.cc(3): three"));
  // The fatal line among the last ones: once, in its place.
  const QStringList all = browserLogTail(log, 8);
  CHECK(all.size() == 5);
  CHECK(all.count(QStringLiteral("FATAL content/browser/browser_context.cc(345): Check failed: !contexts_.empty().")) ==
        1);
  CHECK(all.value(0) == QStringLiteral("WARNING gpu/command_buffer/service/x.cc(12): an early warning"));
  // Newer Chromium's "file:line" form, and a line without a prefix.
  const QStringList newer =
      browserLogTail("[7:8:1216/101010.000001:FATAL:base/x.cc:99] Check failed: y.\nplain text\n", 1);
  CHECK(newer.size() == 2);
  CHECK(newer.value(0) == QStringLiteral("FATAL base/x.cc:99: Check failed: y."));
  CHECK(newer.value(1) == QStringLiteral("plain text"));
  // A long line is cut to 200 characters.
  const QStringList cut = browserLogTail(QByteArray(500, 'x'), 1);
  CHECK(cut.size() == 1);
  CHECK(cut.value(0).size() == 200);
  CHECK(browserLogTail(QByteArray(), 8).isEmpty());
}

void diagnosticsTests() {
  CrashReport crash;
  crash.valid = true;
  crash.process = QStringLiteral("app");
  crash.signal = QStringLiteral("EXCEPTION_BREAKPOINT");
  crash.time = 1765900000;
  crash.stack = kWindowsStack;
  crash.browser = QStringLiteral("Component browser: CEF 156.0.27");
  const QByteArray log = "[1:2:1216/171959.123:FATAL:a.cc(9)] Check failed: z.\n";
  const QStringList lines = crashBrowserDiagnostics(crash, log, crash.time + 1);
  CHECK(lines.size() == 3);
  CHECK(lines.value(0) == QStringLiteral("Web browser at the crash: Component browser: CEF 156.0.27"));
  CHECK(lines.value(1) == QStringLiteral("Web browser's log at the crash (its last lines):"));
  CHECK(lines.value(2) == QStringLiteral("  FATAL a.cc(9): Check failed: z."));
  // A log a later run changed: not this crash's.
  const QStringList later = crashBrowserDiagnostics(crash, log, crash.time + 3600);
  CHECK(later.size() == 2);
  CHECK(later.value(1) == QStringLiteral("Web browser's log at the crash: changed by a later run"));
  // No log at all.
  CHECK(crashBrowserDiagnostics(crash, QByteArray(), 0).value(1) ==
        QStringLiteral("Web browser's log at the crash: none"));
  // A crash elsewhere: its browser line only, no log.
  crash.stack = {QStringLiteral("C:\\p\\mitcad.exe+0x999382f")};
  const QStringList elsewhere = crashBrowserDiagnostics(crash, log, crash.time);
  CHECK(elsewhere.size() == 1);
  // Nothing recorded and not in CEF's library: nothing.
  crash.browser.clear();
  CHECK(crashBrowserDiagnostics(crash, log, crash.time).isEmpty());
}

} // namespace

int crashBrowserReportTests() {
  failures = 0;
  parsedTests();
  runtimeTests();
  tailTests();
  diagnosticsTests();
  return failures;
}

MITCAD_UNIT_TEST(crashBrowserReportTests);
