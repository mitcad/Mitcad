// SPDX-License-Identifier: MIT
// mitcad-crash.dll (Windows, mitcad#7060): writes the minidump and the
// crash report of an end that never reaches MitCad's own handlers
// (CrashHandler.cpp). A fail-fast exit (__fastfail: a /GS failure, the C
// runtime's and Rust's abort, a corrupt heap) calls no exception handler
// and no unhandled exception filter: the kernel tells Windows Error
// Reporting, which loads this module into its own process (WerFault.exe)
// while the crashed one stands still. So nothing here needs the crashed
// process's heap, locks or stack. The handlers leave it a fault they cannot
// report themselves in the same way (leaveToModule, mitcad#7667).
//
// Why this and not LocalDumps, which has Windows write the dump: its
// settings are read from HKEY_LOCAL_MACHINE only, so it needs an
// administrator, and it leaves no report for the next start to offer.
//
// The module claims no crash: Windows' own record of it (the application
// log, framework/EndRecord.hpp) is made as without it.
#include "CrashMemory.hpp"

#include <psapi.h>
#include <werapi.h>

#include <algorithm>
#include <cstddef>
#include <ctime>
#include <string>
#include <vector>

#include "FailFastReport.hpp"

namespace {

using namespace mitcad::crash;

constexpr int kFrames = 64;

template <typename Value>
bool readMemory(HANDLE process, const void* address, Value* values, std::size_t count = 1) {
  SIZE_T done = 0;
  return address != nullptr && ReadProcessMemory(process, address, values, count * sizeof(Value), &done) != FALSE &&
         done == count * sizeof(Value);
}

// A null-ended text of at most `size` characters; empty when unreadable.
template <typename Character>
std::basic_string<Character> readText(HANDLE process, const Character* address, std::uint32_t size) {
  constexpr std::uint32_t kLongest = 65536; // a damaged size
  std::vector<Character> text(std::min(size, kLongest));
  if (text.empty() || !readMemory(process, address, text.data(), text.size())) {
    return {};
  }
  return std::basic_string<Character>(text.begin(), std::find(text.begin(), text.end(), Character(0)));
}

std::string utf8(const wchar_t* text) {
  const int size = WideCharToMultiByte(CP_UTF8, 0, text, -1, nullptr, 0, nullptr, nullptr);
  if (size <= 1) {
    return {};
  }
  std::string result(static_cast<std::size_t>(size), '\0');
  WideCharToMultiByte(CP_UTF8, 0, text, -1, result.data(), size, nullptr, nullptr);
  result.resize(static_cast<std::size_t>(size) - 1);
  return result;
}

std::vector<std::string> readActions(HANDLE process, const CrashMemory& memory) {
  std::vector<std::string> actions;
  std::uint32_t count = 0;
  if (memory.actionSlots == 0 || !readMemory(process, memory.actionCount, &count)) {
    return actions;
  }
  for (std::uint32_t i = count > memory.actionSlots ? count - memory.actionSlots : 0; i < count; ++i) {
    const std::size_t slot = i % memory.actionSlots;
    actions.push_back(readText(process, memory.actions + slot * memory.actionSize, memory.actionSize));
  }
  return actions;
}

// The process's symbols while a report is written, under a handle of our
// own: dbghelp keys them by it, and WerFault.exe may use the one it gave.
class Symbols {
public:
  explicit Symbols(HANDLE process) {
    if (DuplicateHandle(GetCurrentProcess(), process, GetCurrentProcess(), &m_process, 0, FALSE,
                        DUPLICATE_SAME_ACCESS) == FALSE) {
      m_process = nullptr;
      return;
    }
    wchar_t program[4096] = L"";
    const DWORD length = GetModuleFileNameExW(m_process, nullptr, program, static_cast<DWORD>(std::size(program)));
    std::wstring folder(program, length);
    folder.resize(std::min(folder.size(), folder.rfind(L'\\')));
    m_program = program;
    SymSetOptions(SYMOPT_UNDNAME | SYMOPT_DEFERRED_LOADS | SYMOPT_FAIL_CRITICAL_ERRORS | SYMOPT_NO_PROMPTS |
                  SYMOPT_DISABLE_SYMSRV_AUTODETECT);
    m_loaded = SymInitializeW(m_process, folder.c_str(), TRUE) != FALSE;
  }
  ~Symbols() {
    if (m_loaded) {
      SymCleanup(m_process);
    }
    if (m_process != nullptr) {
      CloseHandle(m_process);
    }
  }
  Symbols(const Symbols&) = delete;
  Symbols& operator=(const Symbols&) = delete;

