// SPDX-License-Identifier: MIT
// Whether the web browser component's Chromium can start on this Windows
// (mitcad#2802): see BrowserWindowsVersion.hpp.
#include "BrowserWindowsVersion.hpp"

#include <vector>

#include <QDebug>
#include <QStringList>
#include <QtGlobal>
#include <QtLogging>

#ifdef Q_OS_WIN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace mitcad::browserwindows {
namespace {

#ifdef Q_OS_WIN
// A file's version as FileVersionInfoWin reads it: GetFileVersionInfoW with
// the name as given (a bare name searched as Windows searches for a DLL),
// the fixed part's file version.
FileVersion readFileVersion(const wchar_t* name) {
  FileVersion version;
  DWORD handle = 0;
  const DWORD size = GetFileVersionInfoSizeW(name, &handle);
  if (size == 0) {
    return version;
  }
  std::vector<unsigned char> data(size, 0);
  if (!GetFileVersionInfoW(name, handle, size, data.data())) {
    return version;
  }
  void* fixed = nullptr;
  UINT length = 0;
  if (!VerQueryValueW(data.data(), L"\\", &fixed, &length) || fixed == nullptr ||
      length < sizeof(VS_FIXEDFILEINFO)) {
    return version;
  }
  const auto* info = static_cast<const VS_FIXEDFILEINFO*>(fixed);
  version.read = true;
  version.major = HIWORD(info->dwFileVersionMS);
  version.minor = LOWORD(info->dwFileVersionMS);
  version.build = HIWORD(info->dwFileVersionLS);
  version.patch = LOWORD(info->dwFileVersionLS);
  return version;
}
#endif

FileVersion readWindowsVersion() {
  const QString given = qEnvironmentVariable("MITCAD_TEST_WEB_WINDOWS_VERSION");
  if (!given.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Component browser: Windows' version for a test "
                                        "(MITCAD_TEST_WEB_WINDOWS_VERSION): %1")
                             .arg(given);
    return parseVersion(given);
  }
#ifdef Q_OS_WIN
  // kernelbase.dll first; kernel32.dll where it is not loaded (Chromium's
  // order).
  const FileVersion version = readFileVersion(L"kernelbase.dll");
  return version.read ? version : readFileVersion(L"kernel32.dll");
#else
  return FileVersion{};
#endif
}

} // namespace

bool chromiumStarts(const FileVersion& version) { return version.read && version.major >= 10; }

QString versionText(const FileVersion& version) {
  if (!version.read) {
    return QStringLiteral("unread");
  }
  return QStringLiteral("%1.%2.%3.%4").arg(version.major).arg(version.minor).arg(version.build).arg(version.patch);
}

FileVersion parseVersion(const QString& text) {
  const QStringList parts = text.trimmed().split(QLatin1Char('.'));
  if (parts.isEmpty() || parts.size() > 4) {
    return FileVersion{};
  }
  int numbers[4] = {0, 0, 0, 0};
  for (qsizetype index = 0; index < parts.size(); ++index) {
    bool ok = false;
    const int number = parts.at(index).toInt(&ok);
    if (!ok || number < 0 || number > 0xffff) {
      return FileVersion{};
    }
    numbers[index] = number;
  }
  FileVersion version;
  version.read = true;
  version.major = numbers[0];
  version.minor = numbers[1];
  version.build = numbers[2];
  version.patch = numbers[3];
  return version;
}

FileVersion chromiumWindowsVersion() {
  static const FileVersion version = readWindowsVersion();
  return version;
}

bool browserMayStart() {
#ifdef Q_OS_WIN
  static const bool may = [] {
    const FileVersion version = chromiumWindowsVersion();
    const bool starts = chromiumStarts(version);
    if (starts) {
      qInfo().noquote() << QStringLiteral("Component browser: Windows' version as Chromium reads it: %1")
                               .arg(versionText(version));
    } else {
      qWarning().noquote() << QStringLiteral("Component browser: not started: Windows' version as Chromium reads "
                                             "it (kernelbase.dll's version resource) is %1, older than Windows "
                                             "10, where CEF's start ends the process (mitcad#2802)")
                                  .arg(versionText(version));
    }
    return starts;
  }();
  return may;
#else
  return true;
#endif
}

} // namespace mitcad::browserwindows
