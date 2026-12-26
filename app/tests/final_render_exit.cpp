// SPDX-License-Identifier: MIT
// The final render's worker ends after its image (mitcad#4556, GitHub
// mitcad/Mitcad#1588): render::FinalRender says finished() at the worker's
// "done" and exited() only once the process is gone, so that Export
// Turntable writes the next frame's job and scene into the same folder
// after the last worker has let go of them. With a stand-in worker
// (tests/final_render_stub_worker.cpp) that stays a while after "done",
// holding its job file open as the worker did before, and that ends only
// after its stdin ends, as the worker on Linux:
// - finished() comes first, the worker's stdin is closed at it so that it
//   can end, exited() comes after the worker's own exit, without
//   a problem, and the next job written into the same file then starts and
//   ends the same way (two frames in a row);
// - a worker that ends with another exit status after its image: exited()
//   says so, and no worker is left;
// - cancel() while the worker is ending: it is ended, exited() follows
//   without a problem, no worker is left, and a new render in the same
//   folder afterwards (a second export) completes.
#include "UnitTests.hpp"
#include "render/RenderBatch.hpp"

#include <cstdio>

#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QJsonObject>
#include <QObject>
#include <QStringList>
#include <QTemporaryDir>
#include <QTimer>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "final_render_exit.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::render::FinalRender;

// The stand-in's path, from tests/unit/final_render_exit.cmake; without it
// the checks fail.
#ifndef MITCAD_TEST_FINAL_RENDER_STUB
#define MITCAD_TEST_FINAL_RENDER_STUB ""
#endif

QString stubWorker() { return QString::fromUtf8(MITCAD_TEST_FINAL_RENDER_STUB); }

// A job for the stand-in: the frame's image path, and how long it stays
// after "done" and with which exit status it ends.
QJsonObject stubJob(const QTemporaryDir& folder, int frame, int lingerMs, int exitStatus) {
  return {{QStringLiteral("output"),
           QJsonObject{{QStringLiteral("path"), folder.filePath(QStringLiteral("frame-%1.png").arg(frame))}}},
          {QStringLiteral("stub"), QJsonObject{{QStringLiteral("log"), folder.filePath(QStringLiteral("stub.log"))},
                                               {QStringLiteral("linger_ms"), lingerMs},
                                               {QStringLiteral("exit"), exitStatus}}}};
}

// The stand-in's notes so far: "started", "exiting", one a line.
QStringList notes(const QTemporaryDir& folder) {
  QFile log(folder.filePath(QStringLiteral("stub.log")));
  if (!log.open(QIODevice::ReadOnly)) {
    return {};
  }
  return QString::fromUtf8(log.readAll()).split(QLatin1Char('\n'), Qt::SkipEmptyParts);
}

// Runs the loop until `done` or 20 s.
void runUntil(QEventLoop& loop, const bool& done) {
  QTimer guard;
  guard.setSingleShot(true);
  QObject::connect(&guard, &QTimer::timeout, &loop, &QEventLoop::quit);
  guard.start(20000);
  if (!done) {
    loop.exec();
  }
}

// Two frames in a row through the same job file, each started once the
// last worker has exited.
void twoFrames() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const QString jobPath = folder.filePath(QStringLiteral("job.json"));
  FinalRender render;
  QEventLoop loop;
  QStringList order;
  int frame = 1;
  bool done = false;
  QObject::connect(&render, &FinalRender::finished, &loop,
                   [&](const QString&, const QSize&, int, double) { order << QStringLiteral("finished %1").arg(frame); });
  QObject::connect(&render, &FinalRender::failed, &loop, [&](const QString& reason) {
    order << QStringLiteral("failed %1: %2").arg(frame).arg(reason);
    done = true;
    loop.quit();
  });
  QObject::connect(&render, &FinalRender::exited, &loop, [&](const QString& problem) {
    order << QStringLiteral("exited %1%2").arg(frame).arg(problem.isEmpty() ? QString() : QStringLiteral(": ") + problem);
    // The worker is gone: it wrote its last note before it ended.
    CHECK(!render.hasProcess() && !render.isRunning());
    CHECK(notes(folder).count(QStringLiteral("exiting")) == frame);
    if (frame == 1) {
      frame = 2;
      // The next frame's job into the same file (on Windows a worker still
      // holding it would refuse this).
      CHECK(render.start(stubWorker(), stubJob(folder, 2, 100, 0), jobPath));
      return;
    }
    done = true;
    loop.quit();
  });
  CHECK(render.start(stubWorker(), stubJob(folder, 1, 100, 0), jobPath));
  runUntil(loop, done);
  CHECK(done);
  CHECK(order == QStringList({QStringLiteral("finished 1"), QStringLiteral("exited 1"), QStringLiteral("finished 2"),
                              QStringLiteral("exited 2")}));
  if (order.size() != 4) {
    std::fprintf(stderr, "final_render_exit.cpp: two frames: %s\n", qPrintable(order.join(QStringLiteral("; "))));
  }
  // Each worker's stdin closed at its "done", so that it could end.
  CHECK(notes(folder) == QStringList({QStringLiteral("started"), QStringLiteral("stdin ended"),
                                      QStringLiteral("exiting"), QStringLiteral("started"),
                                      QStringLiteral("stdin ended"), QStringLiteral("exiting")}));
  if (notes(folder).size() != 6) {
    std::fprintf(stderr, "final_render_exit.cpp: two frames' notes: %s\n",
                 qPrintable(notes(folder).join(QStringLiteral("; "))));
  }
  CHECK(!render.hasProcess());
}

