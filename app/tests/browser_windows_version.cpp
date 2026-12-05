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
#include <QStringList>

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

// An unread version and one older than Windows 10 are two refusals
// (mitcad#3346), each with its own words.
void startCheckTests() {
  using version::StartCheck;
  CHECK(version::startCheck(version::parseVersion(QStringLiteral("10.0.26100.9974"))) == StartCheck::Starts);
  CHECK(version::startCheck(version::parseVersion(QStringLiteral("10"))) == StartCheck::Starts);
  CHECK(version::startCheck(version::parseVersion(QStringLiteral("6.3.9600.0"))) == StartCheck::OlderThan10);
  CHECK(version::startCheck(version::parseVersion(QStringLiteral("0.0.0.0"))) == StartCheck::OlderThan10);
  CHECK(version::startCheck(version::FileVersion{}) == StartCheck::Unread);
  // The tests' "unread" (MITCAD_TEST_WEB_WINDOWS_VERSION) is the unread
  // refusal, not an old Windows.
  CHECK(version::startCheck(version::parseVersion(QStringLiteral("unread"))) == StartCheck::Unread);
}

// Each file tried, as the log says it.
void tryTextTests() {
  CHECK(version::tryText(QStringLiteral("kernelbase.dll"), version::parseVersion(QStringLiteral("10.0.22621.6060")),
                         0) == QStringLiteral("kernelbase.dll: 10.0.22621.6060"));
  CHECK(version::tryText(QStringLiteral("kernelbase.dll"), version::FileVersion{}, 1813) ==
        QStringLiteral("kernelbase.dll: unread (error 1813)"));
  CHECK(version::tryText(QStringLiteral("kernel32.dll"), version::FileVersion{}, 0) ==
        QStringLiteral("kernel32.dll: unread (error 0)"));
}

// A version read is kept for the run; an unread one is read again at the
// next try (mitcad#3346: a tutorial started again after a refusal reads
// anew), and kept from the first read on.
void cacheTests() {
  int calls = 0;
  version::VersionCache cache([&calls] {
    ++calls;
    version::VersionRead made;
    if (calls >= 3) {
      made.version = version::parseVersion(QStringLiteral("10.0.26100.1"));
      made.source = QStringLiteral("kernelbase.dll");
    }
    made.tries << QStringLiteral("try %1").arg(calls);
    return made;
  });
  bool fresh = false;
  CHECK(!cache.read(&fresh).version.read);
  CHECK(fresh);
  CHECK(!cache.read(&fresh).version.read);
  CHECK(fresh);
  CHECK(cache.reads() == 2);
  const version::VersionRead& read = cache.read(&fresh);
  CHECK(fresh);
  CHECK(read.version.read && read.version.build == 26100);
  CHECK(read.source == QStringLiteral("kernelbase.dll"));
  CHECK(read.tries == QStringList{QStringLiteral("try 3")});
  CHECK(cache.read(&fresh).version.read);
  CHECK(!fresh);
  CHECK(cache.read().version.read);
  CHECK(cache.reads() == 3);
  CHECK(calls == 3);

  // A version older than Windows 10 is a version read: kept too.
  int oldCalls = 0;
  version::VersionCache old([&oldCalls] {
    ++oldCalls;
    version::VersionRead made;
    made.version = version::parseVersion(QStringLiteral("6.2.9200.16384"));
    return made;
  });
  CHECK(version::startCheck(old.read().version) == version::StartCheck::OlderThan10);
  CHECK(version::startCheck(old.read().version) == version::StartCheck::OlderThan10);
  CHECK(old.reads() == 1);
  CHECK(oldCalls == 1);
}

} // namespace

int browserWindowsVersionTests() {
  parseTests();
  startsTests();
  startCheckTests();
  tryTextTests();
  cacheTests();
  return failures;
}
MITCAD_UNIT_TEST(browserWindowsVersionTests);
