// SPDX-License-Identifier: MIT
#include "StartupTimes.hpp"

#include <algorithm>
#include <utility>

#include <QElapsedTimer>
#include <QSettings>
#include <QStringList>
#include <QVariant>

#if defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#elif defined(__APPLE__)
#include <sys/sysctl.h>
#include <sys/time.h>
#include <unistd.h>
#elif defined(__linux__)
#include <QByteArray>
#include <QFile>
#include <QList>
#include <ctime>
#include <unistd.h>
#endif

namespace mitcad {
namespace {

QString firstWindowKey() { return QStringLiteral("start/firstWindowMs"); }

} // namespace

std::optional<qint64> processAgeMs() {
#if defined(_WIN32)
  FILETIME created{};
  FILETIME ended{};
  FILETIME kernel{};
  FILETIME user{};
  FILETIME now{};
  if (GetProcessTimes(GetCurrentProcess(), &created, &ended, &kernel, &user) == 0) {
    return std::nullopt;
  }
  GetSystemTimeAsFileTime(&now);
  const auto ticks = [](const FILETIME& time) {
    return static_cast<qint64>((static_cast<quint64>(time.dwHighDateTime) << 32) | time.dwLowDateTime);
  };
  const qint64 age = (ticks(now) - ticks(created)) / 10000; // of 100 ns
#elif defined(__APPLE__)
  int name[] = {CTL_KERN, KERN_PROC, KERN_PROC_PID, static_cast<int>(::getpid())};
  kinfo_proc process{};
  size_t size = sizeof(process);
  timeval now{};
  if (::sysctl(name, 4, &process, &size, nullptr, 0) != 0 || size == 0 || ::gettimeofday(&now, nullptr) != 0) {
    return std::nullopt;
  }
  const timeval& started = process.kp_proc.p_starttime;
  const qint64 age = (static_cast<qint64>(now.tv_sec) - static_cast<qint64>(started.tv_sec)) * 1000 +
                     (static_cast<qint64>(now.tv_usec) - static_cast<qint64>(started.tv_usec)) / 1000;
#elif defined(__linux__)
  QFile stat(QStringLiteral("/proc/self/stat"));
  if (!stat.open(QIODevice::ReadOnly)) {
    return std::nullopt;
  }
  // The program's name, in parentheses, may hold spaces: the fields after it.
  // The process's start is the 22nd of all, in clock ticks since the boot.
  const QByteArray text = stat.readAll();
  const QList<QByteArray> fields = text.mid(text.lastIndexOf(')') + 2).split(' ');
  const long perSecond = ::sysconf(_SC_CLK_TCK);
  timespec now{};
  if (fields.size() < 20 || perSecond <= 0 || ::clock_gettime(CLOCK_BOOTTIME, &now) != 0) {
    return std::nullopt;
  }
  bool number = false;
  const qint64 started = fields.at(19).toLongLong(&number);
  if (!number) {
    return std::nullopt;
  }
  const qint64 age = static_cast<qint64>(now.tv_sec) * 1000 + static_cast<qint64>(now.tv_nsec) / 1000000 -
                     started * 1000 / perSecond;
#else
  const qint64 age = -1;
#endif
  // The system's clock was set meanwhile.
  return age >= 0 ? std::optional<qint64>(age) : std::nullopt;
}

StartupTimes::StartupTimes() {
  QElapsedTimer clock;
  clock.start();
  m_now = [clock, before = processAgeMs().value_or(0)] { return before + clock.elapsed(); };
}

StartupTimes::StartupTimes(std::function<qint64()> now) : m_now(std::move(now)) {}

void StartupTimes::mark(const QString& part) {
  const qint64 now = std::max(m_last, m_now());
  m_parts.append({part, now - m_last});
  m_last = now;
}

QString StartupTimes::line() const {
  QStringList parts;
  for (const auto& [part, milliseconds] : m_parts) {
    parts << QStringLiteral("%1 %2 ms").arg(part).arg(milliseconds);
  }
  return QStringLiteral("Start-up: first window after %1 ms: %2").arg(m_last).arg(parts.join(QStringLiteral(", ")));
}

std::optional<qint64> savedFirstWindowMs(const QSettings& settings) {
  bool number = false;
  const qint64 milliseconds = settings.value(firstWindowKey()).toLongLong(&number);
  return number && milliseconds >= 0 ? std::optional<qint64>(milliseconds) : std::nullopt;
}

void saveFirstWindowMs(QSettings& settings, qint64 milliseconds) {
  settings.setValue(firstWindowKey(), milliseconds);
}

QString splashSkipped(bool attended, bool chosen, std::optional<qint64> previousMs) {
  if (!attended) {
    return QStringLiteral("a run without a person");
  }
  if (!chosen) {
    return QStringLiteral("off in Preferences");
  }
  if (previousMs && *previousMs <= kSplashAfterMs) {
    return QStringLiteral("the previous start took %1 ms").arg(*previousMs);
  }
  return QString();
}

} // namespace mitcad
