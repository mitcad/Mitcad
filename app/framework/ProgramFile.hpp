// SPDX-License-Identifier: MIT
// The running program's own file and folder, for the files that come with
// MitCad (catalogues, fonts, the bridge, the render worker), and the start
// again in the same process (mitcad#7064, GitHub mitcad/Mitcad#1994).
//
// Not QCoreApplication::applicationDirPath() on Linux: Qt 6.12 takes the
// path the kernel was given to start the program (AT_EXECFN) as it is, when
// it is absolute. After an exec of /proc/self/exe that is "/proc/self/exe",
// and the folder /proc/self; after a start through a link (a system
// package's /usr/bin/mitcad) it is the link's folder. Neither has MitCad's
// files beside it. The link /proc/self/exe names the file itself.
#pragma once

#include <QByteArray>
#include <QCoreApplication>
#include <QFile>
#include <QFileInfo>
#include <QLatin1String>
#include <QString>

#ifdef __linux__
#include <cerrno>
#include <cstring>
#include <string>
#include <vector>

#include <unistd.h>
#endif

namespace mitcad {

// The running program's file, links resolved on Linux.
inline QString runningProgramFile() {
#ifdef __linux__
  QString file = QFile::symLinkTarget(QStringLiteral("/proc/self/exe"));
  // The kernel's mark for a file replaced or removed since the start (a
  // system package's update): the path it had.
  const QLatin1String deleted(" (deleted)");
  if (file.endsWith(deleted) && !QFileInfo::exists(file)) {
    file.chop(deleted.size());
  }
  if (!file.isEmpty()) {
    return file;
  }
#endif
  return QCoreApplication::applicationFilePath();
}

// The folder of runningProgramFile(): inside a running AppImage, usr/bin of
// its mount folder.
inline QString runningProgramFolder() { return QFileInfo(runningProgramFile()).absolutePath(); }

#ifdef __linux__
// Starts this program again in this process with `arguments` (the command
// line as main() got it) and the environment as it is now. By the file's own
// path, so that Qt's application path, and everything Qt finds from it, is
// right in the new start too; by /proc/self/exe only when no file is there
// any more. Returns only when both failed, with the reason.
inline QString startProgramAgain(std::vector<std::string> arguments) {
  std::vector<char*> argv;
  argv.reserve(arguments.size() + 1);
  for (std::string& argument : arguments) {
    argv.push_back(argument.data());
  }
  argv.push_back(nullptr);
  const QByteArray exeLink("/proc/self/exe");
  const QByteArray file = QFile::encodeName(QFile::symLinkTarget(QString::fromLatin1(exeLink)));
  if (!file.isEmpty()) {
    ::execv(file.constData(), argv.data());
  }
  ::execv(exeLink.constData(), argv.data());
  return QString::fromLocal8Bit(std::strerror(errno));
}
#endif

} // namespace mitcad
