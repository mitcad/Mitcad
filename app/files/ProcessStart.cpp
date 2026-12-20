// SPDX-License-Identifier: MIT
#include "ProcessStart.hpp"

#if defined(Q_OS_WIN)
#include <windows.h>
#elif defined(Q_OS_LINUX)
#include <QFile>
#include <QString>
#elif defined(Q_OS_MACOS)
#include <libproc.h>
#include <sys/proc.h>
#include <sys/proc_info.h>
#else
#include <signal.h>
#include <sys/types.h>
#endif

namespace mitcad {

#ifdef Q_OS_LINUX
QList<QByteArray> processStat(qint64 pid) {
  QFile file(QStringLiteral("/proc/%1/stat").arg(pid));
  if (!file.open(QIODevice::ReadOnly)) {
    return {};
  }
  const QByteArray text = file.readAll();
  const qsizetype close = text.lastIndexOf(')');
  return close < 0 ? QList<QByteArray>() : text.mid(close + 1).simplified().split(' ');
}
#endif

SlicerProcess slicerProcess(qint64 pid) {
  SlicerProcess process;
  process.pid = pid;
  if (pid <= 0) {
    return process;
  }
#if defined(Q_OS_WIN)
  HANDLE handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, FALSE, static_cast<DWORD>(pid));
  if (handle != nullptr) {
    FILETIME created{};
    FILETIME exited{};
    FILETIME kernel{};
    FILETIME user{};
    if (WaitForSingleObject(handle, 0) == WAIT_TIMEOUT &&
        GetProcessTimes(handle, &created, &exited, &kernel, &user) != 0) {
      process.started =
          (static_cast<qint64>(created.dwHighDateTime) << 32) | static_cast<qint64>(created.dwLowDateTime);
    }
    CloseHandle(handle);
  }
#elif defined(Q_OS_LINUX)
  const QList<QByteArray> stat = processStat(pid);
  // A zombie or a dead process does not run.
  if (stat.size() > 19 && stat.at(0) != "Z" && stat.at(0) != "X") {
    process.started = stat.at(19).toLongLong();
  }
#elif defined(Q_OS_MACOS)
  struct proc_bsdinfo info {};
  if (proc_pidinfo(static_cast<int>(pid), PROC_PIDTBSDINFO, 0, &info, PROC_PIDTBSDINFO_SIZE) == PROC_PIDTBSDINFO_SIZE &&
      info.pbi_status != SZOMB) {
    process.started = static_cast<qint64>(info.pbi_start_tvsec) * 1000000 + static_cast<qint64>(info.pbi_start_tvusec);
  }
#else
  // Without the start time: the id alone.
  if (::kill(static_cast<pid_t>(pid), 0) == 0) {
    process.started = 1;
  }
#endif
  return process;
}

} // namespace mitcad
