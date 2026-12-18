// SPDX-License-Identifier: MIT
#include "UnitTestRun.hpp"

#include <cstdint>

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#else
#include <ctime>
#endif

namespace mitcad::tests {

std::optional<UnitTestPart> unitTestPartOf(const QStringList& arguments, QString* error) {
  const qsizetype at = arguments.indexOf(QStringLiteral("--part"));
  if (at < 0) {
    return UnitTestPart{};
  }
  const QString value = arguments.value(at + 1);
  const QStringList numbers = value.split(QLatin1Char('/'));
  bool indexRead = false;
  bool countRead = false;
  const int index = numbers.size() == 2 ? numbers.at(0).toInt(&indexRead) : 0;
  const int count = numbers.size() == 2 ? numbers.at(1).toInt(&countRead) : 0;
  if (!indexRead || !countRead || count < 1 || index < 1 || index > count) {
    if (error != nullptr) {
      *error = QStringLiteral("--part wants K/N with 1 <= K <= N, not '%1'").arg(value);
    }
    return std::nullopt;
  }
  return UnitTestPart{index, count};
}

QString unitTestOnly(const QStringList& arguments) {
  const qsizetype at = arguments.indexOf(QStringLiteral("--test"));
  return at < 0 ? QString() : arguments.value(at + 1);
}

int unitTestPartIndex(const char* name, int count) {
  if (count <= 1 || name == nullptr) {
    return 1;
  }
  // FNV-1a over the name's bytes: stable across platforms and runs.
  std::uint32_t hash = 2166136261u;
  for (const char* c = name; *c != '\0'; ++c) {
    hash ^= static_cast<std::uint32_t>(static_cast<unsigned char>(*c));
    hash *= 16777619u;
  }
  return static_cast<int>(hash % static_cast<std::uint32_t>(count)) + 1;
}

double processCpuMilliseconds() {
#ifdef _WIN32
  FILETIME creation{};
  FILETIME exited{};
  FILETIME kernel{};
  FILETIME user{};
  if (GetProcessTimes(GetCurrentProcess(), &creation, &exited, &kernel, &user) == 0) {
    return -1.0;
  }
  const auto ticks = [](const FILETIME& time) {
    return (static_cast<std::uint64_t>(time.dwHighDateTime) << 32) | time.dwLowDateTime;
  };
  // 100 ns ticks.
  return static_cast<double>(ticks(kernel) + ticks(user)) / 10000.0;
#else
  const std::clock_t used = std::clock();
  if (used == static_cast<std::clock_t>(-1)) {
    return -1.0;
  }
  return 1000.0 * static_cast<double>(used) / static_cast<double>(CLOCKS_PER_SEC);
#endif
}

} // namespace mitcad::tests
