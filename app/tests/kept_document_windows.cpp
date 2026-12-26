// SPDX-License-Identifier: MIT
// Document windows on native Wayland with NVIDIA's EGL (mitcad#4344,
// framework/DisplayPlatform.hpp): only there an emptied document frame is
// kept for reuse instead of destroyed (the test setting forces either way);
// the routines of a staged restart or update run once, the last registered
// first, when such a run ends before QApplication's teardown
// (framework/EndRoutines.hpp); a crash report says the display platform of
// the run that crashed, which its handler wrote as "display:"
// (report/ReportText.hpp).
#include "UnitTests.hpp"
#include "framework/DisplayPlatform.hpp"
#include "framework/EndRoutines.hpp"
#include "report/ReportText.hpp"

#include <cstdio>

#include <QByteArray>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "kept_document_windows.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::keepsDocumentWindows;

void decisionTests() {
  const QString none;
  // The reported setup: native Wayland, NVIDIA's EGL.
  CHECK(keepsDocumentWindows(QStringLiteral("wayland"), QStringLiteral("NVIDIA"), none));
  CHECK(keepsDocumentWindows(QStringLiteral("wayland"), QStringLiteral("NVIDIA Corporation"), none));
  // Unchanged: Mesa on Wayland, X11 and XWayland on any driver, other
  // platforms, Qt on GLX (no EGL vendor).
  CHECK(!keepsDocumentWindows(QStringLiteral("wayland"), QStringLiteral("Mesa Project"), none));
  CHECK(!keepsDocumentWindows(QStringLiteral("xcb"), QStringLiteral("NVIDIA"), none));
  CHECK(!keepsDocumentWindows(QStringLiteral("xcb"), QString(), none));
  CHECK(!keepsDocumentWindows(QStringLiteral("windows"), QString(), none));
  CHECK(!keepsDocumentWindows(QStringLiteral("cocoa"), QString(), none));
  CHECK(!keepsDocumentWindows(QStringLiteral("wayland"), QString(), none));
  // The test setting (MITCAD_TEST_KEEP_DOCUMENT_WINDOWS) forces either way.
  CHECK(keepsDocumentWindows(QStringLiteral("xcb"), QStringLiteral("Mesa Project"), QStringLiteral("1")));
  CHECK(!keepsDocumentWindows(QStringLiteral("wayland"), QStringLiteral("NVIDIA"), QStringLiteral("0")));
  CHECK(keepsDocumentWindows(QStringLiteral("wayland"), QStringLiteral("NVIDIA"), QStringLiteral("yes")));

  // The run's choice: off until main() sets it.
  const bool before = mitcad::keptDocumentWindows();
  CHECK(!before);
  mitcad::setKeptDocumentWindows(true);
  CHECK(mitcad::keptDocumentWindows());
  mitcad::setKeptDocumentWindows(false);
  CHECK(!mitcad::keptDocumentWindows());
  mitcad::setKeptDocumentWindows(before);
}

QStringList endOrder;
void firstRoutine() { endOrder << QStringLiteral("first"); }
void secondRoutine() { endOrder << QStringLiteral("second"); }

void endRoutineTests() {
  endOrder.clear();
  mitcad::addEndRoutine(firstRoutine);
  mitcad::addEndRoutine(secondRoutine);
  mitcad::runEndRoutinesNow();
  // As QCoreApplication's destructor calls its post routines.
  CHECK(endOrder == QStringList({QStringLiteral("second"), QStringLiteral("first")}));
  // Each once: taken out of the list (and Qt's).
  mitcad::runEndRoutinesNow();
  CHECK(endOrder.size() == 2);
  CHECK(mitcad::endRoutineList().empty());
}

void diagnosticsLineTests() {
  using mitcad::report::displayPlatformDiagnosticsLine;
  const QString wayland = QStringLiteral(
      "wayland (a Wayland session: WAYLAND_DISPLAY wayland-0); emptied document windows are kept for reuse");
  const QString x11 = QStringLiteral("xcb (a Wayland session, run on X11 (XWayland; MITCAD_WAYLAND=1 for native "
                                     "Wayland); OpenGL through xcb_egl)");
  // Feedback and errors: this run's.
  CHECK(displayPlatformDiagnosticsLine(x11, false, QString()) == QStringLiteral("Display platform: ") + x11);
  // A crash: the crashed run's, not this one's.
  CHECK(displayPlatformDiagnosticsLine(x11, true, wayland) == QStringLiteral("Display platform: ") + wayland);
  // A crash report without one (an earlier release): this run's, said so.
  CHECK(displayPlatformDiagnosticsLine(x11, true, QString()) ==
        QStringLiteral("Display platform: not recorded by the run that crashed; this run: ") + x11);
  // Windows and macOS set none: no line.
  CHECK(displayPlatformDiagnosticsLine(QString(), false, QString()).isEmpty());
  CHECK(displayPlatformDiagnosticsLine(QString(), true, QString()).isEmpty());
}

void crashReportTests() {
  const QByteArray file =
      "MitCad crash report 1\nprocess: app\nversion: 0.86.0\nplatform: Linux 7.3.7 x86_64\npid: 4242\nparent: 0\n"
      "display: wayland (a Wayland session: WAYLAND_DISPLAY wayland-0)\n"
      "time: 1760000000\nsignal: SIGSEGV\naddress: 0x0\nmessage: \nstack:\n"
      "/usr/lib/libwayland-client.so.0(wl_event_queue_destroy+0x2a) [0x7ffff7f84949]\n"
      "actions:\ncommand inspect.print_analysis\nend\n";
  const mitcad::report::CrashReport report = mitcad::report::parseCrashReport(file);
  CHECK(report.valid);
  CHECK(report.display == QStringLiteral("wayland (a Wayland session: WAYLAND_DISPLAY wayland-0)"));
  CHECK(report.signal == QStringLiteral("SIGSEGV"));
  CHECK(report.stack.size() == 1);
  // An earlier release's report has no display line.
  QByteArray older = file;
  older.replace("display: wayland (a Wayland session: WAYLAND_DISPLAY wayland-0)\n", "");
  const mitcad::report::CrashReport earlier = mitcad::report::parseCrashReport(older);
  CHECK(earlier.valid && earlier.display.isEmpty());
}

} // namespace

int keptDocumentWindowsTests() {
  failures = 0;
  decisionTests();
  endRoutineTests();
  diagnosticsLineTests();
  crashReportTests();
  return failures;
}
MITCAD_UNIT_TEST(keptDocumentWindowsTests);
