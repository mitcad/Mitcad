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
// GetUniversalApiContractVersion). MitCad reads the same resource the same
// way in its own process first, and does not start CEF where Chromium would
// end it; the rest of MitCad goes on.

#include <QString>

namespace mitcad::browserwindows {

// A file version as its version resource gives it (VS_FIXEDFILEINFO).
struct FileVersion {
  bool read = false; // false: neither file's version could be read
  int major = 0;
  int minor = 0;
  int build = 0;
  int patch = 0;
};

// Whether Chromium starts with `version` as Windows' own: read, and Windows
// 10 or newer (major 10 and up; Windows 11 is 10 too).
bool chromiumStarts(const FileVersion& version);

// "10.0.26100.1" or "unread", for the log.
QString versionText(const FileVersion& version);

// "10.0.26100.1" (four numbers or fewer, as typed for a test) as a version;
// unread when it is not one.
FileVersion parseVersion(const QString& text);

// Windows' version as Chromium reads it in this process, read once; unread
// on other systems. MITCAD_TEST_WEB_WINDOWS_VERSION replaces it
// ("6.2.9200.16384"), for the test of the refusal.
FileVersion chromiumWindowsVersion();

// Whether the web browser may start in this process: on Windows only where
// chromiumStarts (logged once: the version read, or why not); always
// elsewhere.
bool browserMayStart();

} // namespace mitcad::browserwindows
