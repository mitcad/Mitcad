// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>
#include <atomic>
#include <condition_variable>
#include <cstddef>
#include <exception>
#include <functional>
#include <memory>
#include <mutex>

#include <QThread>
#include <QThreadPool>
#include <QtGlobal>

namespace mitcad {

// The threads that help sharedLoop(), apart from the application's global
// pool, whose long tasks would keep the helpers from starting.
//
// Never destroyed on Windows (mitcad#6402): its destructor waits for the
// pool's threads, and there it would run among the process's exit functions,
// under the C runtime's exit lock. The first Qt thread of a process registers
// statics of Qt's own as it starts, which takes the same lock: a process that
// ended while its first helper was still starting never ended. ExitProcess
// ends the threads before any DLL's statics go. Elsewhere the exit functions
// run without such a lock, and the wait keeps a late helper from statics
// already gone.
inline QThreadPool& sharedLoopPool() {
#ifdef Q_OS_WIN
  static QThreadPool* const pool = new QThreadPool();
  return *pool;
#else
  static QThreadPool pool;
  return pool;
#endif
}

// Calls task(from, to) for each block of [0, size), on the calling thread and
// on threads that help it, and returns once every block is done. For the
// window's thread and loops of a few milliseconds (mitcad#6489): the caller
// works through the blocks itself and waits only for a helper that is inside
// a block. OCCT's OSD_Parallel::For waits until every thread of its pool has
// woken and gone idle again, also when no block was left for it: beside other
// programs, where such a thread waits its turn for a processor, a loop of 9 ms
// took 97.
//
// Each call of the task writes only what belongs to its own block. The first
// exception of a task is thrown again here, once no helper works any more;
// the blocks not begun by then are left out.
template <typename Task>
void sharedLoop(std::size_t size, std::size_t block, const Task& task) {
  if (size == 0) {
    return;
  }
  const std::size_t step = std::max<std::size_t>(block, 1);
  const std::size_t blocks = (size - 1) / step + 1;
  if (blocks == 1) {
    task(std::size_t{0}, size);
    return;
  }
  // Shared with the helpers: one that starts after the loop has ended reads
  // `closed` here and touches nothing of the caller's.
  struct State {
    std::atomic<std::size_t> next{0};
    std::mutex mutex;
    std::condition_variable left;
    std::size_t inside = 0;
    bool closed = false;
    std::exception_ptr failure;
  };
  const auto state = std::make_shared<State>();
  const Task* const work = &task;
  const auto run = [work, size, step, blocks](State& shared) {
    try {
      for (std::size_t at = shared.next++; at < blocks; at = shared.next++) {
        (*work)(at * step, std::min(size, (at + 1) * step));
      }
    } catch (...) {
      shared.next = blocks;
      const std::lock_guard<std::mutex> lock(shared.mutex);
      if (!shared.failure) {
        shared.failure = std::current_exception();
      }
    }
  };
  constexpr std::size_t kMostHelpers = 15;
  const std::size_t others = static_cast<std::size_t>(std::max(QThread::idealThreadCount(), 1)) - 1;
  const std::size_t helpers = std::min({blocks - 1, others, kMostHelpers});
  for (std::size_t helper = 0; helper < helpers; ++helper) {
    sharedLoopPool().start(std::function<void()>([state, run] {
      {
        const std::lock_guard<std::mutex> lock(state->mutex);
        if (state->closed) {
          return;
        }
        ++state->inside;
      }
      run(*state);
      const std::lock_guard<std::mutex> lock(state->mutex);
      --state->inside;
      state->left.notify_all();
    }));
  }
  run(*state);
  std::unique_lock<std::mutex> lock(state->mutex);
  state->closed = true;
  state->left.wait(lock, [&state] { return state->inside == 0; });
  if (state->failure) {
    std::rethrow_exception(state->failure);
  }
}

} // namespace mitcad
