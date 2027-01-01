// SPDX-License-Identifier: MIT
#include "mitcad/geometry/guard.hpp"

#include <atomic>
#include <chrono>
#include <csignal>
#include <cstdlib>
#include <mutex>
#include <new>
#include <string>
#include <thread>
#ifndef _WIN32
#include <csetjmp>
#include <cstring>
#include <exception>
#include <optional>

#include <cxxabi.h>
#include <setjmp.h>
#include <signal.h>
#endif

#include <NCollection_Array1.hxx>
#include <OSD.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>

#include "mitcad/geometry/cancel.hpp"
#include "util.hpp"

#ifdef _WIN32
#include <exception>
#include <malloc.h>
#include <windows.h>
#endif

namespace mitcad::geometry {

namespace {

// The steps open on a thread that may take their failures out of the process's
// count (detail::ApartFromCount), one inside the other: `depth` of them, linked
// while there is one. The thread's own and not the steps', which a crash leaves
// behind on the stack.
struct ThreadSteps {
  int depth = 0;
  const CancelSource* source = nullptr; // what stops the thread, as the outermost began
  bool given_up = false;
  ThreadSteps* previous = nullptr;
  ThreadSteps* next = nullptr;
};
thread_local ThreadSteps t_apart;

// The process's count of failed allocations without those of steps that stand
// without them: `forgotten` were theirs, `uncounted` the std::bad_alloc that
// only a thread's count has (count_uncounted). While such a step runs, on any
// thread, the count stays at `settled`, its value before it: a memory guard,
// which looks from a thread of its own, never sees a failure that is about to
// be forgotten, and sees one of other work once the step is done.
// A step that was asked to stop holds the count no longer (W-1035): a kernel
// call given up by a cancel or the time limit goes on in its join, perhaps for
// good, while the next commands run. Its result is dropped, and its failures
// stay in the count once it was seen so, as a count that fell again would hide
// a later failure.
struct ProcessCount {
  std::mutex mutex;
  ThreadSteps* first = nullptr;
  std::size_t settled = 0;
  std::size_t forgotten = 0;
  std::size_t uncounted = 0;

  std::size_t now() const noexcept { return Standard_OutOfMemory::NbRaised() + uncounted - forgotten; }

  // Whether a step holds the count; notes those given up.
  bool held() noexcept {
    bool any = false;
    for (ThreadSteps* steps = first; steps != nullptr; steps = steps->next) {
      steps->given_up = steps->given_up || (steps->source != nullptr && steps->source->cancel_requested());
      any = any || !steps->given_up;
    }
    return any;
  }
};
ProcessCount g_failed;

// Closes this thread's steps but the `keep` outermost: a crash that brings the
// thread back to a point round them runs none of their destructors, and the
// count would stay as it was for good.
void close_apart(int keep) noexcept {
  if (t_apart.depth == keep) {
    return;
  }
  const std::lock_guard<std::mutex> lock(g_failed.mutex);
  t_apart.depth = keep;
  if (keep == 0) {
    (t_apart.previous != nullptr ? t_apart.previous->next : g_failed.first) = t_apart.next;
    if (t_apart.next != nullptr) {
      t_apart.next->previous = t_apart.previous;
    }
    t_apart = ThreadSteps{};
  }
}

} // namespace

#ifdef _WIN32
namespace {

// The signals OSD::SetSignal sets the C runtime's handlers of (for the
// calling thread). The runtime calls them from the exception filter of the
// threads it starts.
constexpr int kOcctSignals[] = {SIGSEGV, SIGILL, SIGFPE};
constexpr int kSignalCount = static_cast<int>(sizeof kOcctSignals / sizeof kOcctSignals[0]);
using SignalHandler = void (*)(int, int); // SIGFPE's with its subcode
SignalHandler g_occtSignal[kSignalCount];
// The unhandled exception filters: the one before OCCT's (the
// application's crash report, or the C runtime's) and OCCT's.
LPTOP_LEVEL_EXCEPTION_FILTER g_before = nullptr;
LPTOP_LEVEL_EXCEPTION_FILTER g_occt = nullptr;
// The operations running (run() in util.hpp): on this thread, in the
// process.
thread_local int t_operations = 0;
std::atomic<int> g_operations{0};
// This thread has OCCT's handlers (catch_occt_crashes).
thread_local bool t_installed = false;

void recover_or_terminate();

// The point an operation's thread comes back to from a crash whose
// exception cannot unwind to the operation (detail::call_recoverable,
// mitcad#1429): the thread's innermost while it lives, with this file's
// terminate handler.
struct Recovery;
thread_local Recovery* t_recovery = nullptr;

struct Recovery {
  CONTEXT context{};
  Recovery* outer;
  const int apart = t_apart.depth; // the steps open round it
  std::terminate_handler before;
  // OCCT's handler turned a crash on this thread into an exception since
  // this point was set: its message, and whether it was a stack overflow.
  bool converted = false;
  bool stack_overflow = false;
  std::string message;
  volatile bool resumed = false;

