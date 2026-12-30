// SPDX-License-Identifier: MIT
#include "CrashHandler.hpp"

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <dbghelp.h> // after windows.h
#include <intrin.h>
#include <werapi.h>

#include "CrashMemory.hpp"
#include "FailFastReport.hpp"
#else
#include <fcntl.h>
#include <signal.h>
#include <sys/utsname.h>
#include <unistd.h>
#ifdef __linux__
#include <sys/prctl.h>
#endif
#if __has_include(<execinfo.h>)
#include <execinfo.h>
#define MITCAD_HAS_BACKTRACE 1
#endif
#endif

#include <atomic>
#include <csignal>
#include <cstdio>
#include <cstdlib>
#include <cstdint>
#include <cstring>
#include <ctime>
#include <exception>
#include <stdexcept>
#include <string>
#include <typeinfo>

#if __has_include(<cxxabi.h>)
#include <cxxabi.h>
#define MITCAD_HAS_CXXABI 1
#endif

namespace mitcad::crash {
namespace {

// Everything the handlers write is prepared here beforehand: they only
// copy bytes out.
constexpr std::size_t kTextSize = 2048;
constexpr std::size_t kPathSize = 4096;
constexpr int kActions = 32;
constexpr std::size_t kActionSize = 120;
constexpr std::size_t kMessageSize = 2048;
constexpr int kFrames = 64;

char g_header[kTextSize];  // the report's first lines (process, version, ...)
char g_process[64];        // "app", "import-worker", ...
char g_directory[kPathSize];
#ifdef _WIN32
wchar_t g_directoryWide[kPathSize];
wchar_t g_dumpDirectoryWide[kPathSize]; // where minidumps go (mitcad#1896)
wchar_t g_symbolPath[kPathSize]; // the executable's folder, where its PDB file is
#endif
char g_actions[kActions][kActionSize];
std::atomic<unsigned> g_actionCount{0};
char g_message[kMessageSize];
char g_display[kTextSize / 4]; // the run's display platform (setDisplay); empty: no line
char g_browser[kTextSize];     // the web browser component's state (setBrowser); empty: no line
std::atomic<int> g_entered{0}; // a report is being written (once per process)
#ifdef _WIN32
// Written whole: the crash module writes what is missing (mitcad#7060).
std::atomic<int> g_reportWritten{0};
std::atomic<int> g_dumpWritten{0};
static_assert(sizeof(std::atomic<int>) == sizeof(std::uint32_t) &&
                  sizeof(std::atomic<unsigned>) == sizeof(std::uint32_t),
              "the crash module reads them as 32 bits");
// What the crash module reads of this process (CrashMemory.hpp).
CrashMemory g_memory{};
bool g_moduleRegistered = false; // Windows knows the crash module for this process
#endif

// Bounded string copy that always terminates.
void copy(char* target, std::size_t size, const char* source) {
  std::size_t i = 0;
  for (; source != nullptr && source[i] != '\0' && i + 1 < size; ++i) {
    target[i] = source[i];
  }
  target[i] = '\0';
}

void append(char* target, std::size_t size, const char* source) {
  const std::size_t used = std::strlen(target);
  if (used + 1 < size) {
    copy(target + used, size - used, source);
  }
}

// The decimal or hexadecimal digits of a number, into `buffer`.
const char* number(unsigned long long value, char (&buffer)[32], unsigned base = 10) {
  char* end = buffer + sizeof buffer - 1;
  *end = '\0';
  char* p = end;
  do {
    const unsigned digit = static_cast<unsigned>(value % base);
    *--p = static_cast<char>(digit < 10 ? '0' + digit : 'a' + digit - 10);
    value /= base;
  } while (value != 0 && p > buffer);
  return p;
}

std::string environment(const char* name) {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, name) != 0 || value == nullptr) {
    return {};
  }
  std::string text(value);
  std::free(value);
  return text;
#else
  const char* value = std::getenv(name);
  return value != nullptr ? value : "";
#endif
}

void prepareHeader(const char* version) {
  char digits[32];
  g_header[0] = '\0';
  append(g_header, sizeof g_header, "MitCad crash report 1\nprocess: ");
  append(g_header, sizeof g_header, g_process);
  append(g_header, sizeof g_header, "\nversion: ");
  append(g_header, sizeof g_header, version);
  append(g_header, sizeof g_header, "\nplatform: ");
#ifdef _WIN32
  SYSTEM_INFO system;
  GetNativeSystemInfo(&system);
  append(g_header, sizeof g_header,
         system.wProcessorArchitecture == PROCESSOR_ARCHITECTURE_ARM64   ? "Windows arm64"
         : system.wProcessorArchitecture == PROCESSOR_ARCHITECTURE_AMD64 ? "Windows x86_64"
                                                                         : "Windows");
  append(g_header, sizeof g_header, "\npid: ");
  append(g_header, sizeof g_header, number(GetCurrentProcessId(), digits));
#else
  struct utsname name;
  if (uname(&name) == 0) {
    append(g_header, sizeof g_header, name.sysname);
    append(g_header, sizeof g_header, " ");
    append(g_header, sizeof g_header, name.release);
    append(g_header, sizeof g_header, " ");
    append(g_header, sizeof g_header, name.machine);
  }
  append(g_header, sizeof g_header, "\npid: ");
  append(g_header, sizeof g_header, number(static_cast<unsigned long long>(getpid()), digits));
#endif
  append(g_header, sizeof g_header, "\nparent: ");
  const std::string parent = environment("MITCAD_CRASH_PARENT");
  append(g_header, sizeof g_header, parent.empty() ? "0" : parent.c_str());
  append(g_header, sizeof g_header, "\n");
}

