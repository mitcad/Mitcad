// SPDX-License-Identifier: MIT
#pragma once

// An exception that leaves one of the renderer's threads (mitcad#2686):
// Cycles' session thread has no handler of its own, so an exception that
// escapes it (std::bad_alloc when a render device's working memory cannot
// be allocated) ends the worker in std::terminate. Without a guard that is
// abort(): a crash report and the application's "the render process
// crashed". With one, the worker says why in words and ends cleanly
// (RenderWorker.cpp), and the application starts the view again on the
// CPU when the automatic choice was rendering (RenderWorkerFailure.hpp).
//
// MSVC keeps the terminate handler per thread, so the worker's own
// handler (crash::install's, on its main thread) never runs for a thread
// Cycles started; the guard is installed on the thread itself, from the
// renderer's callbacks there (CyclesRenderer's progress callback, which
// Cycles calls on the session thread before it allocates the device's
// working memory). Elsewhere the handler is the process's: the guard
// replaces it once, and threads that were never guarded still go to the
// one before (the crash report).
//
// Plain C++17, no Qt and no Cycles: the unit tests read the words.

#include <cstddef>
#include <exception>

namespace mitcad::render {

// What the process does when an exception escapes a guarded thread: told
// the words for the user ("there was not enough memory to render") and
// the exception's own text for the log. It must end the process; the
// guard calls abort() if it returns.
using ThreadFailureHandler = void (*)(const char* words, const char* detail);

// The handler for every thread guarded from now on; none (the default):
// guardThread does nothing.
void setThreadFailureHandler(ThreadFailureHandler handler);

// Guards the calling thread, once per thread; cheap after the first call.
void guardThread();

// Whether the calling thread is guarded (tests).
bool threadGuarded();

// The words for an exception that escaped a renderer's thread, and in
// `detail` (`size` bytes) its type and text for the log: std::bad_alloc
// is a lack of memory; anything else (and std::terminate without an
// exception) an internal error. The words never carry the exception's own
// text. Allocates nothing: memory may be what ran out.
const char* threadFailureWords(const std::exception_ptr& error, char* detail, std::size_t size);

// The worker's exit status after a guarded thread failed (EX_SOFTWARE).
constexpr int kThreadFailureExit = 70;

} // namespace mitcad::render
