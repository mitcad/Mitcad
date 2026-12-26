// SPDX-License-Identifier: MIT
// A hang inside a file dialog (mitcad#6553): which dialogs are the system's
// (framework/Dialogs.hpp, systemFileDialog), the hang's first line with the
// step held while one runs, and without it while Qt's own runs
// (framework/HangWatchdog.hpp).
#include "UnitTests.hpp"
#include "framework/Dialogs.hpp"
#include "framework/HangWatchdog.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QEventLoop>
#include <QFileDialog>
#include <QString>
#include <QThread>
#include <QTimer>

#include "mcp/LogRing.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "hang_file_dialog.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr int kThresholdMs = 100;
constexpr int kHangMs = 300;

QString stepWords() { return QStringLiteral("in UI step: ") + QLatin1String(mitcad::kSystemFileDialogStep); }

// The event loop turns, so that the watchdog sees it alive.
void turn(int milliseconds) {
  QEventLoop loop;
  QTimer::singleShot(milliseconds, &loop, &QEventLoop::quit);
  loop.exec();
}

// The hang lines since `since` of the action named: how many, and how many
// of them with the step.
struct HangLines {
  int all = 0;
  int withStep = 0;
};

HangLines hangLines(quint64 since, const QString& action) {
  HangLines found;
  for (const mitcad::mcp::LogLine& line : mitcad::mcp::logLines(since, 5000)) {
    if (line.text.startsWith(QStringLiteral("UI not responding for ")) && line.text.contains(action)) {
      ++found.all;
      found.withStep += line.text.contains(stepWords()) ? 1 : 0;
    }
  }
  return found;
}

quint64 logEnd() {
  quint64 next = 0;
  mitcad::mcp::logLines(0, 1, &next);
  return next > 0 ? next - 1 : 0;
}

void whichDialogTests() {
  const bool before = QCoreApplication::testAttribute(Qt::AA_DontUseNativeDialogs);
  QFileDialog dialog;
  QDialog other;
  QCoreApplication::setAttribute(Qt::AA_DontUseNativeDialogs, false);
#ifdef Q_OS_WIN
  CHECK(mitcad::systemFileDialog(&dialog));
#else
  // Linux's and macOS's hang lines stay as they were.
  CHECK(!mitcad::systemFileDialog(&dialog));
#endif
  CHECK(!mitcad::systemFileDialog(&other));
  CHECK(!mitcad::systemFileDialog(nullptr));
  // --no-native-dialogs, and one dialog that asks for Qt's own.
  QCoreApplication::setAttribute(Qt::AA_DontUseNativeDialogs, true);
  CHECK(!mitcad::systemFileDialog(&dialog));
  QCoreApplication::setAttribute(Qt::AA_DontUseNativeDialogs, false);
  dialog.setOption(QFileDialog::DontUseNativeDialog);
  CHECK(!mitcad::systemFileDialog(&dialog));
  QCoreApplication::setAttribute(Qt::AA_DontUseNativeDialogs, before);
}

void hangLineTests() {
  mitcad::HangWatchdog watchdog(kThresholdMs);

  // Under the step. A busy machine may have stalled the loop just before
  // it, and that hang's line then came without the step: again.
  const QString held = QStringLiteral("unit test hang in the system's dialog");
  HangLines lines;
  for (int attempt = 0; attempt < 5 && lines.withStep == 0; ++attempt) {
    turn(100);
    const quint64 since = logEnd();
    mitcad::HangWatchdog::noteActivity(held);
    {
      // Braces: with parentheses MSVC reads a function's declaration (C2751).
      const mitcad::HangWatchdog::UiStep step{QLatin1String(mitcad::kSystemFileDialogStep)};
      QThread::msleep(kHangMs);
    }
    lines = hangLines(since, held);
  }
  CHECK(lines.withStep == 1);

  // Qt's own dialog, run as the application runs every dialog: its hang's
  // line names no system dialog, and the step above has ended.
  const QString own = QStringLiteral("unit test hang in Qt's dialog");
  const quint64 since = logEnd();
  mitcad::HangWatchdog::noteActivity(own);
  QFileDialog dialog;
  dialog.setOption(QFileDialog::DontUseNativeDialog);
  QTimer::singleShot(100, &dialog, [&dialog] {
    QThread::msleep(kHangMs);
    dialog.reject();
  });
  CHECK(mitcad::execDialog(&dialog) == QDialog::Rejected);
  lines = hangLines(since, own);
  CHECK(lines.all >= 1);
  CHECK(lines.withStep == 0);
  mitcad::HangWatchdog::noteActivity(QString());
}

} // namespace

int hangFileDialogTests() {
  failures = 0;
  whichDialogTests();
  mitcad::mcp::installLogRing();
  hangLineTests();
  mitcad::mcp::removeLogRing();
  return failures;
}
MITCAD_UNIT_TEST(hangFileDialogTests);
