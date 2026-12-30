// SPDX-License-Identifier: MIT
#pragma once

// Crash capture for error reports (mitcad#62), in the application and in
// its worker processes (the import worker, mitcad --import-worker, and the
// render worker mitcad-render). Plain C++ without Qt, so that the handlers
// do nothing a crashed process cannot do: on Linux and macOS signal
// handlers (SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGABRT) that write with
// write() and backtrace_symbols_fd(); on Windows an unhandled exception
// filter that walks the stack from the fault (StackWalk64, on a thread of
// its own) and a SIGABRT handler with CaptureStackBackTrace, both naming
// the frames' functions from the PDB file next to the executable where
// there is one (dbghelp's SymFromAddr; without it the executable's frames
// keep their offset in it, never the name of a nearby exported function).
// An uncaught C++ exception (std::terminate; on Windows the unhandled
// exception 0xE06D7363, CXX_EXCEPTION, which is read before anything
// unwinds) and a Rust panic (noteMessage, before the abort that follows
// it) leave their message in the report: an exception's type and its
// what() (mitcad#773).
//
// Windows ends some processes without calling any handler of theirs
// (mitcad#7060). What is left then:
// - A fail-fast exit (__fastfail: a /GS failure, Rust's abort; signal
//   FAST_FAIL) and a heap that finds itself corrupt (HEAP_CORRUPTION): the
//   crash module mitcad-crash.dll writes the report and the dump from
//   Windows Error Reporting's process (CrashModule.cpp, CrashMemory.hpp).
//   It needs Windows 10 2004 and error reporting not switched off.
// - A fault while the crashed thread holds the heap's lock, as inside the
//   heap's own code on a damaged block: no other thread can write then, so
//   the exception goes to the crash module too (mitcad#7667).
// - An invalid argument in a call of the C runtime (INVALID_CRT_PARAMETER)
//   and a pure virtual call (FATAL_APP_EXIT), which would end in a
//   fail-fast exit: the runtime's own handlers report them from here first.
// - A process ended from outside (TerminateProcess, the task manager):
//   nothing; the next start's log says what Windows knows
//   (framework/EndRecord.hpp).
//
// A report is a text file `crash-<time>-<pid>.crash` in the crash folder
// (setDirectory; a worker takes it from MITCAD_CRASH_DIR, which the
// application sets for its children): a header of `key: value` lines, the
// stack (`stack:`), the recent actions (`actions:`). The application reads
// it with report::parseCrashReport (ReportText.hpp) and offers it on its
// next start, or at once for a worker of its own (ReportCenter).
//
// On Linux and macOS a signal another process sent (a hang ended with
// SIGABRT from outside) leaves the line `sent-by: another process`, so that
// it is not read as MitCad's own abort (mitcad#6836); its address is 0x0.
// On macOS only a sent SIGABRT is told apart: the other signals come there
// as a fault does.
//
// The process still crashes as it would have: the handler writes the
// report, puts the default action back and raises the signal again.
//
// OCCT's own handlers (geometry::catch_occt_crashes) come later and keep
// what is crashes inside OCCT's operations; the rest comes here.

#include <cstddef>

namespace mitcad::crash {

// Installs the handlers for this process: `process` names it in the report
// ("app", "import-worker", "render-worker"), `version` is Mitcad's. The
// folder comes from MITCAD_CRASH_DIR when set; the parent process's id
// from MITCAD_CRASH_PARENT (a worker's application).
void install(const char* process, const char* version);

// The folder reports go to (UTF-8); empty: none are written (the crash is
// only noted on standard error).
void setDirectory(const char* directory);

// Windows: the folder minidumps go to (UTF-8), crash-<time>-<pid>.dmp
// beside the session logs (framework/SessionLog.hpp, mitcad#1896); empty:
// none. A worker takes it from MITCAD_CRASH_DUMP_DIR, which the
// application sets for its children. Elsewhere nothing: the text report
// holds the stack, and the system keeps its own crash reports (macOS's
// DiagnosticReports, Linux's core dumps where they are set up).
void setDumpDirectory(const char* directory);

// A recent action for the report: a command's or a menu entry's id, never
// design content. The last 32 are kept.
void noteAction(const char* action);

// A message for the report of a crash that follows: a Rust panic's, an
// uncaught exception's. Several are joined.
void noteMessage(const char* message, std::size_t length);

// The display platform this run draws on (Linux: the start-up's "Display
// platform:" text, e.g. "wayland (a Wayland session: ...)"), written as the
// report's "display:" line, so that the report of a crash in the window
// system says where it ran (mitcad#4344). Not set: no line.
void setDisplay(const char* display);

// The web browser component's state as Help › Send Feedback's diagnostics
// read it (browserdiag, mitcad#5139: CEF's version, how WebGL is drawn, the
// GPU's and the pages' last errors), on one line, written as the report's
// "browser:" line, so that a crash inside the browser's runtime says what
// the browser was doing. Set again whenever the state changes; empty: no line.
void setBrowser(const char* state);

// For tests (MITCAD_TEST_CRASH, ReportCenter.hpp): whether the variable
// names `where` ("app", "app-exception", "model-worker", "import-worker",
// "render-worker").
bool testCrashRequested(const char* where);

// For tests: crashes as an access violation would.
[[noreturn]] void crashNow();

// For tests: throws a std::range_error that nothing catches, as an OCCT
// failure escaping a Qt slot did (mitcad#773).
[[noreturn]] void throwNow();

// For tests, on Windows (mitcad#7060): the end MITCAD_TEST_CRASH asks of
// `where` ("app", "import-worker", "render-worker") as `<where>-<end>`:
// "fast-fail", "heap-corruption", "invalid-parameter", "pure-call",
// "stack-overflow", "abort" or "heap-fault"; nullptr for none, and
// elsewhere.
const char* testEndRequested(const char* where);

// For tests: ends the process so, really: by the call or the damage the end
// is named after.
[[noreturn]] void endNow(const char* end);

} // namespace mitcad::crash
