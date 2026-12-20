// SPDX-License-Identifier: MIT
// Insert from Library's attribution (mitcad#5612, files/LibraryAttribution.hpp):
// it names the library's homepage when the manifest has one, else the
// address the library was got from when that is on the web or a server,
// and never a folder of this computer. A library fetched from a folder
// read "by unknown authors, MIT, /home/…/library": the folder's path.
#include "UnitTests.hpp"
#include "files/LibraryAttribution.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "library_attribution.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::libraryAttributionAddress;

QString address(const char* homepage, const char* url) {
  return libraryAttributionAddress(QString::fromUtf8(homepage), QString::fromUtf8(url));
}

} // namespace

int libraryAttributionTests() {
  failures = 0;
  // The homepage first, whatever the library was got from.
  CHECK(address("https://example.org/bins", "/home/someone/library") == QLatin1String("https://example.org/bins"));
  CHECK(address(" https://example.org/bins ", "https://git.example.org/bins.git") ==
        QLatin1String("https://example.org/bins"));
  // Without one, an address on the web or a server.
  CHECK(address("", "https://git.example.org/bins.git") == QLatin1String("https://git.example.org/bins.git"));
  CHECK(address("", "http://git.example.org/bins.git") == QLatin1String("http://git.example.org/bins.git"));
  CHECK(address("", "ssh://git@git.example.org/bins.git") == QLatin1String("ssh://git@git.example.org/bins.git"));
  CHECK(address("", "git@git.example.org:team/bins.git") == QLatin1String("git@git.example.org:team/bins.git"));
  // A folder of this computer: nothing (the reported case: a library made
  // with `mitcad-cli library init` in a folder and fetched from it).
  CHECK(address("", "/home/someone/look/gridfinity-review/library").isEmpty());
  CHECK(address("", "C:/Users/someone/library").isEmpty());
  CHECK(address("", "C:\\Users\\someone\\library").isEmpty());
  CHECK(address("", "\\\\server\\share\\library").isEmpty());
  CHECK(address("", "file:///home/someone/library").isEmpty());
  CHECK(address("", "library").isEmpty());
  CHECK(address("", "../library").isEmpty());
  CHECK(address("", "").isEmpty());
  CHECK(address("  ", "  ").isEmpty());
  return failures;
}

MITCAD_UNIT_TEST(libraryAttributionTests);
