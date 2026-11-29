// SPDX-License-Identifier: MIT
#include "render/RenderThreadGuard.hpp"

#include <atomic>
#include <cstdio>
#include <cstdlib>
#include <mutex>
#include <new>

namespace mitcad::render {

namespace {

std::atomic<ThreadFailureHandler> g_handler{nullptr};
thread_local bool t_guarded = false;
#ifndef _WIN32
// The process's handler before the guard's (crash::install's).
std::atomic<std::terminate_handler> g_previous{nullptr};
#endif

[[noreturn]] void onTerminate() {
  const ThreadFailureHandler handler = g_handler.load();
  if (t_guarded && handler != nullptr) {
    char detail[512];
    const char* words = threadFailureWords(std::current_exception(), detail, sizeof detail);
    handler(words, detail);
  }
#ifndef _WIN32
  // A thread that was never guarded: the handler before (the crash report).
  const std::terminate_handler previous = g_previous.load();
  if (previous != nullptr && previous != &onTerminate) {
    previous();
  }
#endif
  std::abort();
}

} // namespace

void setThreadFailureHandler(ThreadFailureHandler handler) { g_handler.store(handler); }

void guardThread() {
  if (t_guarded || g_handler.load() == nullptr) {
    return;
  }
  t_guarded = true;
#ifdef _WIN32
  // This thread's own handler (MSVC keeps one per thread).
  std::set_terminate(&onTerminate);
#else
  static std::once_flag installed;
  std::call_once(installed, [] { g_previous.store(std::set_terminate(&onTerminate)); });
#endif
}

bool threadGuarded() { return t_guarded; }

const char* threadFailureWords(const std::exception_ptr& error, char* detail, std::size_t size) {
  const char* const internal = "the renderer stopped on an internal error";
  if (size > 0) {
    detail[0] = '\0';
  }
  if (!error) {
    std::snprintf(detail, size, "std::terminate without an exception");
    return internal;
  }
  try {
    std::rethrow_exception(error);
  } catch (const std::bad_alloc& exception) {
    std::snprintf(detail, size, "std::bad_alloc: %s", exception.what());
    return "there was not enough memory to render";
  } catch (const std::exception& exception) {
    std::snprintf(detail, size, "an exception: %s", exception.what());
  } catch (...) {
    std::snprintf(detail, size, "an exception of an unknown type");
  }
  return internal;
}

} // namespace mitcad::render