  Recovery() : outer(t_recovery), before(std::set_terminate(recover_or_terminate)) { t_recovery = this; }
  ~Recovery() {
    t_recovery = outer;
    std::set_terminate(before);
  }
  Recovery(const Recovery&) = delete;
  Recovery& operator=(const Recovery&) = delete;
};

// The thread's terminate handler while an operation runs (MSVC keeps one
// per thread). An exception OCCT's handler threw for a crash ends here when
// it cannot be unwound to the operation (a crash in a destructor): the
// thread goes back to the operation's point, the frames between left as
// they are (their objects leak, as on Linux and macOS). Any other
// termination goes to the handler that was there before the operations.
void recover_or_terminate() {
  Recovery* recovery = t_recovery;
  if (recovery != nullptr && recovery->converted) {
    recovery->converted = false;
    recovery->resumed = true;
    close_apart(recovery->apart); // (before the frames go, a source of theirs with them)
    RtlRestoreContext(&recovery->context, nullptr);
  }
  std::terminate_handler before = nullptr;
  for (const Recovery* r = recovery; r != nullptr; r = r->outer) {
    before = r->before;
  }
  if (before != nullptr && before != recover_or_terminate) {
    before();
  }
  std::abort();
}

// Notes on this thread's innermost recovery point that OCCT's handler is
// turning a crash into an exception (its message).
void note_conversion(const char* message, bool stack_overflow) {
  if (Recovery* recovery = t_recovery) {
    recovery->converted = true;
    recovery->stack_overflow = stack_overflow;
    recovery->message = message;
  }
}

} // namespace

namespace detail {

OperationScope::OperationScope() {
  ++t_operations;
  ++g_operations;
}

OperationScope::~OperationScope() {
  --t_operations;
  --g_operations;
}

void dispatch_occt_signal(int number, int code);

// OCCT's handlers turn a fault into an exception, thrown from the handler,
// that an operation catches as its failure: on a thread running one, and
// on OCCT's own threads (OSD_ThreadPool, which never install the handlers)
// while one runs. Any other fault goes to the handler that was there
// before OCCT's: an exception that nothing would catch ends the process
// without it (Windows does not filter an exception thrown from the
// unhandled exception filter again), and the crash report's stack starts
// at the fault (mitcad#76).
bool occt_converts() { return t_operations > 0 || (!t_installed && g_operations.load() > 0); }

LONG WINAPI dispatch_occt_exception(EXCEPTION_POINTERS* info) {
  if (g_occt != nullptr && occt_converts()) {
    try {
      g_occt(info); // throws for the faults it turns into exceptions
    } catch (const Standard_Failure& failure) {
      note_conversion(failure.what(), info->ExceptionRecord->ExceptionCode == EXCEPTION_STACK_OVERFLOW);
      throw;
    }
  }
  return g_before != nullptr ? g_before(info) : EXCEPTION_CONTINUE_SEARCH;
}

// Puts the dispatch's signal handler back after OCCT's has run (it puts
// itself back), also when it throws.
class SignalBack {
public:
  explicit SignalBack(int number) : m_number(number) {}
  ~SignalBack() { std::signal(m_number, reinterpret_cast<void (*)(int)>(dispatch_occt_signal)); }
  SignalBack(const SignalBack&) = delete;
  SignalBack& operator=(const SignalBack&) = delete;

private:
  int m_number;
};

// The C runtime's signal for a fault on a thread it started; it has put
// the default handler back for it. Outside an operation the fault comes
// again when this returns (the instruction runs again), with no handler:
// the unhandled exception filter, the crash report, gets it.
void dispatch_occt_signal(int number, int code) {
  if (!occt_converts()) {
    return;
  }
  for (int i = 0; i < kSignalCount; ++i) {
    if (kOcctSignals[i] == number && g_occtSignal[i] != nullptr) {
      const SignalBack back(number);
      try {
        g_occtSignal[i](number, code);
      } catch (const Standard_Failure& failure) {
        note_conversion(failure.what(), false);
        throw;
      }
    }
  }
}

void call_recoverable(void (*call)(void*), void* work) {
  Recovery recovery;
  // Comes back here a second time from recover_or_terminate, with the
  // registers as they are now: only `recovery` (volatile `resumed`) is read
  // after it.
  RtlCaptureContext(&recovery.context);
  if (recovery.resumed) {
    if (recovery.stack_overflow) {
      _resetstkoflw();
    }
    throw Standard_Failure(recovery.message.c_str());
  }
  call(work);
}

} // namespace detail
#else
namespace detail {

OperationScope::OperationScope() = default;
OperationScope::~OperationScope() = default;

} // namespace detail
#endif

#ifndef _WIN32
namespace {

// The signals OSD::SetSignal takes over (SIGINT goes back to its default).
constexpr int kOcctSignals[] = {SIGFPE, SIGHUP, SIGQUIT, SIGILL, SIGBUS, SIGSYS, SIGSEGV};
constexpr int kSignalCount = static_cast<int>(sizeof kOcctSignals / sizeof kOcctSignals[0]);
// Per signal: the handler before OCCT's (the application's crash report,
// or the default) and OCCT's.
struct sigaction g_before[kSignalCount];
struct sigaction g_occt[kSignalCount];
// SIGABRT's handler before this file's (the application's crash report, or
// the default), and the terminate handler before this file's.
struct sigaction g_abort_before;
std::terminate_handler g_terminate_before = nullptr;

// The point an operation's thread comes back to from a crash that OCCT's
// handler was turning into an exception when the process would have ended
// instead (detail::call_recoverable, mitcad#4095): the thread's innermost
// while it lives.
struct Recovery;
thread_local Recovery* t_recovery = nullptr;

struct Recovery {
  sigjmp_buf jump{};
  Recovery* outer;
  const int apart = t_apart.depth; // the steps open round it
  // An error handler of OCCT's (OCC_CATCH_SIGNALS) set where the operation's
  // work starts: OCCT's handler jumps to the nearest one, this one where the
  // work has none of its own, and the handlers of the frames left behind by
  // a return here are the ones above it.
  std::optional<Standard_ErrorHandler> mark;
  // OCCT's handler turned a crash on this thread into an exception since
  // this point was set, and its message (set in a signal handler: no
  // allocation).
  volatile sig_atomic_t converted = 0;
  char message[96] = "";

