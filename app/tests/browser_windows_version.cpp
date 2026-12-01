// SPDX-License-Identifier: MIT
// Whether the web browser component's Chromium can start on a Windows
// (mitcad#2802, webbrowser/BrowserWindowsVersion.hpp): Windows' version as
// Chromium reads it from kernelbase.dll's version resource; it starts on
// Windows 10 and newer (Windows 11's files are 10.0 too), and not where the
// version reads older (CEF's start would end the process with a fatal check)
// or could not be read; a test's typed version read as typed.
#include "UnitTests.hpp"
#include "webbrowser/BrowserWindowsVersion.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_windows_version.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expression) check((expression), #expression, __LINE__)

namespace version = mitcad::browserwindows;

void parseTests() {
  const version::FileVersion eleven = version::parseVersion(QStringLiteral("10.0.26100.9974"));
  CHECK(eleven.read);
  CHECK(eleven.major == 10 && eleven.minor == 0 && eleven.build == 26100 && eleven.patch == 9974);
  CHECK(version::versionText(eleven) == QStringLiteral("10.0.26100.9974"));
  const version::FileVersion windows8 = version::parseVersion(QStringLiteral("6.2"));
  CHECK(windows8.read && windows8.major == 6 && windows8.minor == 2 && windows8.build == 0 && windows8.patch == 0);
  CHECK(!version::parseVersion(QString()).read);
  CHECK(!version::parseVersion(QStringLiteral("ten")).read);
  CHECK(!version::parseVersion(QStringLiteral("10.0.1.2.3")).read);
  CHECK(!version::parseVersion(QStringLiteral("10.70000")).read);
  CHECK(version::versionText(version::FileVersion{}) == QStringLiteral("unread"));
}

void startsTests() {
  // Windows 10 and 11 (both 10.0 in their files).
  CHECK(version::chromiumStarts(version::parseVersion(QStringLiteral("10.0.10240.16384"))));
  CHECK(version::chromiumStarts(version::parseVersion(QStringLiteral("10.0.22621.6060"))));
  CHECK(version::chromiumStarts(version::parseVersion(QStringLiteral("10.0.26300.1"))));
  // Older, as the reported machine's read (Windows 8 and 7, Vista, none).
  CHECK(!version::chromiumStarts(version::parseVersion(QStringLiteral("6.2.9200.16384"))));
  CHECK(!version::chromiumStarts(version::parseVersion(QStringLiteral("6.1.7601.0"))));
  CHECK(!version::chromiumStarts(version::parseVersion(QStringLiteral("6.0"))));
  CHECK(!version::chromiumStarts(version::parseVersion(QStringLiteral("0.0.0.0"))));
  // Unread: Chromium's own check of the read ends the process too.
  CHECK(!version::chromiumStarts(version::FileVersion{}));
}

} // namespace

int browserWindowsVersionTests() {
  parseTests();
  startsTests();
  return failures;
}
MITCAD_UNIT_TEST(browserWindowsVersionTests);
