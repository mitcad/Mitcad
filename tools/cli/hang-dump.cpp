// SPDX-License-Identifier: MIT
#include "hang-dump.hpp"

#ifdef _WIN32

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <dbghelp.h> // after windows.h

#include <algorithm>
#include <cstddef>
#include <iostream>

namespace mitcad::cli {
namespace {

int failed(const char* call, DWORD error) {
  std::cout << call << " failed (error " << error << ")" << std::endl;
  return 1;
}

// The standard input's first line, without its end; MitCad keeps its end of
// the pipe open, so the line's end is what ends it.
std::string firstLine() {
  std::string text;
  const HANDLE input = GetStdHandle(STD_INPUT_HANDLE);
  char part[1024];
  DWORD read = 0;
  while (text.find('\n') == std::string::npos && ReadFile(input, part, sizeof(part), &read, nullptr) && read > 0) {
    text.append(part, read);
  }
  text.erase(std::find_if(text.begin(), text.end(), [](char c) { return c == '\n' || c == '\r'; }), text.end());
  return text;
}

std::wstring wide(const std::string& text) {
  const int size = MultiByteToWideChar(CP_UTF8, 0, text.data(), static_cast<int>(text.size()), nullptr, 0);
  std::wstring result(static_cast<std::size_t>(std::max(size, 0)), L'\0');
  if (size > 0) {
    MultiByteToWideChar(CP_UTF8, 0, text.data(), static_cast<int>(text.size()), result.data(), size);
  }
  return result;
}

} // namespace

int write_hang_dump(const std::vector<std::string>& args) {
  const std::string id = args.size() == 2 ? args[1] : std::string();
  if (id.empty() || id.size() > 9 || !std::all_of(id.begin(), id.end(), [](char c) { return c >= '0' && c <= '9'; })) {
    std::cout << "write-hang-dump needs a process id" << std::endl;
    return 2;
  }
  const std::wstring path = wide(firstLine());
  if (path.empty()) {
    std::cout << "write-hang-dump got no file to write" << std::endl;
    return 2;
  }
  const DWORD pid = static_cast<DWORD>(std::stoul(id));
  const HANDLE process = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, FALSE, pid);
  if (process == nullptr) {
    return failed("OpenProcess", GetLastError());
  }
  const HANDLE file =
      CreateFileW(path.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (file == INVALID_HANDLE_VALUE) {
    const DWORD error = GetLastError();
    CloseHandle(process);
    return failed("CreateFile", error);
  }
  // Every thread's stack and state and the modules, as MitCad's own dump
  // of a hang has them (app/framework/HangWatchdog.cpp).
  const auto type = static_cast<MINIDUMP_TYPE>(MiniDumpNormal | MiniDumpWithThreadInfo);
  const BOOL written = MiniDumpWriteDump(process, pid, file, type, nullptr, nullptr, nullptr);
  const DWORD error = written ? 0 : GetLastError();
  CloseHandle(file);
  CloseHandle(process);
  if (!written) {
    DeleteFileW(path.c_str());
    return failed("MiniDumpWriteDump", error);
  }
  return 0;
}

} // namespace mitcad::cli

#endif
