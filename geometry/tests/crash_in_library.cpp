// SPDX-License-Identifier: MIT
// Crashes on purpose with SIGSEGV, in a function that the kernel's library
// calls (mitcad#6809): in a Linux debug build a small program with a large
// library (libmitcad-core.so, cmake/SharedCore.cmake), as the geometry tests
// are whose crashes left no backtrace. A second thread waits. The ctest
// repo.crash-backtraces-library (tools/check-crash-backtraces.sh) looks for
// the functions' names in the backtrace of its core dump.

#include "mitcad/geometry/guard.hpp"

#include <atomic>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <thread>

namespace {

std::atomic<bool> g_waiting{false};

[[gnu::noinline]] void crash_on_purpose_waiting() {
  g_waiting = true;
  while (g_waiting) {
    std::this_thread::sleep_for(std::chrono::seconds(1));
  }
}

// A write to the first page, which no process maps.
[[gnu::noinline]] void crash_on_purpose_segv() {
  volatile std::uintptr_t address = 16;
  *reinterpret_cast<volatile int*>(address) = 1;
}

} // namespace

int main() {
  std::thread waiting(crash_on_purpose_waiting);
  while (!g_waiting) {
    std::this_thread::sleep_for(std::chrono::milliseconds(1));
  }
  // The runner waits for the core dump of a crash that the output names.
  std::puts("SIGSEGV on purpose in a call through the kernel's library, a second thread waiting");
  std::fflush(stdout);
  mitcad::geometry::run_operation("crash on purpose", [] { crash_on_purpose_segv(); });
  // Not reached.
  g_waiting = false;
  waiting.join();
  return 1;
}
