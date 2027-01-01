// SPDX-License-Identifier: MIT
// How the 3D view puts its depth back within a frame (mitcad#8086, GitHub
// mitcad/Mitcad#2133, view/ViewportDepth.hpp): drawn with the reported driver,
// copied with any other.
#include "UnitTests.hpp"
#include "view/ViewportDepth.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "viewport_depth.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int viewportDepthTests() {
  const auto drawn = [](const char* version, const char* asked = "", bool onLinux = true) {
    return mitcad::viewportDepth(QString::fromLatin1(asked), QString::fromLatin1(version), onLinux).drawn;
  };
  // The reported driver, an older one, the next branch and a new one.
  CHECK(drawn("4.6.0 NVIDIA 470.256.02"));
  CHECK(drawn("4.5.0 NVIDIA 390.157"));
  CHECK(!drawn("4.6.0 NVIDIA 495.46"));
  CHECK(!drawn("4.6.0 NVIDIA 580.95.05"));
  // Another platform, other drivers, none named.
  CHECK(!drawn("4.6.0 NVIDIA 470.256.02", "", false));
  CHECK(!drawn("4.5 (Compatibility Profile) Mesa 25.0.7"));
  CHECK(!drawn(""));
  // The variable decides over the driver; another value does not.
  CHECK(!drawn("4.6.0 NVIDIA 470.256.02", "copied"));
  CHECK(drawn("4.5 (Compatibility Profile) Mesa 25.0.7", "Drawn"));
  CHECK(drawn("4.6.0 NVIDIA 470.256.02", "other"));
  CHECK(!mitcad::viewportDepth(QStringLiteral("other"), QString(), true).knownValue);
  return failures;
}
MITCAD_UNIT_TEST(viewportDepthTests);