  std::vector<std::string> stack(HANDLE thread, const CONTEXT& context) const {
    std::vector<std::string> lines;
    if (m_loaded) {
      void* frames[kFrames];
      const int count = walkStack(m_process, thread, context, frames, kFrames);
      for (int i = 0; i < count; ++i) {
        lines.push_back(frame(reinterpret_cast<std::uintptr_t>(frames[i])));
      }
    }
    return lines;
  }

private:
  // As CrashHandler.cpp's putFrame: `<module path>!<function>+0x<offset>`,
  // or `<module path>+0x<offset in it>`; the program's own functions from
  // its PDB file only.
  std::string frame(DWORD64 address) const {
    const DWORD64 base = SymGetModuleBase64(m_process, address);
    if (base == 0) {
      return "?+" + hexadecimal(address);
    }
    wchar_t path[4096] = L"";
    if (GetModuleFileNameExW(m_process, reinterpret_cast<HMODULE>(static_cast<std::uintptr_t>(base)), path,
                             static_cast<DWORD>(std::size(path))) == 0) {
      path[0] = L'?';
      path[1] = L'\0';
    }
    constexpr int kName = 512;
    alignas(SYMBOL_INFOW) unsigned char buffer[sizeof(SYMBOL_INFOW) + kName * sizeof(wchar_t)] = {};
    auto* symbol = reinterpret_cast<SYMBOL_INFOW*>(buffer);
    symbol->SizeOfStruct = sizeof(SYMBOL_INFOW);
    symbol->MaxNameLen = kName;
    DWORD64 displacement = 0;
    bool named = SymFromAddrW(m_process, address, &displacement, symbol) != FALSE;
    if (named && _wcsicmp(path, m_program.c_str()) == 0) {
      IMAGEHLP_MODULEW64 module{};
      module.SizeOfStruct = sizeof module;
      named = SymGetModuleInfoW64(m_process, base, &module) != FALSE && module.SymType == SymPdb;
    }
    const std::string name = named ? utf8(symbol->Name) : std::string();
    return name.empty() ? utf8(path) + "+" + hexadecimal(address - base)
                        : utf8(path) + "!" + name + "+" + hexadecimal(displacement);
  }

