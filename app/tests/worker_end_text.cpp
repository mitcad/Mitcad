// SPDX-License-Identifier: MIT
// How a worker process of MitCad's ended, for the log (mitcad#7060,
// framework/WorkerEndText.hpp): the words of an exit and of a crash, and
// that no source which reads a worker's end leaves it out of the log. The
// workers are started from app/files (the import worker) and app/render
// (the render worker); a new source there that asks QProcess how a process
// ended is found by this test.
#include "UnitTests.hpp"
#include "framework/WorkerEndText.hpp"

#include <cstdio>

#include <QByteArray>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    ++failures;
    std::fprintf(stderr, "worker_end_text.cpp:%d: check failed: %s\n", line, expression);
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

void textTests() {
  CHECK(mitcad::workerEndText(3, false) == QStringLiteral("exit code 3"));
#ifdef Q_OS_WIN
  CHECK(mitcad::workerEndText(static_cast<int>(0xC0000409), true) == QStringLiteral("crashed, exit code 0xc0000409"));
#else
  CHECK(mitcad::workerEndText(11, true) == QStringLiteral("crashed, signal 11"));
#endif
}

void sourceTests() {
  int found = 0;
  for (const QString& folder : {QStringLiteral("files"), QStringLiteral("render")}) {
    const QDir sources(QStringLiteral(MITCAD_WORKER_END_SOURCES) + QLatin1Char('/') + folder);
    for (const QFileInfo& info : sources.entryInfoList({QStringLiteral("*.cpp")}, QDir::Files)) {
      QFile file(info.absoluteFilePath());
      if (!file.open(QIODevice::ReadOnly)) {
        continue;
      }
      const QByteArray text = file.readAll();
      if (!text.contains("QProcess::CrashExit") && !text.contains("QProcess::NormalExit")) {
        continue;
      }
      ++found;
      if (!text.contains("workerEndText(")) {
        ++failures;
        std::fprintf(stderr, "worker_end_text.cpp: %s/%s reads how a process ended and does not log it (workerEndText)\n",
                     qPrintable(folder), qPrintable(info.fileName()));
      }
    }
  }
  // The import, the rendered view, the final render and the device list.
  CHECK(found >= 4);
}

int workerEndTextTests() {
  textTests();
  sourceTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(workerEndTextTests);
