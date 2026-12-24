// SPDX-License-Identifier: MIT
// Whether the web browser component's Chromium can start on this Windows
// (mitcad#2802, mitcad#3346): see BrowserWindowsVersion.hpp.
#include "BrowserWindowsVersion.hpp"

#include <initializer_list>
#include <string>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QDebug>
#include <QDir>
#include <QStringList>
#include <QtGlobal>
#include <QtLogging>

#ifdef Q_OS_WIN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
// After windows.h: the process snapshot of parentProgram (mitcad#3504).
#include <tlhelp32.h>
#endif

namespace mitcad::browserwindows {
namespace {

const char* const kTestVariable = "MITCAD_TEST_WEB_WINDOWS_VERSION";

#ifdef Q_OS_WIN
// A file's version as FileVersionInfoWin reads it: GetFileVersionInfoW with
// the name as given (a bare name searched as Windows searches for a DLL),
// the fixed part's file version. `error`: the system's error code where it
// could not be read (0 for a resource without its fixed part).
FileVersion readFileVersion(const wchar_t* name, unsigned long* error) {
  FileVersion version;
  *error = 0;
  DWORD handle = 0;
  SetLastError(ERROR_SUCCESS);
  const DWORD size = GetFileVersionInfoSizeW(name, &handle);
  if (size == 0) {
    *error = GetLastError();
    return version;
  }
  std::vector<unsigned char> data(size, 0);
  SetLastError(ERROR_SUCCESS);
  if (!GetFileVersionInfoW(name, handle, size, data.data())) {
    *error = GetLastError();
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

// The system folder's own copy of a file (C:\Windows\System32\…), or empty.
QString systemFile(const QString& name) {
  wchar_t folder[MAX_PATH + 1] = {};
  const UINT length = GetSystemDirectoryW(folder, MAX_PATH);
  if (length == 0 || length > MAX_PATH) {
    return QString();
  }
  return QDir::toNativeSeparators(
      QDir(QString::fromWCharArray(folder, static_cast<qsizetype>(length))).filePath(name));
}

// Where a module loaded in this process comes from, or empty when it is not
// loaded.
QString loadedModulePath(const wchar_t* name) {
  const HMODULE module = GetModuleHandleW(name);
  if (module == nullptr) {
    return QString();
  }
  std::vector<wchar_t> path(32768, L'\0');
  const DWORD length = GetModuleFileNameW(module, path.data(), static_cast<DWORD>(path.size()));
  if (length == 0 || length >= path.size()) {
    return QString();
  }
  return QString::fromWCharArray(path.data(), static_cast<qsizetype>(length));
}

// "yes", "no", or "unknown": whether this process runs elevated.
QString elevatedText() {
  HANDLE token = nullptr;
  if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) {
    return QStringLiteral("unknown");
  }
  TOKEN_ELEVATION elevation{};
  DWORD size = 0;
  const BOOL known = GetTokenInformation(token, TokenElevation, &elevation, sizeof(elevation), &size);
  CloseHandle(token);
  if (!known) {
    return QStringLiteral("unknown");
  }
  return elevation.TokenIsElevated != 0 ? QStringLiteral("yes") : QStringLiteral("no");
}

// The program that started this one (mitcad#3504): the installer (its last
// page's Run), explorer.exe (a shortcut, or the elevated installer's start
// through the shell), a terminal; "unknown" where it cannot be told.
QString parentProgram() {
  const DWORD self = GetCurrentProcessId();
  HANDLE snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
  if (snapshot == INVALID_HANDLE_VALUE) {
    return QStringLiteral("unknown");
  }
  PROCESSENTRY32W entry{};
  entry.dwSize = sizeof(entry);
  DWORD parent = 0;
  bool found = false;
  for (BOOL more = Process32FirstW(snapshot, &entry); more; more = Process32NextW(snapshot, &entry)) {
    if (entry.th32ProcessID == self) {
      parent = entry.th32ParentProcessID;
      found = true;
      break;
    }
  }
  CloseHandle(snapshot);
  if (!found) {
    return QStringLiteral("unknown");
  }
  HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, parent);
  if (process == nullptr) {
    // Ended already (an installer's last page closes), or not ours to ask.
    return QStringLiteral("process %1, ended or not readable").arg(parent);
  }
  std::vector<wchar_t> path(32768, L'\0');
  DWORD length = static_cast<DWORD>(path.size());
  const BOOL named = QueryFullProcessImageNameW(process, 0, path.data(), &length);
  CloseHandle(process);
  if (!named || length == 0) {
    return QStringLiteral("process %1, not readable").arg(parent);
  }
  return QString::fromWCharArray(path.data(), static_cast<qsizetype>(length));
}

// The compatibility layers Windows applies to this program (mitcad#3504):
// the environment's (__COMPAT_LAYER, which a program started by an
// installer can inherit) and those recorded for the program's own path, the
// user's and the computer's (the Compatibility tab, or the Program
// Compatibility Assistant, under AppCompatFlags\Layers). Each path of an
// installation has its own, so the two scopes can differ.
QString compatibilityLayers() {
  QStringList found;
  const QString given = qEnvironmentVariable("__COMPAT_LAYER").trimmed();
  if (!given.isEmpty()) {
    found << QStringLiteral("environment %1").arg(given);
  }
  const std::wstring program = QDir::toNativeSeparators(QCoreApplication::applicationFilePath()).toStdWString();
  const wchar_t* const key = L"Software\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Layers";
  const std::pair<HKEY, const char*> roots[] = {{HKEY_CURRENT_USER, "user"}, {HKEY_LOCAL_MACHINE, "computer"}};
  for (const auto& [root, whose] : roots) {
    std::vector<wchar_t> data(2048, L'\0');
    DWORD size = static_cast<DWORD>(data.size() * sizeof(wchar_t));
    if (RegGetValueW(root, key, program.c_str(), RRF_RT_REG_SZ, nullptr, data.data(), &size) == ERROR_SUCCESS) {
      const QString layers = QString::fromWCharArray(data.data()).trimmed();
      if (!layers.isEmpty()) {
        found << QStringLiteral("%1 %2").arg(QString::fromLatin1(whose), layers);
      }
    }
  }
  return found.isEmpty() ? QStringLiteral("none") : found.join(QStringLiteral(", "));
}

// Where the run is, for comparing one start with another (mitcad#3346).
QStringList runContext() {
  QStringList context;
  const QString systemPath = systemFile(QStringLiteral("kernelbase.dll"));
  if (systemPath.isEmpty()) {
    context << QStringLiteral("the system folder is not known");
  } else {
    unsigned long error = 0;
    const std::wstring path = systemPath.toStdWString();
    const FileVersion version = readFileVersion(path.c_str(), &error);
    context << QStringLiteral("system file ") + tryText(systemPath, version, error);
  }
  const QString loaded = loadedModulePath(L"kernelbase.dll");
  context << (loaded.isEmpty() ? QStringLiteral("kernelbase.dll not loaded")
                               : QStringLiteral("kernelbase.dll loaded from %1").arg(loaded));
  // How it was started (mitcad#3504): before the program, so that the line
  // still ends with the program, its working folder and its elevation.
  context << QStringLiteral("started by %1").arg(QDir::toNativeSeparators(parentProgram()));
  context << QStringLiteral("compatibility layers %1").arg(compatibilityLayers());
  context << QStringLiteral("program %1").arg(QDir::toNativeSeparators(QCoreApplication::applicationFilePath()));
  context << QStringLiteral("working folder %1").arg(QDir::toNativeSeparators(QDir::currentPath()));
  context << QStringLiteral("elevated %1").arg(elevatedText());
  return context;
}
#endif

VersionRead readWindowsVersion() {
  VersionRead result;
  const QString given = qEnvironmentVariable(kTestVariable);
  if (!given.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Component browser: Windows' version for a test "
                                        "(MITCAD_TEST_WEB_WINDOWS_VERSION): %1")
                             .arg(given);
    result.version = parseVersion(given);
    if (result.version.read) {
      result.source = QString::fromLatin1(kTestVariable);
    }
    result.tries << QStringLiteral("%1: %2").arg(QString::fromLatin1(kTestVariable), versionText(result.version));
  } else {
#ifdef Q_OS_WIN
    // kernelbase.dll first; kernel32.dll where it cannot be read (Chromium's
    // order).
    for (const wchar_t* name : {L"kernelbase.dll", L"kernel32.dll"}) {
      unsigned long error = 0;
      const FileVersion version = readFileVersion(name, &error);
      result.tries << tryText(QString::fromWCharArray(name), version, error);
      if (version.read) {
        result.version = version;
        result.source = QString::fromWCharArray(name);
        break;
      }
    }
#endif
  }
#ifdef Q_OS_WIN
  result.context = runContext();
#endif
  return result;
}

#ifdef Q_OS_WIN
void logRead(const VersionRead& read) {
  switch (startCheck(read.version)) {
  case StartCheck::Starts:
    qInfo().noquote() << QStringLiteral("Component browser: Windows' version as Chromium reads it: %1")
                             .arg(versionText(read.version));
    break;
  case StartCheck::OlderThan10:
    qWarning().noquote() << QStringLiteral("Component browser: not started: Windows' version as Chromium reads "
                                           "it (kernelbase.dll's version resource) is %1, older than Windows "
                                           "10, where CEF's start ends the process (mitcad#2802)")
                                .arg(versionText(read.version));
    break;
  case StartCheck::Unread:
    qWarning().noquote() << QStringLiteral("Component browser: not started: Windows' version as Chromium reads "
                                           "it (kernelbase.dll's or kernel32.dll's version resource) could not "
                                           "be read, where Chromium's own check of the read ends the process; "
                                           "read again at the next start (mitcad#3346)");
    break;
  }
  qInfo().noquote() << QStringLiteral("Component browser: Windows' version from %1 (%2)")
                           .arg(read.source.isEmpty() ? QStringLiteral("no file") : read.source,
                                read.tries.join(QStringLiteral("; ")));
  qInfo().noquote() << QStringLiteral("Component browser: run: %1").arg(read.context.join(QStringLiteral("; ")));
}
#endif

// The run's read: kept once read, logged at each read (Windows).
VersionRead currentRead() {
  static VersionCache cache(readWindowsVersion);
  bool fresh = false;
  const VersionRead& read = cache.read(&fresh);
#ifdef Q_OS_WIN
  if (fresh) {
    logRead(read);
  }
#endif
  return read;
}

} // namespace