  HANDLE m_process = nullptr;
  std::wstring m_program;
  bool m_loaded = false;
};

void writeDump(const WER_RUNTIME_EXCEPTION_INFORMATION& end, const std::wstring& path) {
  const HANDLE file =
      CreateFileW(path.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (file == INVALID_HANDLE_VALUE) {
    return;
  }
  // Copies of this process's: the pointers are not the crashed one's.
  EXCEPTION_RECORD record = end.exceptionRecord;
  CONTEXT context = end.context;
  EXCEPTION_POINTERS pointers{&record, &context};
  MINIDUMP_EXCEPTION_INFORMATION fault{};
  fault.ThreadId = GetThreadId(end.hThread);
  fault.ExceptionPointers = &pointers;
  fault.ClientPointers = FALSE;
  const BOOL written = MiniDumpWriteDump(end.hProcess, GetProcessId(end.hProcess), file, kCrashDumpType, &fault,
                                         nullptr, nullptr);
  CloseHandle(file);
  if (written == FALSE) {
    DeleteFileW(path.c_str()); // an empty dump tells nothing
  }
}

void writeReport(const std::string& text, const std::wstring& path) {
  // Under another name first: MitCad watches the folder for whole reports.
  const std::wstring part = path + L".part";
  const HANDLE file = CreateFileW(part.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (file == INVALID_HANDLE_VALUE) {
    return;
  }
  DWORD done = 0;
  WriteFile(file, text.data(), static_cast<DWORD>(text.size()), &done, nullptr);
  CloseHandle(file);
  MoveFileExW(part.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING);
}

void capture(const void* context, const WER_RUNTIME_EXCEPTION_INFORMATION& end) {
  CrashMemory memory{};
  if (!readMemory(end.hProcess, context, &memory) || memory.magic != kCrashMemoryMagic ||
      memory.size != sizeof(CrashMemory)) {
    return;
  }
  std::uint32_t reportWritten = 0;
  std::uint32_t dumpWritten = 0;
  readMemory(end.hProcess, memory.reportWritten, &reportWritten);
  readMemory(end.hProcess, memory.dumpWritten, &dumpWritten);
  FailFastReport report;
  report.time = static_cast<std::int64_t>(std::time(nullptr));
  const std::wstring name =
      L"\\crash-" + std::to_wstring(report.time) + L"-" + std::to_wstring(GetProcessId(end.hProcess));
  // The dump first: once the report is there, all of it is.
  const std::wstring dumps = readText(end.hProcess, memory.dumpDirectory, memory.directorySize);
  if (dumpWritten == 0 && !dumps.empty()) {
    writeDump(end, dumps + name + L".dmp");
  }
  const std::wstring reports = readText(end.hProcess, memory.directory, memory.directorySize);
  if (reportWritten != 0 || reports.empty()) {
    return;
  }
  report.header = readText(end.hProcess, memory.header, memory.headerSize);
  report.display = readText(end.hProcess, memory.display, memory.displaySize);
  report.browser = readText(end.hProcess, memory.browser, memory.browserSize);
  report.message = readText(end.hProcess, memory.message, memory.messageSize);
  report.actions = readActions(end.hProcess, memory);
  const EXCEPTION_RECORD& record = end.exceptionRecord;
  report.code = record.ExceptionCode;
  report.hasReason = record.NumberParameters > 0;
  report.reason = report.hasReason ? record.ExceptionInformation[0] : 0;
  report.address = reinterpret_cast<std::uintptr_t>(record.ExceptionAddress);
  report.stack = Symbols(end.hProcess).stack(end.hThread, end.context);
  writeReport(failFastReportText(report), reports + name + L".crash");
}

} // namespace

extern "C" {

HRESULT WINAPI OutOfProcessExceptionEventCallback(PVOID context, const PWER_RUNTIME_EXCEPTION_INFORMATION end,
                                                  BOOL* claimed, PWSTR, PDWORD, PDWORD) {
  if (claimed != nullptr) {
    *claimed = FALSE;
  }
  // An end only, not the report of a window that does not answer.
  if (end == nullptr || end->dwSize < sizeof(WER_RUNTIME_EXCEPTION_INFORMATION) || end->bIsFatal == FALSE) {
    return S_OK;
  }
  try {
    capture(context, *end);
  } catch (...) {
    // Out of memory: Windows' own record is what is left.
  }
  return S_OK;
}

// Asked only of a module that claimed the crash.
HRESULT WINAPI OutOfProcessExceptionEventSignatureCallback(PVOID, const PWER_RUNTIME_EXCEPTION_INFORMATION, DWORD,
                                                           PWSTR, PDWORD, PWSTR, PDWORD) {
  return E_FAIL;
}

HRESULT WINAPI OutOfProcessExceptionEventDebuggerLaunchCallback(PVOID, const PWER_RUNTIME_EXCEPTION_INFORMATION,
                                                                PBOOL custom, PWSTR, PDWORD, PBOOL) {
  if (custom != nullptr) {
    *custom = FALSE;
  }
  return S_OK;
}

} // extern "C"