// A worker that ends badly after its image: exited() says so.
void failingExit() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  FinalRender render;
  QEventLoop loop;
  bool finished = false;
  bool done = false;
  QString said;
  QObject::connect(&render, &FinalRender::finished, &loop,
                   [&](const QString&, const QSize&, int, double) { finished = true; });
  QObject::connect(&render, &FinalRender::exited, &loop, [&](const QString& problem) {
    said = problem;
    done = true;
    loop.quit();
  });
  CHECK(render.start(stubWorker(), stubJob(folder, 1, 50, 3), folder.filePath(QStringLiteral("job.json"))));
  runUntil(loop, done);
  CHECK(finished && done);
  CHECK(said.contains(QStringLiteral("exit code 3")));
  CHECK(!render.hasProcess());
}

// Cancel while the worker is ending: it is ended, none is left, and a new
// render in the same folder completes afterwards.
void cancelWhileEnding() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const QString jobPath = folder.filePath(QStringLiteral("job.json"));
  {
    FinalRender render;
    QEventLoop loop;
    bool done = false;
    bool cancelled = false;
    QString said = QStringLiteral("none");
    QElapsedTimer sinceCancel;
    QObject::connect(&render, &FinalRender::finished, &loop, [&](const QString&, const QSize&, int, double) {
      CHECK(!render.isRunning());
      sinceCancel.start();
      render.cancel();
      // The time a worker gets to end by itself, made short.
      auto* stopTimer = render.findChild<QTimer*>(QString(), Qt::FindDirectChildrenOnly);
      CHECK(stopTimer != nullptr && stopTimer->isActive());
      if (stopTimer != nullptr) {
        stopTimer->setInterval(100);
      }
    });
    QObject::connect(&render, &FinalRender::cancelled, &loop, [&] { cancelled = true; });
    QObject::connect(&render, &FinalRender::exited, &loop, [&](const QString& problem) {
      said = problem;
      done = true;
      loop.quit();
    });
    // It would stay 30 s by itself.
    CHECK(render.start(stubWorker(), stubJob(folder, 1, 30000, 0), jobPath));
    runUntil(loop, done);
    CHECK(done && said.isEmpty() && !cancelled);
    CHECK(!render.hasProcess());
    // Ended, not by its own exit, within the stop time and a margin.
    CHECK(notes(folder).contains(QStringLiteral("stdin ended")) && !notes(folder).contains(QStringLiteral("exiting")));
    // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below the stand-in's own 30 s.
    CHECK(sinceCancel.isValid() && sinceCancel.elapsed() < 15000);
  }
  // A second export after the cancel, in the same folder.
  FinalRender again;
  QEventLoop loop;
  bool finished = false;
  bool done = false;
  QString said = QStringLiteral("none");
  QObject::connect(&again, &FinalRender::finished, &loop,
                   [&](const QString&, const QSize&, int, double) { finished = true; });
  QObject::connect(&again, &FinalRender::exited, &loop, [&](const QString& problem) {
    said = problem;
    done = true;
    loop.quit();
  });
  CHECK(again.start(stubWorker(), stubJob(folder, 2, 50, 0), jobPath));
  runUntil(loop, done);
  CHECK(finished && done && said.isEmpty());
  CHECK(notes(folder).count(QStringLiteral("exiting")) == 1);
}

} // namespace

int finalRenderExitTests() {
  failures = 0;
  CHECK(!stubWorker().isEmpty());
  if (stubWorker().isEmpty()) {
    return failures;
  }
  twoFrames();
  failingExit();
  cancelWhileEnding();
  return failures;
}

MITCAD_UNIT_TEST(finalRenderExitTests);
