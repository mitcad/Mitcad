// SPDX-License-Identifier: MIT
#include "ShowFile.hpp"

#include <QDebug>
#include <QDesktopServices>
#include <QDir>
#include <QFileInfo>
#include <QProcess>
#include <QUrl>

#include "OutsideProgram.hpp"

namespace mitcad {

void showFileInManager(const QString& path) {
  if (qEnvironmentVariableIntValue("MITCAD_TEST_LOG_URLS") != 0) {
    qInfo().noquote() << QStringLiteral("Show file (test, not opened): %1").arg(path);
    return;
  }
#if defined(Q_OS_WIN)
  QProcess explorer;
  explorer.setProgram(QStringLiteral("explorer.exe"));
  // Explorer reads `/select,"path"` its own way, not as quoted arguments.
  explorer.setNativeArguments(QStringLiteral("/select,\"%1\"").arg(QDir::toNativeSeparators(path)));
  // The user's environment, not MitCad's (mitcad#4099).
  if (startOutsideProgram(explorer)) {
    return;
  }
#elif defined(Q_OS_MACOS)
  if (startOutsideProgram(QStringLiteral("/usr/bin/open"), {QStringLiteral("-R"), path})) {
    return;
  }
#endif
  QDesktopServices::openUrl(QUrl::fromLocalFile(QFileInfo(path).absolutePath()));
}

} // namespace mitcad
