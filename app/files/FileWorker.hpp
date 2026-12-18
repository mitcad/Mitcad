// SPDX-License-Identifier: MIT
#pragma once

#include <utility>

#include <QCoreApplication>
#include <QObject>
#include <QPointer>
#include <QThreadPool>

namespace mitcad {

// Small file work off the UI thread (mitcad#5170), so that a slow network
// folder does not hold the window up: one piece at a time, in the order
// given, on a thread of the worker's own. What the work gives goes to
// `done` on the UI thread, unless the object that asked is gone by then
// (what it enqueued is still done: a lock's release at the window's end).
//
// The workers are the application's children: its end waits for the work
// under way, as autosave's does.
class FileWorker : public QObject {
public:
  explicit FileWorker(QObject* parent) : QObject(parent) { m_pool.setMaxThreadCount(1); }
  ~FileWorker() override { m_pool.waitForDone(); }
  FileWorker(const FileWorker&) = delete;
  FileWorker& operator=(const FileWorker&) = delete;

  // The owner files' (DesignFileLock.hpp): one for all the windows, so that
  // a file one window lets go is free for the next window that asks.
  static FileWorker& locks() { return shared(lockWorker()); }
  // Waits for their work at most `ms` (an end of MitCad that does not
  // destroy the application object, main()): the owner files let go are
  // removed then.
  static void finishLocks(int ms) {
    if (FileWorker* worker = lockWorker()) {
      worker->finish(ms);
    }
  }
  // Reading the open designs' files (DesignFileWatch.hpp).
  static FileWorker& digests() {
    static QPointer<FileWorker> worker;
    return shared(worker);
  }

  // `work()` on the worker's thread, then `done(const Result&)` here.
  template <class Work, class Done> void run(QObject* owner, Work work, Done done) {
    m_pool.start([this, guard = QPointer<QObject>(owner), work = std::move(work), done = std::move(done)] {
      QMetaObject::invokeMethod(
          this,
          [guard, done, result = work()] {
            if (guard) {
              done(result);
            }
          },
          Qt::QueuedConnection);
    });
  }

  // `work()` alone.
  template <class Work> void run(Work work) {
    m_pool.start([work = std::move(work)] { work(); });
  }

  // Waits until nothing is under way, at most `ms`; false when it still is.
  bool finish(int ms) { return m_pool.waitForDone(ms); }

private:
  static QPointer<FileWorker>& lockWorker() {
    static QPointer<FileWorker> worker;
    return worker;
  }
  static FileWorker& shared(QPointer<FileWorker>& worker) {
    if (!worker) {
      worker = new FileWorker(QCoreApplication::instance());
    }
    return *worker;
  }

  QThreadPool m_pool;
};

} // namespace mitcad
