// SPDX-License-Identifier: MIT
#pragma once

// How a worker process of MitCad's (the import worker, the render worker)
// ended, for the log (mitcad#7060): its exit code, which a message for
// people leaves out of a crash. On Windows a crash's exit code is its
// exception's (0xc0000409: a fail-fast exit), so the log tells the kinds of
// ends apart also when no report could be written.

#include <QString>
#include <QtGlobal>

namespace mitcad {

// "exit code 3"; of a crash "crashed, exit code 0xc0000409" on Windows,
// "crashed, signal 11" elsewhere (what QProcess gives as the exit code).
inline QString workerEndText(int exitCode, bool crashed) {
  if (!crashed) {
    return QStringLiteral("exit code %1").arg(exitCode);
  }
#ifdef Q_OS_WIN
  return QStringLiteral("crashed, exit code 0x%1").arg(static_cast<quint32>(exitCode), 8, 16, QLatin1Char('0'));
#else
  return QStringLiteral("crashed, signal %1").arg(exitCode);
#endif
}

} // namespace mitcad
