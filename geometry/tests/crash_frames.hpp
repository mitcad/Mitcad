// SPDX-License-Identifier: MIT
// The frames of the thread that crashed, written by the test program itself
// to stderr (mitcad#6337): the check reads a crash's core dump with gdb, and
// gdb ran out of its memory both times this program crashed (twice in 34
// runs), so nothing said where.
//
//   test-crash: signal <n> at address 0x<address>
//   <library>(<function>+0x<offset>) [0x<address>]     a line for each frame
//   test-crash: end
//
// The crash then goes on as without it: the same signal at the same place,
// the same exit code, a core dump where they are kept. A crash without these
// lines had no stack left to write them from. Nothing is written on Windows
// or with a C library without <execinfo.h>.
#pragma once

#if !defined(_WIN32) && defined(__has_include)
#if __has_include(<execinfo.h>)
#include <atomic>
#include <csignal>
#include <cstddef>
#include <cstdint>
#include <initializer_list>

#include <execinfo.h>
#include <signal.h>
#include <unistd.h>
#define MITCAD_TEST_CRASH_FRAMES 1
#endif
#endif

namespace mitcad_test {

#ifdef MITCAD_TEST_CRASH_FRAMES

// Only what a signal handler may call from here on.
inline void crash_put(const char* text) {
  std::size_t length = 0;
  while (text[length] != '\0') {
    ++length;
  }
  if (write(STDERR_FILENO, text, length) < 0) {
    return; // (Nothing left to tell it to.)
  }
}

inline void crash_put_number(std::uintptr_t value, unsigned base) {
  char digits[2 * sizeof(value) + 8];
  std::size_t at = sizeof digits - 1;
  digits[at] = '\0';
  do {
    digits[--at] = "0123456789abcdef"[value % base];
    value /= base;
  } while (value != 0 && at > 0);
  crash_put(digits + at);
}

inline void on_crash(int number, siginfo_t* info, void*) {
  // One thread writes; another that crashes meanwhile waits for the end.
  static std::atomic_flag writing = ATOMIC_FLAG_INIT;
  if (writing.test_and_set()) {
    for (;;) {
      pause();
    }
  }
  crash_put("\ntest-crash: signal ");
  crash_put_number(static_cast<std::uintptr_t>(number), 10);
  crash_put(" at address 0x");
  crash_put_number(info != nullptr ? reinterpret_cast<std::uintptr_t>(info->si_addr) : 0, 16);
  crash_put("\n");
  void* frames[64];
  backtrace_symbols_fd(frames, backtrace(frames, 64), STDERR_FILENO);
  crash_put("test-crash: end\n");
  // The faulting instruction runs again on return and now ends the program,
  // with the crash's own stack in the core dump (abort raises again itself).
  struct sigaction action {};
  sigemptyset(&action.sa_mask);
  action.sa_handler = SIG_DFL;
  sigaction(number, &action, nullptr);
}

#endif

// From now on a crash of any thread writes its frames.
inline void write_frames_at_a_crash() {
#ifdef MITCAD_TEST_CRASH_FRAMES
  // The first backtrace() loads the unwinder, which allocates: not in a
  // handler.
  void* frames[2];
  backtrace(frames, 2);
  struct sigaction action {};
  sigemptyset(&action.sa_mask);
  action.sa_flags = SA_SIGINFO;
  action.sa_sigaction = on_crash;
  for (const int number : {SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGABRT}) {
    sigaction(number, &action, nullptr);
  }
#endif
}

} // namespace mitcad_test