// ---------------------------------------------------------------------------
// Writing the report: plain file calls only.

#ifdef _WIN32
using File = HANDLE;
const File kNoFile = INVALID_HANDLE_VALUE;

void put(File file, const char* text, std::size_t length) {
  DWORD written = 0;
  if (file != kNoFile) {
    WriteFile(file, text, static_cast<DWORD>(length), &written, nullptr);
  }
  HANDLE error = GetStdHandle(STD_ERROR_HANDLE);
  if (file == kNoFile && error != nullptr && error != INVALID_HANDLE_VALUE) {
    WriteFile(error, text, static_cast<DWORD>(length), &written, nullptr);
  }
}
#else
using File = int;
const File kNoFile = -1;

void put(File file, const char* text, std::size_t length) {
  const int target = file != kNoFile ? file : STDERR_FILENO;
  while (length > 0) {
    const ssize_t written = ::write(target, text, length);
    if (written <= 0) {
      return;
    }
    text += written;
    length -= static_cast<std::size_t>(written);
  }
}
#endif

void put(File file, const char* text) { put(file, text, std::strlen(text)); }

void putLine(File file, const char* key, const char* value) {
  put(file, key);
  put(file, ": ");
  put(file, value);
  put(file, "\n");
}

void putActions(File file) {
  put(file, "actions:\n");
  const unsigned count = g_actionCount.load();
  const unsigned first = count > static_cast<unsigned>(kActions) ? count - kActions : 0;
  for (unsigned i = first; i < count; ++i) {
    put(file, g_actions[i % kActions]);
    put(file, "\n");
  }
}

// The report's file name, `<folder>/crash-<time>-<pid>.crash`, and the
// temporary name it is written under first (".part").
struct ReportName {
  char path[kPathSize + 64];
  char part[kPathSize + 72];
};

void reportName(ReportName& name, unsigned long long pid) {
  char digits[32];
  name.path[0] = '\0';
  append(name.path, sizeof name.path, "crash-");
  append(name.path, sizeof name.path, number(static_cast<unsigned long long>(std::time(nullptr)), digits));
  append(name.path, sizeof name.path, "-");
  append(name.path, sizeof name.path, number(pid, digits));
  append(name.path, sizeof name.path, ".crash");
  copy(name.part, sizeof name.part, name.path);
  append(name.part, sizeof name.part, ".part");
}

} // namespace

// The handlers have names of their own (not in an anonymous namespace), so
// that a stack names them and report::normalizedFrames can leave them out
// (on Linux the application exports mitcad's symbols for that:
// report/crash-symbols.list).
namespace detail {

#ifdef _WIN32

// The frames' functions come from the debug information (dbghelp, with the
// PDB file next to the executable; a system library's from its exports).
// Loaded at the crash, once, and never through a symbol server.
bool loadSymbols() {
  static bool loaded = false;
  static bool tried = false;
  if (!tried && g_symbolPath[0] != L'\0') {
    tried = true;
    SymSetOptions(SYMOPT_UNDNAME | SYMOPT_DEFERRED_LOADS | SYMOPT_FAIL_CRITICAL_ERRORS | SYMOPT_NO_PROMPTS |
                  SYMOPT_DISABLE_SYMSRV_AUTODETECT);
    loaded = SymInitializeW(GetCurrentProcess(), g_symbolPath, TRUE) != FALSE;
  }
  return loaded;
}

// A frame as `<module path>!<function>+0x<offset in it>`, or without its
// function as `<module path>+0x<offset in the module>`.
void putFrame(File file, void* frame) {
  char digits[32];
  HMODULE module = nullptr;
  char path[MAX_PATH] = "?";
  if (GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                         static_cast<LPCSTR>(frame), &module) != 0 &&
      module != nullptr) {
    if (GetModuleFileNameA(module, path, MAX_PATH) == 0) {
      copy(path, sizeof path, "?");
    }
  }
  const auto address = reinterpret_cast<unsigned long long>(frame);
  const auto base = reinterpret_cast<unsigned long long>(module);
  put(file, path);
  if (module != nullptr && loadSymbols()) {
    constexpr int kName = 512;
    alignas(SYMBOL_INFOW) unsigned char buffer[sizeof(SYMBOL_INFOW) + kName * sizeof(wchar_t)] = {};
    auto* symbol = reinterpret_cast<SYMBOL_INFOW*>(buffer);
    symbol->SizeOfStruct = sizeof(SYMBOL_INFOW);
    symbol->MaxNameLen = kName;
    DWORD64 displacement = 0;
    char name[kName * 3] = "";
    // The executable's functions come from its PDB file only: without one
    // dbghelp names the nearest of the few functions it exports, a wrong
    // name far from the place (mitcad#773). Its frames then keep their
    // offset in the executable, which the release's kept PDB file resolves.
    bool named = SymFromAddrW(GetCurrentProcess(), address, &displacement, symbol) != FALSE;
    if (named && module == GetModuleHandleW(nullptr)) {
      IMAGEHLP_MODULEW64 moduleInfo{};
      moduleInfo.SizeOfStruct = sizeof moduleInfo;
      named = SymGetModuleInfoW64(GetCurrentProcess(), base, &moduleInfo) != FALSE && moduleInfo.SymType == SymPdb;
    }
    if (named && WideCharToMultiByte(CP_UTF8, 0, symbol->Name, -1, name, sizeof name, nullptr, nullptr) > 1) {
      put(file, "!");
      put(file, name);
      put(file, "+0x");
      put(file, number(displacement, digits, 16));
      put(file, "\n");
      return;
    }
  }
  put(file, "+0x");
  put(file, number(module != nullptr ? address - base : address, digits, 16));
  put(file, "\n");
}