  Recovery() : outer(t_recovery) { t_recovery = this; }
  ~Recovery() {
    mark.reset();
    t_recovery = outer;
  }
  Recovery(const Recovery&) = delete;
  Recovery& operator=(const Recovery&) = delete;
};

// What OCCT's handler says of the signal (OSD_signal.cxx).
const char* signal_message(int number) {
  switch (number) {
  case SIGSEGV:
    return "SIGSEGV 'segmentation violation' detected.";
  case SIGBUS:
    return "SIGBUS 'bus error' detected.";
  case SIGFPE:
    return "SIGFPE Arithmetic exception detected";
  case SIGILL:
    return "SIGILL 'illegal instruction' detected.";
  case SIGSYS:
    return "SIGSYS 'bad argument to system call' detected.";
  default:
    return "a signal was detected.";
  }
}

} // namespace

// Named (not in an anonymous namespace), so that crash reports' stacks
// show them and leave them out of a crash's duplicate key (mitcad#62): the
// names of the handlers start with dispatch_occt_signal, which the
// reports' machinery frames name (app/report/ReportText.cpp).
namespace detail {

// Goes back to the thread's innermost recovery point when OCCT's handler
// turned a crash into an exception there; returns otherwise. The handlers
// of OCCT's in the frames left behind are unlinked first, while their
// frames are as they were (this runs deeper in the stack than all of
// them). The jump puts back the signal mask the point saved: a signal
// handler blocks its signal, and macOS's abort() blocks every other one.
void recover_converted_crash() {
  Recovery* recovery = t_recovery;
  if (recovery == nullptr || recovery->converted == 0 || !recovery->mark) {
    return;
  }
  recovery->converted = 0;
  recovery->mark.reset();
  close_apart(recovery->apart); // (before the frames go, a source of theirs with them)
  siglongjmp(recovery->jump, 1);
}

// The process's terminate handler: an exception OCCT's handler made of a
// crash that cannot be unwound to the operation (a frame between that is
// noexcept, a destructor) ends here. The thread goes back to the
// operation's recovery point, the frames between left as they are (their
// objects leak, as with OCCT's own jump). Any other termination goes to
// the handler that was there before (the application's crash report).
void dispatch_occt_signal_terminate() {
  if (t_recovery != nullptr && t_recovery->converted != 0) {
    // The runtime took the exception as caught before it called this:
    // given up here, it is freed.
    if (std::current_exception()) {
      abi::__cxa_end_catch();
    }
    recover_converted_crash();
  }
  if (g_terminate_before != nullptr) {
    g_terminate_before();
  }
  std::abort();
}

// Notes on this thread's innermost recovery point that OCCT's handler is
// turning a crash into an exception.
void note_conversion(int number) {
  if (Recovery* recovery = t_recovery) {
    std::strncpy(recovery->message, signal_message(number), sizeof recovery->message - 1);
    recovery->message[sizeof recovery->message - 1] = '\0';
    recovery->converted = 1;
  }
}

void call_recoverable(void (*call)(void*), void* work) {
  Recovery recovery;
  // Comes back here a second time from recover_converted_crash: only
  // `recovery`, which the thread's pointer names, is read after it. The
  // signal mask is saved with the point.
  if (sigsetjmp(recovery.jump, 1) != 0) {
    throw Standard_Failure(recovery.message);
  }
  recovery.mark.emplace();
  if (setjmp(recovery.mark->Label()) != 0) {
    // OCCT's handler jumped here (no handler of OCCT's own was nearer):
    // its exception, as OCC_CATCH_SIGNALS throws it.
    close_apart(recovery.apart);
    recovery.mark->Raise();
  }
  call(work);
}

void call_signal_handler(const struct sigaction& action, int number, siginfo_t* info, void* context) {
  if ((action.sa_flags & SA_SIGINFO) != 0) {
    action.sa_sigaction(number, info, context);
  } else if (action.sa_handler == SIG_IGN) {
    return;
  } else if (action.sa_handler == SIG_DFL) {
    // What the signal does without a handler: blocked while this runs, it
    // comes again when it returns (a fault also by running the instruction
    // again).
    std::signal(number, SIG_DFL);
    std::raise(number);
  } else {
    action.sa_handler(number);
  }
}

// OCCT's handlers turn a crash into an exception only where an operation
// can catch it (OCC_CATCH_SIGNALS); elsewhere they would print "no catch
// was found" and exit. Such a crash goes to the handler that was there
// before OCCT's instead: the application's crash report, or the default.
void dispatch_occt_signal(int number, siginfo_t* info, void* context) {
  for (int i = 0; i < kSignalCount; ++i) {
    if (kOcctSignals[i] == number) {
      if (Standard_ErrorHandler::IsInTryBlock()) {
        note_conversion(number);
        call_signal_handler(g_occt[i], number, info, context);
      } else {
        call_signal_handler(g_before[i], number, info, context);
      }
      return;
    }
  }
}

// SIGABRT, whose handler was the crash report's: the process ending while
// OCCT's handler was turning a crash in an operation into an exception
// (the C++ runtime's terminate, a check of the C library failing on the
// jump) goes back to the operation's recovery point instead (mitcad#4095).
// Any other abort goes to the handler that was there before.
void dispatch_occt_signal_abort(int number, siginfo_t* info, void* context) {
  recover_converted_crash();
  call_signal_handler(g_abort_before, number, info, context);
}

} // namespace detail
#endif

void catch_occt_crashes() {
#ifdef _WIN32
  // The structured exception translator and the C runtime's signal
  // handlers are per thread; OCCT's unhandled exception filter takes over
  // the process's at each call.
  static std::once_flag once;
  std::call_once(once, [] {
    g_before = SetUnhandledExceptionFilter(nullptr);
    SetUnhandledExceptionFilter(g_before);
  });
  if (!t_installed) {
    OSD::SetSignal(false);
    const LPTOP_LEVEL_EXCEPTION_FILTER occt = SetUnhandledExceptionFilter(detail::dispatch_occt_exception);
    if (occt != detail::dispatch_occt_exception) {
      g_occt = occt;
    }
    for (int i = 0; i < kSignalCount; ++i) {
      const auto previous = reinterpret_cast<SignalHandler>(
          std::signal(kOcctSignals[i], reinterpret_cast<void (*)(int)>(detail::dispatch_occt_signal)));
      if (previous != detail::dispatch_occt_signal && previous != reinterpret_cast<SignalHandler>(SIG_DFL) &&
          previous != reinterpret_cast<SignalHandler>(SIG_ERR)) {
        g_occtSignal[i] = previous;
      }
    }
    t_installed = true;
  }
#else
  static std::once_flag once;
  std::call_once(once, [] {
    for (int i = 0; i < kSignalCount; ++i) {
      sigaction(kOcctSignals[i], nullptr, &g_before[i]);
    }
    OSD::SetSignal(false);
    // OCCT's handler of Ctrl+C only arms a flag that nothing here reads
    // (OSD::ControlBreak): Ctrl+C ends the program as before.
    std::signal(SIGINT, SIG_DFL);
    for (int i = 0; i < kSignalCount; ++i) {
      sigaction(kOcctSignals[i], nullptr, &g_occt[i]);
      struct sigaction action = g_occt[i];
      action.sa_flags |= SA_SIGINFO;
      action.sa_sigaction = detail::dispatch_occt_signal;
      sigaction(kOcctSignals[i], &action, nullptr);
    }
    // The ways the process ends when a crash's exception cannot reach the
    // operation (mitcad#4095): with the flags of the handler before (the
    // crash report's own stack).
    sigaction(SIGABRT, nullptr, &g_abort_before);
    struct sigaction abort_action = g_abort_before;
    abort_action.sa_flags |= SA_SIGINFO;
    abort_action.sa_sigaction = detail::dispatch_occt_signal_abort;
    sigaction(SIGABRT, &abort_action, nullptr);
    g_terminate_before = std::set_terminate(detail::dispatch_occt_signal_terminate);
  });
#endif
}

void run_operation(const char* operation, const std::function<void()>& work) { detail::run(operation, work); }

std::size_t failed_allocations() {
  const std::lock_guard<std::mutex> lock(g_failed.mutex);
  return g_failed.held() ? g_failed.settled : g_failed.now();
}

std::size_t failed_allocations_so_far() {
  const std::lock_guard<std::mutex> lock(g_failed.mutex);
  return g_failed.now();
}

std::size_t failed_allocations_in_thread() { return Standard_OutOfMemory::NbRaisedInThread(); }

namespace detail {
namespace {

// The operation an environment variable names; empty without it.
std::string named_operation(const char* variable) {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, variable) != 0 || value == nullptr) {
    return {};
  }
  std::string operation(value);
  std::free(value);
  return operation;
#else
  const char* value = std::getenv(variable);
  return value != nullptr ? value : "";
#endif
}

} // namespace

