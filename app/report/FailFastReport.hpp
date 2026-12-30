// SPDX-License-Identifier: MIT
#pragma once

// The text of a crash report of an end that MitCad's own handlers never see
// (mitcad#7060) or cannot report themselves (mitcad#7667), written from
// outside the process by the crash module (CrashModule.cpp): the same file
// as CrashHandler.cpp writes, which report::parseCrashReport reads. Plain
// C++, no Windows types, so that app.unit reads it on every platform.

#include <cstdint>
#include <string>
#include <vector>

namespace mitcad::crash {

// Windows' codes of the ends that no exception handler and no unhandled
// exception filter is called for.
constexpr std::uint32_t kFailFast = 0xC0000409;          // __fastfail, a /GS failure, the C runtime's abort()
constexpr std::uint32_t kFailFastException = 0xC0000602; // RaiseFailFastException without a record
constexpr std::uint32_t kHeapCorruption = 0xC0000374;    // the heap's own check
// Of a failure the C runtime reports to a handler of the process's.
constexpr std::uint32_t kInvalidParameter = 0xC0000417;
constexpr std::uint32_t kFatalAppExit = 0x40000015;
// Exceptions the process's own filter reports, or leaves to the crash
// module when it cannot (CrashHandler.cpp, mitcad#7667).
constexpr std::uint32_t kAccessViolation = 0xC0000005;
constexpr std::uint32_t kInPageError = 0xC0000006;
constexpr std::uint32_t kIllegalInstruction = 0xC000001D;
constexpr std::uint32_t kDivideByZero = 0xC0000094;
constexpr std::uint32_t kPrivilegedInstruction = 0xC0000096;
constexpr std::uint32_t kStackOverflow = 0xC00000FD;
constexpr std::uint32_t kMisalignment = 0x80000002;
constexpr std::uint32_t kBreakpoint = 0x80000003;
constexpr std::uint32_t kCxxException = 0xE06D7363; // MSVC's C++ exception ("msc")

// The report's "signal" of a code, whoever writes the report; nullptr for
// one without a name.
inline const char* exceptionSignal(std::uint32_t code) {
  switch (code) {
  case kAccessViolation:
    return "EXCEPTION_ACCESS_VIOLATION";
  case kStackOverflow:
    return "EXCEPTION_STACK_OVERFLOW";
  case kIllegalInstruction:
    return "EXCEPTION_ILLEGAL_INSTRUCTION";
  case kDivideByZero:
    return "EXCEPTION_INT_DIVIDE_BY_ZERO";
  case kInPageError:
    return "EXCEPTION_IN_PAGE_ERROR";
  case kPrivilegedInstruction:
    return "EXCEPTION_PRIV_INSTRUCTION";
  case kMisalignment:
    return "EXCEPTION_DATATYPE_MISALIGNMENT";
  // A fatal check of a library's own (Chromium's CHECK and NOTREACHED end
  // with int3; mitcad#2802 was reported as a plain EXCEPTION).
  case kBreakpoint:
    return "EXCEPTION_BREAKPOINT";
  case kCxxException:
    return "CXX_EXCEPTION";
  case kFailFast:
    return "FAST_FAIL";
  case kFailFastException:
    return "FAIL_FAST_EXCEPTION";
  case kHeapCorruption:
    return "HEAP_CORRUPTION";
  case kInvalidParameter:
    return "INVALID_CRT_PARAMETER";
  case kFatalAppExit:
    return "FATAL_APP_EXIT";
  default:
    return nullptr;
  }
}

// What __fastfail's code (the exception's first parameter) says, winnt.h's
// FAST_FAIL_*; the common ones.
inline std::string failFastReason(std::uint64_t code) {
  const char* words = nullptr;
  switch (code) {
  case 0:
  case 2:
    words = "a stack buffer was overrun";
    break;
  case 3:
    words = "a linked list is corrupt";
    break;
  case 5:
    words = "an invalid argument";
    break;
  case 7:
    words = "the program ended itself";
    break;
  case 8:
    words = "an index out of range";
    break;
  case 10:
    words = "a call to an invalid address";
    break;
  case 50:
    words = "the heap is corrupt";
    break;
  default:
    break;
  }
  std::string text = "fail-fast code " + std::to_string(code);
  if (words != nullptr) {
    text += std::string(": ") + words;
  }
  return text;
}

struct FailFastReport {
  std::string header;  // the crashed process's first lines, as it prepared them
  std::string display; // empty: no line
  std::string browser; // empty: no line
  std::string message; // what the process noted before (a Rust panic's words)
  std::uint32_t code = 0;
  bool hasReason = false;    // `reason` is __fastfail's code
  std::uint64_t reason = 0;
  std::uint64_t address = 0; // where it was raised
  std::int64_t time = 0;     // seconds since 1970
  std::vector<std::string> stack;
  std::vector<std::string> actions;
};

inline std::string hexadecimal(std::uint64_t value) {
  std::string digits;
  do {
    digits.insert(digits.begin(), "0123456789abcdef"[value % 16]);
    value /= 16;
  } while (value != 0);
  return "0x" + digits;
}

// The whole file, "MitCad crash report 1" to "end".
inline std::string failFastReportText(const FailFastReport& report) {
  std::string text = report.header;
  const auto line = [&text](const char* key, const std::string& value) {
    text += key;
    text += ": ";
    text += value;
    text += '\n';
  };
  if (!report.display.empty()) {
    line("display", report.display);
  }
  if (!report.browser.empty()) {
    line("browser", report.browser);
  }
  line("time", std::to_string(report.time));
  const char* signal = exceptionSignal(report.code);
  line("signal", signal != nullptr ? signal : "EXCEPTION");
  line("address", hexadecimal(report.address));
  std::string message = report.message;
  const std::string reason = report.code == kFailFast && report.hasReason ? failFastReason(report.reason)
                             : signal == nullptr                          ? "exception " + hexadecimal(report.code)
                                                                          : std::string();
  if (!reason.empty()) {
    message += (message.empty() ? "" : " | ") + reason;
  }
  line("message", message);
  text += "stack:\n";
  for (const std::string& frame : report.stack) {
    text += frame + '\n';
  }
  text += "actions:\n";
  for (const std::string& action : report.actions) {
    text += action + '\n';
  }
  text += "end\n";
  return text;
}

} // namespace mitcad::crash