void writeReport(const char* signal, const char* address, void* const* frames, int count) {
  ReportName name;
  reportName(name, GetCurrentProcessId());
  constexpr int kWide = static_cast<int>(kPathSize + 80);
  wchar_t path[kWide] = L"";
  wchar_t part[kWide] = L"";
  File file = kNoFile;
  if (g_directoryWide[0] != L'\0') {
    wcscpy_s(part, g_directoryWide);
    wcscat_s(part, L"\\");
    wcscpy_s(path, part);
    const int used = static_cast<int>(wcslen(part));
    MultiByteToWideChar(CP_UTF8, 0, name.part, -1, part + used, kWide - used);
    MultiByteToWideChar(CP_UTF8, 0, name.path, -1, path + used, kWide - used);
    file = CreateFileW(part, GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
  }
  char digits[32];
  put(file, g_header);
  if (g_display[0] != '\0') {
    putLine(file, "display", g_display);
  }
  if (g_browser[0] != '\0') {
    putLine(file, "browser", g_browser);
  }
  putLine(file, "time", number(static_cast<unsigned long long>(std::time(nullptr)), digits));
  putLine(file, "signal", signal);
  putLine(file, "address", address);
  putLine(file, "message", g_message);
  put(file, "stack:\n");
  for (int i = 0; i < count; ++i) {
    putFrame(file, frames[i]);
  }
  putActions(file);
  put(file, "end\n");
  if (file != kNoFile) {
    CloseHandle(file);
    if (MoveFileExW(part, path, MOVEFILE_REPLACE_EXISTING) != FALSE) {
      g_reportWritten = 1;
    }
  }
}

// A minidump of the process (mitcad#1896), `<dump folder>\crash-<time>-<pid>.dmp`
// beside the session logs: the threads' stacks and the memory they point
// to, the modules, for a debugger with the release's PDB files. `pointers`
// and `thread`: the fault's, nullptr for an abort (then the aborting
// thread's stack is where it waits for this one).
void writeDump(EXCEPTION_POINTERS* pointers, DWORD thread) {
  if (g_dumpDirectoryWide[0] == L'\0') {
    return;
  }
  char digits[32];
  char name[96] = "crash-";
  append(name, sizeof name, number(static_cast<unsigned long long>(std::time(nullptr)), digits));
  append(name, sizeof name, "-");
  append(name, sizeof name, number(GetCurrentProcessId(), digits));
  append(name, sizeof name, ".dmp");
  constexpr int kWide = static_cast<int>(kPathSize + 100);
  wchar_t path[kWide] = L"";
  wcscpy_s(path, g_dumpDirectoryWide);
  wcscat_s(path, L"\\");
  const int used = static_cast<int>(wcslen(path));
  MultiByteToWideChar(CP_UTF8, 0, name, -1, path + used, kWide - used);
  const HANDLE file = CreateFileW(path, GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (file == INVALID_HANDLE_VALUE) {
    return;
  }
  MINIDUMP_EXCEPTION_INFORMATION fault{};
  fault.ThreadId = thread;
  fault.ExceptionPointers = pointers;
  fault.ClientPointers = FALSE;
  const BOOL written = MiniDumpWriteDump(GetCurrentProcess(), GetCurrentProcessId(), file, kCrashDumpType,
                                         pointers != nullptr ? &fault : nullptr, nullptr, nullptr);
  CloseHandle(file);
  if (written != FALSE) {
    g_dumpWritten = 1;
  }
}

DWORD WINAPI dumpAbort(void*) {
  writeDump(nullptr, 0);
  return 0;
}

const char* exceptionName(DWORD code) {
  const char* name = exceptionSignal(code);
  return name != nullptr ? name : "EXCEPTION";
}

// An unhandled C++ exception (mitcad#773). MSVC throws it as the SEH
// exception 0xE06D7363 with the thrown object and its throw information
// (the types a handler could catch it as, most derived first) as
// parameters; on 64-bit Windows the information's pointers are offsets
// from the image base in the fourth parameter. Nothing handled it, so the
// filter runs before any unwinding and the object is still alive. Its
// type comes from the first catchable type's decorated name
// (".?AVStandard_ConstructionError@@"), its message from what() when one of
// the types is std::exception.
struct CxxTypeDescriptor {
  const void* table;
  void* spare;
  char name[1];
};
struct CxxCatchableType {
  unsigned properties;
  int type;
  int memberOffset; // this-pointer adjustment to the type
  int virtualBase;  // -1 unless the type is a virtual base
  int virtualOffset;
  int size;
  int copy;
};
struct CxxCatchableTypes {
  int count;
  int types[1];
};
struct CxxThrowInfo {
  unsigned attributes;
  int unwind;
  int forwardCompat;
  int catchableTypes;
};

// "Standard_ConstructionError" from ".?AVStandard_ConstructionError@@",
// "std::exception" from ".?AVexception@std@@"; another form as it is.
void readableTypeName(const char* decorated, char* text, std::size_t size) {
  text[0] = '\0';
  if (std::strncmp(decorated, ".?AV", 4) != 0 && std::strncmp(decorated, ".?AU", 4) != 0) {
    copy(text, size, decorated);
    return;
  }
  const char* parts[8] = {};
  std::size_t lengths[8] = {};
  int count = 0;
  for (const char* part = decorated + 4; *part != '\0' && *part != '@' && count < 8;) {
    const char* end = std::strchr(part, '@');
    if (end == nullptr || *part == '?') { // a template or an unusual name: as it is
      copy(text, size, decorated);
      return;
    }
    parts[count] = part;
    lengths[count] = static_cast<std::size_t>(end - part);
    ++count;
    part = end + 1;
  }
  for (int i = count - 1; i >= 0; --i) {
    std::size_t used = std::strlen(text);
    for (std::size_t j = 0; j < lengths[i] && used + 1 < size; ++j) {
      text[used++] = parts[i][j];
    }
    text[used] = '\0';
    if (i > 0) {
      append(text, size, "::");
    }
  }
}

#ifdef _MSC_VER
// Reads the thrown object's type and message into `type` and `message`;
// a damaged record leaves them empty (the reads are guarded).
void describeCxxException(const EXCEPTION_RECORD& record, char* type, std::size_t typeSize, char* message,
                          std::size_t messageSize) {
  type[0] = '\0';
  message[0] = '\0';
  if (record.ExceptionCode != kCxxException || record.NumberParameters < 4) {
    return;
  }
  const ULONG_PTR magic = record.ExceptionInformation[0];
  if (magic != 0x19930520 && magic != 0x19930521 && magic != 0x19930522) {
    return;
  }
  const auto* object = reinterpret_cast<const char*>(record.ExceptionInformation[1]);
  const auto* info = reinterpret_cast<const CxxThrowInfo*>(record.ExceptionInformation[2]);
  const auto* base = reinterpret_cast<const char*>(record.ExceptionInformation[3]);
  if (object == nullptr || info == nullptr || base == nullptr) {
    return; // a rethrow (throw;) carries none
  }
  __try {
    const auto* types = reinterpret_cast<const CxxCatchableTypes*>(base + info->catchableTypes);
    for (int i = 0; i < types->count && i < 64; ++i) {
      const auto* catchable = reinterpret_cast<const CxxCatchableType*>(base + types->types[i]);
      const auto* descriptor = reinterpret_cast<const CxxTypeDescriptor*>(base + catchable->type);
      if (i == 0) {
        readableTypeName(descriptor->name, type, typeSize);
      }
      if (catchable->virtualBase < 0 && std::strcmp(descriptor->name, ".?AVexception@std@@") == 0) {
        const auto* standard = reinterpret_cast<const std::exception*>(object + catchable->memberOffset);
        copy(message, messageSize, standard->what());
        break;
      }
    }
  } __except (EXCEPTION_EXECUTE_HANDLER) {
    // What could be read is kept.
  }
}
#else
void describeCxxException(const EXCEPTION_RECORD&, char* type, std::size_t, char* message, std::size_t) {
  type[0] = '\0';
  message[0] = '\0';
}
#endif

// "unhandled C++ exception <type>: <message>" for the report's message.
void noteCxxException(const EXCEPTION_RECORD& record) {
  char type[256];
  char message[kMessageSize];
  describeCxxException(record, type, sizeof type, message, sizeof message);
  char text[kMessageSize];
  copy(text, sizeof text, "unhandled C++ exception");
  if (type[0] != '\0') {
    append(text, sizeof text, " ");
    append(text, sizeof text, type);
  }
  if (message[0] != '\0') {
    append(text, sizeof text, ": ");
    append(text, sizeof text, message);
  }
  noteMessage(text, std::strlen(text));
}

// The crashed thread's stack from the faulting instruction on, walked from
// the exception's context, so that the handler's own frames are not in it.
int walkCrashedStack(const CONTEXT& start, HANDLE thread, void** frames, int capacity) {
  loadSymbols(); // the modules' function tables, which the walk unwinds with
  return walkStack(GetCurrentProcess(), thread, start, frames, capacity);
}

struct Crash {
  const char* signal;
  char address[40];
  const CONTEXT* context; // the crashed thread's, at the fault
  HANDLE thread;
  EXCEPTION_POINTERS* pointers; // the fault, for the minidump
  DWORD threadId;               // the crashed thread
};

DWORD WINAPI reportCrash(void* parameter) {
  const Crash& crash = *static_cast<const Crash*>(parameter);
  void* frames[kFrames];
  const int count = crash.context != nullptr ? walkCrashedStack(*crash.context, crash.thread, frames, kFrames) : 0;
  // From where it was raised on: a fault's own first frame; for a failure of
  // the C runtime (reportRuntimeFailure) this handler's frames come before.
  int first = 0;
  while (first < count && crash.pointers != nullptr && crash.pointers->ExceptionRecord != nullptr &&
         frames[first] != crash.pointers->ExceptionRecord->ExceptionAddress) {
    ++first;
  }
  if (first == count) {
    first = 0; // not in the stack: all of it
  }
  writeReport(crash.signal, crash.address, frames + first, count - first);
  writeDump(crash.pointers, crash.threadId);
  return 0;
}

// Takes the heap's lock and gives it back. A thread that starts needs the
// heap itself too, before it comes here.
DWORD WINAPI askHeap(void*) {
  const HANDLE heap = GetProcessHeap();
  if (HeapLock(heap) != FALSE) {
    HeapUnlock(heap);
  }
  return 0;
}

// Whether another thread of this process can write the report: not when the
// crashed thread holds the heap's lock, as after a fault inside the heap's
// own code on a damaged block (mitcad#7667). The lock is not given back, so
// the reporting thread would wait for it until its time is up.
bool canReportHere() {
  const HANDLE asking = CreateThread(nullptr, 64 * 1024, askHeap, nullptr, 0, nullptr);
  if (asking == nullptr) {
    return true; // not known
  }
  const bool answered = WaitForSingleObject(asking, 3000) == WAIT_OBJECT_0;
  CloseHandle(asking);
  return answered;
}

// Ends the process and leaves its report and minidump to the crash module,
// which needs nothing of this process but its memory: RaiseFailFastException
// gives the exception as it is to Windows Error Reporting, past every
// handler. Comes back only without the module.
void leaveToModule(EXCEPTION_POINTERS* info) {
  if (g_moduleRegistered && info != nullptr && info->ExceptionRecord != nullptr) {
    RaiseFailFastException(info->ExceptionRecord, info->ContextRecord, 0);
  }
}

LONG WINAPI onException(EXCEPTION_POINTERS* info) {
  if (g_entered.exchange(1) == 0) {
    Crash crash{};
    const EXCEPTION_RECORD* record = info != nullptr ? info->ExceptionRecord : nullptr;
    crash.signal = exceptionName(record != nullptr ? record->ExceptionCode : 0);
    if (record != nullptr && record->ExceptionCode == kCxxException) {
      noteCxxException(*record);
    }
    if (!canReportHere()) {
      leaveToModule(info);
    }
    char digits[32];
    copy(crash.address, sizeof crash.address, "0x");
    append(crash.address, sizeof crash.address,
           number(record != nullptr ? reinterpret_cast<unsigned long long>(record->ExceptionAddress) : 0ULL, digits,
                  16));
    crash.context = info != nullptr ? info->ContextRecord : nullptr;
    crash.pointers = info;
    crash.threadId = GetCurrentThreadId();
    DuplicateHandle(GetCurrentProcess(), GetCurrentThread(), GetCurrentProcess(), &crash.thread, 0, FALSE,
                    DUPLICATE_SAME_ACCESS);
    // On a thread of its own: little may be left of this one's stack (a
    // stack overflow). A report that does not finish in time is left to the
    // crash module.
    HANDLE reporter = CreateThread(nullptr, 256 * 1024, reportCrash, &crash, 0, nullptr);
    if (reporter != nullptr) {
      if (WaitForSingleObject(reporter, 60000) != WAIT_OBJECT_0 && g_reportWritten == 0) {
        leaveToModule(info);
      }
      CloseHandle(reporter);
    } else {
      reportCrash(&crash);
    }
    if (crash.thread != nullptr) {
      CloseHandle(crash.thread);
    }
    // The report is written: end the process here, with the exit code
    // Windows would give it. Searching on lets Windows unwind the crashed
    // thread's whole stack, which runs the destructors of every frame below
    // the fault (the event loop, main()'s windows, views and browser) in a
    // process that is already broken; after a graphics driver reset that
    // teardown never ended and the window hung until a restart (mitcad#2125).
    TerminateProcess(GetCurrentProcess(), record != nullptr ? record->ExceptionCode : kCxxException);
  }
  // Another fault while the first is reported (or the reporter's own):
  // Windows ends the process as it would have.
  return EXCEPTION_CONTINUE_SEARCH;
}

void onAbort(int) {
  if (g_entered.exchange(1) == 0) {
    void* frames[kFrames];
    // From the caller on: this handler's own frame left out.
    const int count = static_cast<int>(CaptureStackBackTrace(1, kFrames, frames, nullptr));
    writeReport("SIGABRT", "0x0", frames, count);
    // The minidump from a thread of its own, so that this one's stack is
    // in it as it is.
    if (HANDLE dumper = CreateThread(nullptr, 256 * 1024, dumpAbort, nullptr, 0, nullptr)) {
      WaitForSingleObject(dumper, 60000);
      CloseHandle(dumper);
    }
  }
  // abort() goes on to end the process: by a fail-fast exit, for which the
  // crash module finds the report and the dump written.
}

// A failure the C runtime would end the process for by __fastfail(reason),
// which no filter is called for (mitcad#7060): reported from here as an
// exception with `code` is. The heap and its locks are as they were, so
// this process can write it, with all that it knows.
[[noreturn]] void reportRuntimeFailure(DWORD code, unsigned reason, void* address) {
  CONTEXT context{};
  RtlCaptureContext(&context);
  EXCEPTION_RECORD record{};
  record.ExceptionCode = code;
  record.ExceptionFlags = EXCEPTION_NONCONTINUABLE;
  record.ExceptionAddress = address;
  EXCEPTION_POINTERS pointers{&record, &context};
  onException(&pointers); // ends the process, unless a report is being written
  __fastfail(reason);
}

// An invalid argument in a call of the C runtime. A release build's runtime
// gives no names; a debug build's says where.
void onInvalidParameter(const wchar_t* expression, const wchar_t* function, const wchar_t*, unsigned, uintptr_t) {
  char text[512] = "invalid parameter in a call of the C runtime";
  char part[256] = "";
  if (function != nullptr && WideCharToMultiByte(CP_UTF8, 0, function, -1, part, sizeof part, nullptr, nullptr) > 1) {
    append(text, sizeof text, ": ");
    append(text, sizeof text, part);
  }
  if (expression != nullptr &&
      WideCharToMultiByte(CP_UTF8, 0, expression, -1, part, sizeof part, nullptr, nullptr) > 1) {
    append(text, sizeof text, ": ");
    append(text, sizeof text, part);
  }
  noteMessage(text, std::strlen(text));
  reportRuntimeFailure(kInvalidParameter, 5 /* FAST_FAIL_INVALID_ARG */, _ReturnAddress());
}

void onPureCall() {
  const char text[] = "a pure virtual function was called";
  noteMessage(text, sizeof text - 1);
  reportRuntimeFailure(kFatalAppExit, 7 /* FAST_FAIL_FATAL_APP_EXIT */, _ReturnAddress());
}

// The heap found itself corrupt. Windows raises this exception where only a
// vectored handler sees it, and may hold the heap's lock: nothing may be
// written from this process. RaiseFailFastException gives the exception as
// it is to Windows Error Reporting, and so to the crash module; no handler
// comes between.
LONG CALLBACK onFirstChance(EXCEPTION_POINTERS* info) {
  if (info != nullptr && info->ExceptionRecord != nullptr && info->ExceptionRecord->ExceptionCode == kHeapCorruption) {
    RaiseFailFastException(info->ExceptionRecord, info->ContextRecord, 0);
  }
  return EXCEPTION_CONTINUE_SEARCH;
}

// The ends no handler of this process is called for go to the crash module
// beside the executable (CrashModule.cpp): entered for this user where
// Windows looks it up, which an installation for all users has done too,
// and registered for this process until it ends. A build without the module
// goes without.
void registerCrashModule() {
  constexpr std::size_t kWide = kPathSize + 32;
  static wchar_t path[kWide] = L"";
  if (g_symbolPath[0] == L'\0') {
    return;
  }
  wcscpy_s(path, g_symbolPath);
  wcscat_s(path, L"\\");
  wcscat_s(path, kCrashModule);
  if (GetFileAttributesW(path) == INVALID_FILE_ATTRIBUTES) {
    return;
  }
  g_memory.magic = kCrashMemoryMagic;
  g_memory.size = static_cast<std::uint32_t>(sizeof g_memory);
  g_memory.header = g_header;
  g_memory.headerSize = static_cast<std::uint32_t>(sizeof g_header);
  g_memory.display = g_display;
  g_memory.displaySize = static_cast<std::uint32_t>(sizeof g_display);
  g_memory.browser = g_browser;
  g_memory.browserSize = static_cast<std::uint32_t>(sizeof g_browser);
  g_memory.message = g_message;
  g_memory.messageSize = static_cast<std::uint32_t>(sizeof g_message);
  g_memory.actions = g_actions[0];
  g_memory.actionSlots = static_cast<std::uint32_t>(kActions);
  g_memory.actionSize = static_cast<std::uint32_t>(kActionSize);
  g_memory.actionCount = &g_actionCount;
  g_memory.directory = g_directoryWide;
  g_memory.dumpDirectory = g_dumpDirectoryWide;
  g_memory.directorySize = static_cast<std::uint32_t>(kPathSize);
  g_memory.reportWritten = &g_reportWritten;
  g_memory.dumpWritten = &g_dumpWritten;
  const DWORD ignored = 0; // the value's name is what counts
  RegSetKeyValueW(HKEY_CURRENT_USER, kCrashModuleKey, path, REG_DWORD, &ignored, sizeof ignored);
  g_moduleRegistered = SUCCEEDED(WerRegisterRuntimeExceptionModule(path, &g_memory));
}

#else // POSIX

const char* signalName(int number) {
  switch (number) {
  case SIGSEGV:
    return "SIGSEGV";
  case SIGBUS:
    return "SIGBUS";
  case SIGILL:
    return "SIGILL";
  case SIGFPE:
    return "SIGFPE";
  case SIGABRT:
    return "SIGABRT";
  default:
    return "signal";
  }
}

constexpr int kSignals[] = {SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGABRT};

// Whether another process sent the signal, not a fault or an abort() of
// this one (mitcad#6836: a hang ended from outside read as a crash). Only
// getpid() is called, as in a signal handler.
bool sentFromOutside(const siginfo_t* info) {
  if (info == nullptr) {
    return false;
  }
#ifdef __APPLE__
  // The kernel gives a sent signal the code 0, not SI_USER, and always its
  // sender; a fault can have the code 0 too, and then no sender.
  const bool sent = (info->si_code == 0 || info->si_code == SI_USER || info->si_code == SI_QUEUE) && info->si_pid > 0;
#else
  // raise() and abort() come as SI_TKILL. A sender outside this process's
  // container has the process id 0 here.
  const bool sent = info->si_code == SI_USER || info->si_code == SI_QUEUE;
#endif
  return sent && info->si_pid != getpid();
}

void writeReport(int signal, const void* address, bool outside) {
  ReportName name;
  reportName(name, static_cast<unsigned long long>(getpid()));
  char path[kPathSize + 80] = "";
  char part[kPathSize + 80] = "";
  File file = kNoFile;
  if (g_directory[0] != '\0') {
    copy(path, sizeof path, g_directory);
    append(path, sizeof path, "/");
    copy(part, sizeof part, path);
    append(path, sizeof path, name.path);
    append(part, sizeof part, name.part);
    file = ::open(part, O_WRONLY | O_CREAT | O_EXCL, 0600);
  }
  char digits[32];
  char at[40] = "0x";
  append(at, sizeof at, number(reinterpret_cast<unsigned long long>(address), digits, 16));
  if (file == kNoFile) {
    put(file, "MitCad crashed; no crash report written:\n");
  }
  put(file, g_header);
  if (g_display[0] != '\0') {
    putLine(file, "display", g_display);
  }
  if (g_browser[0] != '\0') {
    putLine(file, "browser", g_browser);
  }
  putLine(file, "time", number(static_cast<unsigned long long>(std::time(nullptr)), digits));
  putLine(file, "signal", signalName(signal));
  putLine(file, "address", at);
  if (outside) {
    putLine(file, "sent-by", "another process"); // which one is not written
  }
  putLine(file, "message", g_message);
  put(file, "stack:\n");
#ifdef MITCAD_HAS_BACKTRACE
  void* frames[kFrames];
  const int count = backtrace(frames, kFrames);
  backtrace_symbols_fd(frames, count, file != kNoFile ? file : STDERR_FILENO);
#endif
  putActions(file);
  put(file, "end\n");
  if (file != kNoFile) {
    ::close(file);
    ::rename(part, path);
    put(kNoFile, "MitCad crashed: ");
    put(kNoFile, signalName(signal));
    put(kNoFile, "; crash report: ");
    put(kNoFile, path);
    put(kNoFile, "\n");
  }
}

void onSignal(int number, siginfo_t* info, void*) {
  if (g_entered.exchange(1) == 0) {
    // A sent signal has no address: its place holds the sender's ids.
    const bool outside = sentFromOutside(info);
    writeReport(number, info != nullptr && number != SIGABRT && !outside ? info->si_addr : nullptr, outside);
  }
  // As without this handler: the default action, once this returns (the
  // signal is blocked meanwhile; a fault also comes again by itself).
  struct sigaction action {};
  sigemptyset(&action.sa_mask);
  action.sa_handler = SIG_DFL;
  sigaction(number, &action, nullptr);
  raise(number);
}

// A stack of its own for the handler, so that a stack overflow on the
// installing (main) thread is reported too.
alignas(16) char g_signalStack[64 * 1024];

#endif

// The type of the exception being handled, readable: demangled where the
// C++ ABI offers it (GCC, Clang), MSVC's own name ("class X") otherwise.
std::string currentExceptionType(const std::type_info* type) {
#ifdef MITCAD_HAS_CXXABI
  if (const std::type_info* thrown = abi::__cxa_current_exception_type()) {
    type = thrown;
  }
  if (type != nullptr) {
    int status = 0;
    char* name = abi::__cxa_demangle(type->name(), nullptr, nullptr, &status);
    if (status == 0 && name != nullptr) {
      std::string text(name);
      std::free(name);
      return text;
    }
    std::free(name);
  }
#endif
  return type != nullptr ? std::string(type->name()) : std::string();
}

// An uncaught exception: its type and message, then abort() (and the
// report; mitcad#773).
void onTerminate() {
  if (std::exception_ptr error = std::current_exception()) {
    try {
      std::rethrow_exception(error);
    } catch (const std::exception& exception) {
      const std::string type = currentExceptionType(&typeid(exception));
      const std::string text = "uncaught exception " + (type.empty() ? std::string() : type + ": ") + exception.what();
      noteMessage(text.data(), text.size());
    } catch (...) {
      const std::string type = currentExceptionType(nullptr);
      const std::string text = "uncaught exception" + (type.empty() ? std::string() : " " + type);
      noteMessage(text.data(), text.size());
    }
  } else {
    const char text[] = "std::terminate";
    noteMessage(text, sizeof text - 1);
  }
  std::abort();
}

} // namespace detail

void install(const char* process, const char* version) {
  using namespace detail;
  copy(g_process, sizeof g_process, process);
  prepareHeader(version);
  const std::string directory = environment("MITCAD_CRASH_DIR");
  if (!directory.empty()) {
    setDirectory(directory.c_str());
  }
  const std::string dumps = environment("MITCAD_CRASH_DUMP_DIR");
  if (!dumps.empty()) {
    setDumpDirectory(dumps.c_str());
  }
  std::set_terminate(onTerminate);
#ifdef _WIN32
  const DWORD length = GetModuleFileNameW(nullptr, g_symbolPath, static_cast<DWORD>(kPathSize));
  if (length == 0 || length >= kPathSize) {
    g_symbolPath[0] = L'\0';
  } else if (wchar_t* slash = wcsrchr(g_symbolPath, L'\\')) {
    *slash = L'\0';
  }
  SetUnhandledExceptionFilter(onException);
  std::signal(SIGABRT, onAbort);
  _set_invalid_parameter_handler(onInvalidParameter);
  _set_purecall_handler(onPureCall);
  AddVectoredExceptionHandler(1, onFirstChance);
  // The filter runs on the crashed thread's stack: after a stack overflow of
  // this (main) thread that much is left for it.
  ULONG kept = 64 * 1024;
  SetThreadStackGuarantee(&kept);
  registerCrashModule();
#else
#ifdef MITCAD_HAS_BACKTRACE
  // The first backtrace() loads the unwinder, which allocates: not in a
  // handler.
  void* frames[2];
  backtrace(frames, 2);
#endif
  stack_t stack {};
  stack.ss_sp = g_signalStack;
  stack.ss_size = sizeof g_signalStack;
  sigaltstack(&stack, nullptr);
  struct sigaction action {};
  sigemptyset(&action.sa_mask);
  action.sa_flags = SA_SIGINFO | SA_ONSTACK;
  action.sa_sigaction = onSignal;
  for (const int number : kSignals) {
    sigaction(number, &action, nullptr);
  }
#endif
}

void setDirectory(const char* directory) {
  copy(g_directory, sizeof g_directory, directory);
#ifdef _WIN32
  g_directoryWide[0] = L'\0';
  MultiByteToWideChar(CP_UTF8, 0, g_directory, -1, g_directoryWide, static_cast<int>(kPathSize));
#endif
}

void setDumpDirectory(const char* directory) {
#ifdef _WIN32
  g_dumpDirectoryWide[0] = L'\0';
  if (directory != nullptr) {
    MultiByteToWideChar(CP_UTF8, 0, directory, -1, g_dumpDirectoryWide, static_cast<int>(kPathSize));
  }
#else
  (void)directory; // no minidumps here: the system keeps its own crash reports
#endif
}

void noteAction(const char* action) {
  const unsigned index = g_actionCount.load();
  char* slot = g_actions[index % kActions];
  // Only the line's own text: no line breaks in the report.
  std::size_t i = 0;
  for (; action[i] != '\0' && i + 1 < kActionSize; ++i) {
    slot[i] = action[i] == '\n' || action[i] == '\r' ? ' ' : action[i];
  }
  slot[i] = '\0';
  g_actionCount.store(index + 1);
}

void noteMessage(const char* message, std::size_t length) {
  std::size_t used = std::strlen(g_message);
  if (used > 0 && used + 3 < kMessageSize) {
    copy(g_message + used, kMessageSize - used, " | ");
    used += 3;
  }
  for (std::size_t i = 0; i < length && used + 1 < kMessageSize; ++i) {
    g_message[used++] = message[i] == '\n' || message[i] == '\r' ? ' ' : message[i];
  }
  g_message[used] = '\0';
}

void setDisplay(const char* display) {
  std::size_t i = 0;
  for (; display != nullptr && display[i] != '\0' && i + 1 < sizeof g_display; ++i) {
    g_display[i] = display[i] == '\n' || display[i] == '\r' ? ' ' : display[i];
  }
  g_display[i] = '\0';
}

void setBrowser(const char* state) {
  // The new text is put together beside the old one and then copied over
  // it in one pass, so that a crash while it changes reads one or the
  // other's start, always ended.
  char text[sizeof g_browser];
  std::size_t i = 0;
  for (; state != nullptr && state[i] != '\0' && i + 1 < sizeof text; ++i) {
    text[i] = state[i] == '\n' || state[i] == '\r' ? ' ' : state[i];
  }
  text[i] = '\0';
  g_browser[0] = '\0';
  std::memcpy(g_browser + 1, text + 1, i); // the rest and its end first
  g_browser[0] = text[0];
}

bool testCrashRequested(const char* where) { return environment("MITCAD_TEST_CRASH") == where; }

void crashNow() {
#ifdef __linux__
  // No core dump of a test's crash: a system that captures them (WSL's
  // crash capture through a pipe in core_pattern, which ignores
  // RLIMIT_CORE) would write one per run, and WSL's takes all of its
  // distributions down with it. A process that is not dumpable is never
  // dumped; the crash and its report are as before.
  prctl(PR_SET_DUMPABLE, 0, 0, 0, 0);
#endif
  volatile int* volatile nowhere = nullptr;
  *nowhere = 0;
  std::abort();
}

void throwNow() {
#ifdef __linux__
  prctl(PR_SET_DUMPABLE, 0, 0, 0, 0); // as crashNow
#endif
  throw std::range_error("thrown for a test (MITCAD_TEST_CRASH=app-exception)");
}

#ifdef _WIN32
namespace {

struct TestEnd {
  const char* name;
  void (*run)();
};

void endByFastFail() { __fastfail(7 /* FAST_FAIL_FATAL_APP_EXIT */); }

// A block's own header, which the heap checks when the block is freed.
void endByHeapCorruption() {
  const HANDLE heap = GetProcessHeap();
  auto* block = static_cast<unsigned char*>(HeapAlloc(heap, 0, 32 * 1024));
  if (block != nullptr) {
    volatile unsigned char* header = block - 16;
    for (int i = 0; i < 16; ++i) {
      header[i] = static_cast<unsigned char>(header[i] ^ 0x5A);
    }
    HeapFree(heap, 0, block);
  }
}

// A fault while this thread holds the heap's lock, as inside the heap's own
// code on a damaged block it does not find damaged first (mitcad#7667).
void endByHeapFault() {
  HeapLock(GetProcessHeap());
  volatile int* volatile nowhere = nullptr;
  *nowhere = 0;
}

void endByInvalidParameter() {
  std::FILE* volatile none = nullptr;
  static_cast<void>(_fileno(none));
}

class PureCaller {
public:
  PureCaller() { call(this); } // before a derived class's function is there
  virtual ~PureCaller() = default;
  virtual void missing() = 0;

private:
  __declspec(noinline) static void call(PureCaller* volatile self) { self->missing(); }
};

class PureCalled : public PureCaller {
public:
  void missing() override {}
};

void endByPureCall() {
  PureCalled called;
  called.missing();
}

__declspec(noinline) int deeper(int depth) {
  volatile char block[4096];
  block[0] = static_cast<char>(depth);
  return depth < 0 ? 0 : deeper(depth + 1) + block[0];
}

void endByStackOverflow() {
  volatile int depth = 0;
  depth = deeper(depth);
}

void endByAbort() { std::abort(); }

constexpr TestEnd kTestEnds[] = {
    {"fast-fail", endByFastFail},
    {"heap-corruption", endByHeapCorruption},
    {"invalid-parameter", endByInvalidParameter},
    {"pure-call", endByPureCall},
    {"stack-overflow", endByStackOverflow},
    {"abort", endByAbort},
    {"heap-fault", endByHeapFault},
};

} // namespace

const char* testEndRequested(const char* where) {
  const std::string wanted = environment("MITCAD_TEST_CRASH");
  for (const TestEnd& end : kTestEnds) {
    if (wanted == std::string(where) + "-" + end.name) {
      return end.name;
    }
  }
  return nullptr;
}

void endNow(const char* name) {
  // No window of Windows' own that waits for somebody to close it.
  WerSetFlags(WER_FAULT_REPORTING_NO_UI);
  for (const TestEnd& end : kTestEnds) {
    if (std::strcmp(end.name, name) == 0) {
      end.run();
    }
  }
  // Still here: the test sees neither a report nor a dump.
  TerminateProcess(GetCurrentProcess(), 1);
  std::abort();
}
#else
const char* testEndRequested(const char*) { return nullptr; }

void endNow(const char*) { std::abort(); }
#endif

} // namespace mitcad::crash