void fail_allocation_if_asked(const char* operation) {
  // Read at each call: a test asks for it around one import.
  if (named_operation("MITCAD_TEST_OCCT_OUT_OF_MEMORY") == operation) {
    throw std::bad_alloc();
  }
}

void fail_occt_allocation_if_asked(const char* operation) {
  if (named_operation("MITCAD_TEST_OCCT_ALLOCATION_FAILS") != operation) {
    return;
  }
  // An array larger than any address space, which OCCT's collections
  // allocate as the checker's polygon of a wire (CSLib_Class2d) does: the
  // allocation fails inside OCCT as one under a memory limit does. The
  // failure is caught here as the checker and the healing catch theirs and
  // go on: only the count of failed allocations tells.
  struct Megabyte {
    double values[1 << 17];
  };
  try {
    NCollection_Array1<Megabyte> huge;
    huge.Resize(1, 1 << 30, false);
    huge.ChangeFirst().values[0] = 1.0;
  } catch (const Standard_Failure&) {
  }
  // An operation goes on for a while after its allocation failed (a
  // healing of minutes): the import's memory guard, which polls the count
  // on its own thread, sees it before the operation reports the failure,
  // as it did on a loaded machine.
  std::this_thread::sleep_for(std::chrono::milliseconds(300));
}