StartCheck startCheck(const FileVersion& version) {
  if (!version.read) {
    return StartCheck::Unread;
  }
  return version.major >= 10 ? StartCheck::Starts : StartCheck::OlderThan10;
}

bool chromiumStarts(const FileVersion& version) { return startCheck(version) == StartCheck::Starts; }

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

QString tryText(const QString& name, const FileVersion& version, unsigned long error) {
  if (version.read) {
    return QStringLiteral("%1: %2").arg(name, versionText(version));
  }
  return QStringLiteral("%1: unread (error %2)").arg(name).arg(error);
}

VersionCache::VersionCache(std::function<VersionRead()> reader) : m_reader(std::move(reader)) {}

const VersionRead& VersionCache::read(bool* fresh) {
  const bool again = !m_kept;
  if (again) {
    m_read = m_reader();
    ++m_reads;
    m_kept = m_read.version.read;
  }
  if (fresh != nullptr) {
    *fresh = again;
  }
  return m_read;
}

VersionRead chromiumWindowsVersionRead() { return currentRead(); }

FileVersion chromiumWindowsVersion() { return currentRead().version; }

StartCheck browserStartCheck() {
#ifdef Q_OS_WIN
  return startCheck(currentRead().version);
#else
  return StartCheck::Starts;
#endif
}

bool browserMayStart() { return browserStartCheck() == StartCheck::Starts; }

} // namespace mitcad::browserwindows
