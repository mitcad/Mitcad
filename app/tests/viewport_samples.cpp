// SPDX-License-Identifier: MIT
// The 3D view's multisampling (mitcad#2874, view/ViewportSamples.hpp): four
// samples by default, none on Windows with Intel's OpenGL driver (GitHub
// mitcad/Mitcad#924: the window froze on a resize or maximize with them,
// never without), and MITCAD_VIEWPORT_AA deciding over both.
#include "UnitTests.hpp"
#include "view/ViewportSamples.hpp"

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "viewport_samples.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int viewportSamplesTests() {
  using namespace mitcad;
  failures = 0;

  const QString intelVendor = QStringLiteral("Intel");
  const QString intelRenderer = QStringLiteral("Intel(R) UHD Graphics 620");
  const QString nvidiaVendor = QStringLiteral("NVIDIA Corporation");
  const QString nvidiaRenderer = QStringLiteral("NVIDIA GeForce MX250/PCIe/SSE2");
  const QString mesaVendor = QStringLiteral("Mesa");
  const QString mesaRenderer = QStringLiteral("llvmpipe (LLVM 15.0.7, 256 bits)");

  // Which drivers are Intel's.
  CHECK(intelGraphics(intelVendor, intelRenderer));
  CHECK(intelGraphics(QStringLiteral("Intel Inc."), QStringLiteral("Intel(R) HD Graphics 630")));
  CHECK(intelGraphics(QStringLiteral("Microsoft Corporation"), QStringLiteral("D3D12 (Intel(R) UHD Graphics 620)")));
  CHECK(!intelGraphics(nvidiaVendor, nvidiaRenderer));
  CHECK(!intelGraphics(mesaVendor, mesaRenderer));
  CHECK(!intelGraphics(QString(), QString()));

  // Windows, Intel's driver: none, and the log says why.
  const ViewportSamples intel = viewportSamples(QString(), intelVendor, intelRenderer, true);
  CHECK(intel.samples == 0);
  CHECK(!intel.rayAntialiasing);
  CHECK(intel.knownValue);
  CHECK(intel.line.startsWith(QStringLiteral("Viewport MSAA off on Intel GPU (mitcad#2874)")));
  // Elsewhere four: another vendor, Mesa (the Windows VM's tests), or the
  // driver not yet known.
  CHECK(viewportSamples(QString(), nvidiaVendor, nvidiaRenderer, true).samples == 4);
  CHECK(viewportSamples(QString(), mesaVendor, mesaRenderer, true).samples == 4);
  CHECK(viewportSamples(QString(), QString(), QString(), true).samples == 4);
  CHECK(viewportSamples(QString(), QString(), QString(), true).line == QStringLiteral("Viewport MSAA 4 samples (default)"));
  // Intel on another platform keeps them: only the Windows driver froze.
  CHECK(viewportSamples(QString(), intelVendor, intelRenderer, false).samples == 4);

  // MITCAD_VIEWPORT_AA decides, on Intel too.
  const ViewportSamples forced = viewportSamples(QStringLiteral("msaa4"), intelVendor, intelRenderer, true);
  CHECK(forced.samples == 4);
  CHECK(forced.line == QStringLiteral("Viewport MSAA 4 samples (MITCAD_VIEWPORT_AA=msaa4)"));
  CHECK(viewportSamples(QStringLiteral("msaa2"), intelVendor, intelRenderer, true).samples == 2);
  CHECK(viewportSamples(QStringLiteral(" MSAA2 "), mesaVendor, mesaRenderer, true).samples == 2);
  const ViewportSamples off = viewportSamples(QStringLiteral("off"), nvidiaVendor, nvidiaRenderer, true);
  CHECK(off.samples == 0 && !off.rayAntialiasing);
  CHECK(off.line == QStringLiteral("Viewport MSAA off (MITCAD_VIEWPORT_AA=off)"));
  const ViewportSamples ray = viewportSamples(QStringLiteral("ray-aa"), mesaVendor, mesaRenderer, false);
  CHECK(ray.samples == 0 && ray.rayAntialiasing);

  // An unknown value: reported, the default kept (none on Intel's driver).
  const ViewportSamples unknownMesa = viewportSamples(QStringLiteral("msaa8"), mesaVendor, mesaRenderer, true);
  CHECK(!unknownMesa.knownValue && unknownMesa.samples == 4);
  const ViewportSamples unknownIntel = viewportSamples(QStringLiteral("msaa8"), intelVendor, intelRenderer, true);
  CHECK(!unknownIntel.knownValue && unknownIntel.samples == 0);

  return failures;
}

MITCAD_UNIT_TEST(viewportSamplesTests);
