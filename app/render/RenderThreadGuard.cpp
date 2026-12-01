// SPDX-License-Identifier: MIT
#include "render/RenderThreadGuard.hpp"

#include <atomic>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <mutex>
#include <new>

#if defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#elif defined(__APPLE__)
#include <sys/sysctl.h>
#include <sys/types.h>
#include <unistd.h>
#elif defined(__linux__)
#include <sys/sysinfo.h>
#endif

namespace mitcad::render {

namespace {

std::atomic<ThreadFailureHandler> g_handler{nullptr};
thread_local bool t_guarded = false;
// The thread's note (noteThreadStage) and its writer (setThreadNoteWriter).
thread_local char t_stage[kThreadNoteSize] = {};
thread_local ThreadNoteWriter t_writer = nullptr;
thread_local const void* t_context = nullptr;
#ifndef _WIN32
// The process's handler before the guard's (crash::install's).
std::atomic<std::terminate_handler> g_previous{nullptr};
#endif

// Appends `part` to the text in `text`, after "; " when there is text
// already; cut at `size`. Nothing for an empty part.
void appendPart(char* text, std::size_t size, const char* part) {
  if (size == 0 || part == nullptr || part[0] == '\0') {
    return;
  }
  const std::size_t used = std::strlen(text);
  if (used + 1 >= size) {
    return;
  }
  std::snprintf(text + used, size - used, "%s%s", used > 0 ? "; " : "", part);
}

unsigned long long mebibytes(std::uint64_t bytes) { return static_cast<unsigned long long>(bytes / (1024u * 1024u)); }

[[noreturn]] void onTerminate() {
  const ThreadFailureHandler handler = g_handler.load();
  if (t_guarded && handler != nullptr) {
    char detail[1024];
    const char* words = threadFailureDetail(std::current_exception(), detail, sizeof detail);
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

void noteThreadStage(const char* stage) { std::snprintf(t_stage, sizeof t_stage, "%s", stage != nullptr ? stage : ""); }

void setThreadNoteWriter(ThreadNoteWriter writer, const void* context) {
  t_writer = writer;
  t_context = context;
}

void threadNote(char* text, std::size_t size) {
  if (size == 0) {
    return;
  }
  text[0] = '\0';
  appendPart(text, size, t_stage);
  if (t_writer != nullptr) {
    char figures[kThreadNoteSize];
    figures[0] = '\0';
    t_writer(t_context, figures, sizeof figures);
    figures[sizeof figures - 1] = '\0';
    appendPart(text, size, figures);
  }
}

void hostMemoryText(char* text, std::size_t size) {
  if (size == 0) {
    return;
  }
  text[0] = '\0';
#if defined(_WIN32)
  MEMORYSTATUSEX status;
  status.dwLength = sizeof status;
  if (GlobalMemoryStatusEx(&status) != 0) {
    // The commit is what a heap allocation can still reserve (RAM and the
    // page file together): it runs out before the physical memory does.
    std::snprintf(text, size, "host memory %llu MiB free of %llu MiB, commit %llu MiB free of %llu MiB",
                  mebibytes(status.ullAvailPhys), mebibytes(status.ullTotalPhys), mebibytes(status.ullAvailPageFile),
                  mebibytes(status.ullTotalPageFile));
  }
#elif defined(__APPLE__)
  std::uint64_t total = 0;
  std::size_t length = sizeof total;
  std::uint32_t freePages = 0;
  std::size_t freeLength = sizeof freePages;
  const long page = sysconf(_SC_PAGESIZE);
  if (sysctlbyname("hw.memsize", &total, &length, nullptr, 0) == 0 &&
      sysctlbyname("vm.page_free_count", &freePages, &freeLength, nullptr, 0) == 0 && page > 0) {
    std::snprintf(text, size, "host memory %llu MiB free of %llu MiB",
                  mebibytes(static_cast<std::uint64_t>(freePages) * static_cast<std::uint64_t>(page)),
                  mebibytes(total));
  }
#elif defined(__linux__)
  struct sysinfo info;
  if (sysinfo(&info) == 0) {
    const std::uint64_t unit = info.mem_unit > 0 ? info.mem_unit : 1u;
    // Free and the kernel's buffers; the page cache is not in sysinfo.
    std::snprintf(text, size, "host memory %llu MiB free of %llu MiB, swap %llu MiB free",
                  mebibytes((static_cast<std::uint64_t>(info.freeram) + info.bufferram) * unit),
                  mebibytes(static_cast<std::uint64_t>(info.totalram) * unit),
                  mebibytes(static_cast<std::uint64_t>(info.freeswap) * unit));
  }
#endif
}

const char* threadFailureDetail(const std::exception_ptr& error, char* detail, std::size_t size) {
  const char* words = threadFailureWords(error, detail, size);
  char part[2 * kThreadNoteSize];
  threadNote(part, sizeof part);
  appendPart(detail, size, part);
  hostMemoryText(part, sizeof part);
  appendPart(detail, size, part);
  return words;
}

} // namespace mitcad::render
