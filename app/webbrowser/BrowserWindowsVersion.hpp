// SPDX-License-Identifier: MIT
#pragma once

// Whether the web browser component's Chromium can start on this Windows
// (mitcad#2802, GitHub mitcad/Mitcad#867). Chromium takes Windows' version
// from kernelbase.dll's version resource, read by its bare name (else
// kernel32.dll's; base::win::OSInfo::Kernel32BaseVersion), so that a
// compatibility mode cannot change it. When that reads older than Windows
// 10, CefInitialize ends the whole process with a fatal check: the browser
// process works out its client hints' platform version, whose code for
// Windows 10 before version 1809 knows no older Windows (CEF 156's
// GetUniversalApiContractVersion). When neither file's version can be read,
// Chromium's own check of the read ends the process too. MitCad reads the
// same resource the same way in its own process first, and does not start
// CEF where Chromium would end it; the rest of MitCad goes on.
//
// A version that could not be read and one that reads older than Windows
// 10 are two refusals (mitcad#3346): each has its own words and log, and
// the log says which file gave the version or why each could not be read,
// beside the system folder's own file, the program that started MitCad and
// the compatibility layers Windows applies to it (mitcad#3504), the
// program, its working folder and whether it runs elevated, so that a run
// started one way (the installer's last page, a shortcut, for all users or
// just for one) can be compared with another. A version that was read is kept for the run; an unread one
// is read again at the next start of the browser, as Chromium has read
// nothing yet then (CEF did not start).

#include <functional>

#include <QString>
#include <QStringList>

namespace mitcad::browserwindows {

// A file version as its version resource gives it (VS_FIXEDFILEINFO).
struct FileVersion {
  bool read = false; // false: neither file's version could be read
  int major = 0;
  int minor = 0;
  int build = 0;
  int patch = 0;
};

// Whether Chromium starts with a version as Windows' own (mitcad#3346).
enum class StartCheck {
  Starts,     // read, Windows 10 or newer (major 10 and up; Windows 11 is 10 too)
  Unread,     // neither file's version could be read
  OlderThan10 // read, and older than Windows 10
};

StartCheck startCheck(const FileVersion& version);

// Whether Chromium starts with `version` as Windows' own: startCheck's
// Starts.
bool chromiumStarts(const FileVersion& version);

// "10.0.26100.1" or "unread", for the log.
QString versionText(const FileVersion& version);

// "10.0.26100.1" (four numbers or fewer, as typed for a test) as a version;
// unread when it is not one ("unread" for a test of that refusal).
FileVersion parseVersion(const QString& text);

// How Windows' version was read (mitcad#3346), for the log.
struct VersionRead {
  FileVersion version;
  // The file whose version it is ("kernelbase.dll", "kernel32.dll"), the
  // test's variable's name, or empty when unread.
  QString source;
  // Each file tried, in order, with what it gave ("kernelbase.dll: unread
  // (error 1813)").
  QStringList tries;
  // Where the run is (the system folder's own kernelbase.dll and its
  // version, the loaded one's path, the program that started this one,
  // the compatibility layers, the program, its working folder, whether
  // elevated); Windows only.
  QStringList context;
};

// One try for the log: "kernelbase.dll: 10.0.26100.1", or "kernelbase.dll:
// unread (error 2)" (the system's error code; 0 when there was none, as
// for a resource without its fixed part).
QString tryText(const QString& name, const FileVersion& version, unsigned long error);

// A read kept once its version was read; while unread, the next read()
// reads again (mitcad#3346).
class VersionCache {
public:
  explicit VersionCache(std::function<VersionRead()> reader);
  // The kept read, or a new one; `fresh` (when given) says which.
  const VersionRead& read(bool* fresh = nullptr);
  // How many times the reader ran.
  int reads() const { return m_reads; }

private:
  std::function<VersionRead()> m_reader;
  VersionRead m_read;
  bool m_kept = false;
  int m_reads = 0;
};

// Windows' version as Chromium reads it in this process (kept once read;
// see VersionCache); unread on other systems. MITCAD_TEST_WEB_WINDOWS_VERSION
// replaces it ("6.2.9200.16384", or "unread"), for the tests of the
// refusals.
VersionRead chromiumWindowsVersionRead();
FileVersion chromiumWindowsVersion();

// Whether the web browser may start in this process: on Windows
// startCheck of the version read (logged at each read: the version and its
// source, or why not, and where the run is); always Starts elsewhere.
StartCheck browserStartCheck();
bool browserMayStart();

} // namespace mitcad::browserwindows