bool refusal_asked(const char* operation) {
  return named_operation("MITCAD_TEST_OCCT_REFUSES") == operation;
}

void throw_if_allocation_failed(std::size_t before) {
  if (failed_allocations_in_thread() != before) {
    throw std::bad_alloc();
  }
}

ApartFromCount::ApartFromCount() noexcept {
  const std::lock_guard<std::mutex> lock(g_failed.mutex);
  if (t_apart.depth++ > 0) {
    return;
  }
  if (!g_failed.held()) {
    g_failed.settled = g_failed.now();
  }
  t_apart.source = cancel_source();
  t_apart.next = g_failed.first;
  if (t_apart.next != nullptr) {
    t_apart.next->previous = &t_apart;
  }
  g_failed.first = &t_apart;
}

ApartFromCount::~ApartFromCount() { close_apart(t_apart.depth - 1); }

void ApartFromCount::forget(std::size_t before) noexcept {
  const std::size_t own = failed_allocations_in_thread() - before;
  // (The count is unsigned: what is added wraps it back to `before`.)
  Standard_OutOfMemory::AddRaisedInThread(std::size_t{0} - own);
  const std::lock_guard<std::mutex> lock(g_failed.mutex);
  // (Those of a step seen as given up may have been seen in the count.)
  if (!t_apart.given_up) {
    g_failed.forgotten += own;
  }
}

void FailedAllocationTold::count_uncounted() noexcept {
  if (failed_allocations_in_thread() == m_before) {
    Standard_OutOfMemory::AddRaisedInThread(1);
    ++m_before;
    // (In the process's count too: a step that forgets its failures takes
    // this one out of both.)
    const std::lock_guard<std::mutex> lock(g_failed.mutex);
    ++g_failed.uncounted;
  }
}

FailedAllocationTold::~FailedAllocationTold() {
  if (failed_allocations_in_thread() != m_before) {
    note_failed_allocation();
  }
}

void crash_if_asked(const char* operation) {
  static const std::string asked = named_operation("MITCAD_TEST_OCCT_CRASH");
  if (asked.empty() || asked != operation) {
    return;
  }
#ifdef _WIN32
  // An access violation, which reaches OCCT's handlers as a real one does
  // (here through the C runtime's SIGSEGV: this code is not built with
  // /EHa, so the structured exception translator is not called).
  volatile int* volatile nowhere = nullptr;
  *nowhere = 0;
#else
  // What a segmentation fault sends: OCCT's handler makes it an exception.
  std::raise(SIGSEGV);
#endif
}

} // namespace detail
} // namespace mitcad::geometry
