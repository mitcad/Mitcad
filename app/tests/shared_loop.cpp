// SPDX-License-Identifier: MIT
// sharedLoop (framework/SharedLoop.hpp, mitcad#6489): every item is taken
// once, a loop ends while none of its helpers gets a thread, a helper that
// starts after its loop has ended does nothing, a task's exception reaches
// the caller, and a process ends while a helper of its first loop is still
// starting (mitcad#6402).
#include "framework/SharedLoop.hpp"

#include <atomic>
#include <cstddef>
#include <cstdio>
#include <future>
#include <stdexcept>
#include <vector>

#include "bundled_test.hpp"

namespace {

int failures = 0;

#define CHECK(condition)                                                                 \
  do {                                                                                   \
    if (!(condition)) {                                                                  \
      std::fprintf(stderr, "%s:%d: CHECK(%s) failed\n", __FILE__, __LINE__, #condition); \
      ++failures;                                                                        \
    }                                                                                    \
  } while (false)

// How often each of `size` items was taken: once.
bool eachOnce(std::size_t size, std::size_t block) {
  std::vector<int> taken(size, 0);
  mitcad::sharedLoop(size, block, [&taken](std::size_t from, std::size_t to) {
    for (std::size_t at = from; at < to; ++at) {
      ++taken[at];
    }
  });
  for (const int times : taken) {
    if (times != 1) {
      return false;
    }
  }
  return true;
}

void everyItem() {
  CHECK(eachOnce(0, 16));
  CHECK(eachOnce(1, 16));
  CHECK(eachOnce(16, 16));
  CHECK(eachOnce(17, 16));
  CHECK(eachOnce(100000, 256));
  CHECK(eachOnce(5, 0)); // a block of nothing is one of one item
}

// The pool's threads all held: the caller does every block itself, and the
// helpers that start later find the loop ended.
void withoutHelpers() {
  std::promise<void> open;
  const std::shared_future<void> gate = open.get_future().share();
  QThreadPool& pool = mitcad::sharedLoopPool();
  for (int i = 0; i < pool.maxThreadCount(); ++i) {
    pool.start([gate] { gate.wait(); });
  }
  std::atomic<int> calls{0};
  {
    std::vector<int> taken(4096, 0);
    mitcad::sharedLoop(taken.size(), 64, [&taken, &calls](std::size_t from, std::size_t to) {
      ++calls;
      for (std::size_t at = from; at < to; ++at) {
        ++taken[at];
      }
    });
    CHECK(calls == 64);
    for (const int times : taken) {
      CHECK(times == 1);
    }
  }
  open.set_value();
  pool.waitForDone();
  CHECK(calls == 64);
}

void failing() {
  bool thrown = false;
  try {
    mitcad::sharedLoop(1000, 10, [](std::size_t from, std::size_t) {
      if (from == 500) {
        throw std::runtime_error("item 500");
      }
    });
  } catch (const std::runtime_error&) {
    thrown = true;
  }
  CHECK(thrown);
  CHECK(eachOnce(1000, 10)); // the next loop is whole again
}

} // namespace

MITCAD_BUNDLED_TEST(shared_loop) {
  everyItem();
  withoutHelpers();
  failing();
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("shared loop: ok\n");
  return 0;
}

// The process's first loop, and then its end at once: the helper is most
// likely still starting while the exit functions run. That the process ends
// is the check, by the test's time limit (on Windows it did not).
MITCAD_BUNDLED_TEST(shared_loop_at_exit) {
  CHECK(eachOnce(2, 1));
  return failures == 0 ? 0 : 1;
}
