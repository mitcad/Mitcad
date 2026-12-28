// SPDX-License-Identifier: MIT
#pragma once

// Windows: what a crashed process of MitCad's and the crash module
// mitcad-crash.dll (CrashModule.cpp, mitcad#7060) share. The process
// registers the module with a pointer to its CrashMemory; Windows Error
// Reporting loads the module into a process of its own (WerFault.exe) and
// hands it that pointer, and the module reads the rest from the crashed
// process's memory. Both come from one build; `magic` and `size` tell when
// they do not (an update replaced the module while MitCad ran).

#include <cstdint>

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <dbghelp.h> // after windows.h

namespace mitcad::crash {

// The module's file, beside the executable.
constexpr wchar_t kCrashModule[] = L"mitcad-crash.dll";
// Where Windows Error Reporting looks a module up before it loads it: a
// value named by the module's path, under HKEY_CURRENT_USER or
// HKEY_LOCAL_MACHINE (packaging/windows/filetype.nsh writes it too).
constexpr wchar_t kCrashModuleKey[] =
    L"Software\\Microsoft\\Windows\\Windows Error Reporting\\RuntimeExceptionHelperModules";

constexpr std::uint32_t kCrashMemoryMagic = 0x4D434D31; // "MCM1": change it with the structure

// Addresses in the crashed process; sizes in characters, each text ended by
// a null within its size.
struct CrashMemory {
  std::uint32_t magic;
  std::uint32_t size;
  const char* header;
  std::uint32_t headerSize;
  const char* display;
  std::uint32_t displaySize;
  const char* browser;
  std::uint32_t browserSize;
  const char* message;
  std::uint32_t messageSize;
  // The recent actions, a ring of `actionSlots` texts, and the number noted
  // so far (32 bits).
  const char* actions;
  std::uint32_t actionSlots;
  std::uint32_t actionSize;
  const void* actionCount;
  const wchar_t* directory; // the crash reports' folder
  const wchar_t* dumpDirectory;
  std::uint32_t directorySize; // of both
  // Not 0 once the process's own handler has written the file (32 bits):
  // the end that follows (abort()'s fail-fast) needs no second one.
  const void* reportWritten;
  const void* dumpWritten;
};

// A minidump as MitCad writes it of a crash, from inside or outside.
constexpr auto kCrashDumpType = static_cast<MINIDUMP_TYPE>(
    MiniDumpWithIndirectlyReferencedMemory | MiniDumpScanMemory | MiniDumpWithThreadInfo | MiniDumpWithUnloadedModules);

// A thread's stack from `start` on, at most `capacity` return addresses.
// StackWalk64 reads the stack with ReadProcessMemory: a broken stack ends
// the walk instead of faulting. The process's symbols (SymInitialize) give
// the modules' function tables it unwinds with.
inline int walkStack(HANDLE process, HANDLE thread, const CONTEXT& start, void** frames, int capacity) {
  CONTEXT context = start; // StackWalk64 changes it
  STACKFRAME64 frame{};
  DWORD machine = IMAGE_FILE_MACHINE_UNKNOWN;
#if defined(_M_X64)
  machine = IMAGE_FILE_MACHINE_AMD64;
  frame.AddrPC.Offset = context.Rip;
  frame.AddrFrame.Offset = context.Rbp;
  frame.AddrStack.Offset = context.Rsp;
#elif defined(_M_ARM64)
  machine = IMAGE_FILE_MACHINE_ARM64;
  frame.AddrPC.Offset = context.Pc;
  frame.AddrFrame.Offset = context.Fp;
  frame.AddrStack.Offset = context.Sp;
#elif defined(_M_IX86)
  machine = IMAGE_FILE_MACHINE_I386;
  frame.AddrPC.Offset = context.Eip;
  frame.AddrFrame.Offset = context.Ebp;
  frame.AddrStack.Offset = context.Esp;
#endif
  frame.AddrPC.Mode = AddrModeFlat;
  frame.AddrFrame.Mode = AddrModeFlat;
  frame.AddrStack.Mode = AddrModeFlat;
  int count = 0;
  while (count < capacity && StackWalk64(machine, process, thread, &frame, &context, nullptr, SymFunctionTableAccess64,
                                         SymGetModuleBase64, nullptr) != FALSE) {
    if (frame.AddrPC.Offset == 0) {
      break;
    }
    frames[count++] = reinterpret_cast<void*>(static_cast<std::uintptr_t>(frame.AddrPC.Offset));
  }
  return count;
}

} // namespace mitcad::crash
