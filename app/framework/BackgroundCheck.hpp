// SPDX-License-Identifier: MIT
#pragma once

// A check that would hold the UI thread (an outside program it starts,
// file probes a real-time scanner slows down) run on the thread pool, its
// answer handed back on the UI thread (mitcad#5518: Preferences froze for
// seconds while git and the slicers were looked for).
//
// `work` runs on a pool thread and must touch no widget; `done(answer)`
// runs on the UI thread, and only while `context` still exists: a window
// closed before the check answered gets nothing. A check is a job for the
// UI tests: it logs "Computing <label> started" and, once its answer is
// handled (or dropped), "Computing <label> done in <n> ms", which the
// tests' idle waits (ui_wait_idle, the in-process driver) wait for, and
// the sync waits while it runs (TestSync::watch); so a test reads what the
// answer logs, and works the controls it fills, as it did when the check
// ran on the UI thread.
//
// Newest wins: a BackgroundChecks counter in the object that starts the
// checks tells an older answer, which `done` drops.

#include <QByteArray>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMetaObject>
#include <QObject>
#include <QPointer>
#include <QProcessEnvironment>
#include <QString>
#include <QStringList>
#include <QThreadPool>
#include <QTimer>
#include <QtLogging>

#include <utility>

#include "TestSync.hpp"

namespace mitcad {

// How long the UI tests' sync waits at most for a check.
inline constexpr int kBackgroundCheckWatchMs = 60000;

template <typename Work, typename Done>
void runBackgroundCheck(QObject* context, const QString& label, Work work, Done done) {
  qDebug().noquote() << QStringLiteral("Computing %1 started").arg(label);
  QElapsedTimer clock;
  clock.start();
  auto* running = new QTimer(context);
  running->setSingleShot(true);
  TestSync::watch(running);
  running->start(kBackgroundCheckWatchMs);
  const QPointer<QObject> guard(context);
  const QPointer<QTimer> timer(running);
  // The pointers are only copied on the pool thread; they are read on the
  // UI thread.
  QThreadPool::globalInstance()->start([guard, timer, label, clock, work, done] {
    auto answer = work();
    QCoreApplication* app = QCoreApplication::instance();
    if (app == nullptr) {
      return;
    }
    QMetaObject::invokeMethod(
        app,
        [guard, timer, label, clock, answer, done] {
          if (timer) {
            timer->stop();
            timer->deleteLater();
          }
          if (guard) {
            done(answer);
          }
          qDebug().noquote() << QStringLiteral("Computing %1 done in %2 ms").arg(label).arg(clock.elapsed());
        },
        Qt::QueuedConnection);
  });
}

// The process's environment as a JSON object of its variables, taken on
// the UI thread, which alone sets variables, for a check that runs a
// program (git_info_at): the check then reads none of the process's
// environment while the UI thread may set one (setenv while another thread
// reads the environment is undefined behaviour in C).
inline QByteArray environmentForCheck() {
  const QProcessEnvironment environment = QProcessEnvironment::systemEnvironment();
  QJsonObject variables;
  const QStringList names = environment.keys();
  for (const QString& name : names) {
    variables.insert(name, environment.value(name));
  }
  return QJsonDocument(variables).toJson(QJsonDocument::Compact);
}

// The checks an object started: start() numbers a new one, isLatest()
// tells whether no newer one started since.
class BackgroundChecks {
public:
  int start() { return ++m_latest; }
  bool isLatest(int check) const { return check == m_latest; }

private:
  int m_latest = 0;
};

} // namespace mitcad
