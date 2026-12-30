// SPDX-License-Identifier: MIT
// The 3D view's multisampling (mitcad#2874, view/ViewportSamples.hpp): four
// samples by default, none on Windows with Intel's OpenGL driver (GitHub
// mitcad/Mitcad#924: the window froze on a resize or maximize with them,
// never without), and MITCAD_VIEWPORT_AA deciding over both. Preferences ›
// Graphics › Anti-aliasing (mitcad#5002): Auto keeps those choices, Off, 2x,
// 4x and 8x win over the default except on Windows with Intel's driver
// (mitcad#7299: a saved 4x left the window white there), the variable wins
// over the setting, and a number above the driver's GL_MAX_SAMPLES is lowered
// to what it allows.
#include "UnitTests.hpp"
#include "view/ViewportSamples.hpp"

#include <cstdio>
#include <initializer_list>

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

  // Preferences › Graphics › Anti-aliasing (mitcad#5002, GitHub
  // mitcad/Mitcad#1649).
  using AA = ViewportAntialiasing;
  // The ids kept in the settings, both ways.
  CHECK(viewportAntialiasingId(AA::Auto) == QStringLiteral("auto"));
  CHECK(viewportAntialiasingId(AA::Off) == QStringLiteral("off"));
  CHECK(viewportAntialiasingId(AA::Samples2) == QStringLiteral("2x"));
  CHECK(viewportAntialiasingId(AA::Samples4) == QStringLiteral("4x"));
  CHECK(viewportAntialiasingId(AA::Samples8) == QStringLiteral("8x"));
  for (const AA choice : {AA::Auto, AA::Off, AA::Samples2, AA::Samples4, AA::Samples8}) {
    CHECK(viewportAntialiasingFromId(viewportAntialiasingId(choice)) == choice);
  }
  CHECK(!viewportAntialiasingFromId(QStringLiteral("16x")).has_value());
  CHECK(!viewportAntialiasingFromId(QString()).has_value());

  // Auto keeps today's choices: four, none on Windows with Intel's driver,
  // whatever the driver's limit.
  CHECK(viewportSamples(QString(), intelVendor, intelRenderer, true, AA::Auto, 8).samples == 0);
  CHECK(viewportSamples(QString(), intelVendor, intelRenderer, true, AA::Auto, 8).line.startsWith(
      QStringLiteral("Viewport MSAA off on Intel GPU (mitcad#2874)")));
  CHECK(viewportSamples(QString(), nvidiaVendor, nvidiaRenderer, true, AA::Auto, 32).samples == 4);
  CHECK(viewportSamples(QString(), mesaVendor, mesaRenderer, false, AA::Auto, 4).line ==
        QStringLiteral("Viewport MSAA 4 samples (default)"));
  CHECK(viewportSamples(QString(), intelVendor, intelRenderer, false, AA::Auto, 16).samples == 4);

  // Windows with Intel's driver: a saved 2x, 4x or 8x draws without samples,
  // and the log says so (mitcad#7299, Intel HD Graphics 620 with 4x saved).
  const ViewportSamples intel4 = viewportSamples(QString(), intelVendor, QStringLiteral("Intel(R) HD Graphics 620"),
                                                 true, AA::Samples4, 16);
  CHECK(intel4.samples == 0 && !intel4.lowered && intel4.knownValue);
  CHECK(intel4.line == QStringLiteral("Viewport MSAA off on Intel GPU (mitcad#2874), Preferences' 4x is not used; "
                                      "MITCAD_VIEWPORT_AA=msaa4 turns it on"));
  CHECK(viewportSamples(QString(), intelVendor, intelRenderer, true, AA::Samples2, 16).samples == 0);
  CHECK(viewportSamples(QString(), intelVendor, intelRenderer, true, AA::Samples8, 16).samples == 0);
  CHECK(viewportSamples(QString(), intelVendor, intelRenderer, true, AA::Off, 16).line ==
        QStringLiteral("Viewport MSAA off (Preferences)"));
  // The variable still brings them back there.
  CHECK(viewportSamples(QStringLiteral("msaa4"), intelVendor, intelRenderer, true, AA::Samples4, 16).samples == 4);
  // Which drivers, as Preferences' row asks (disabled there).
  CHECK(viewportSamplesWithheld(intelVendor, intelRenderer, true));
  CHECK(!viewportSamplesWithheld(intelVendor, intelRenderer, false));
  CHECK(!viewportSamplesWithheld(nvidiaVendor, nvidiaRenderer, true));
  CHECK(!viewportSamplesWithheld(mesaVendor, mesaRenderer, true));
  // Elsewhere each explicit choice is drawn, and logged as Preferences'.
  CHECK(viewportSamples(QString(), intelVendor, intelRenderer, false, AA::Samples4, 16).line ==
        QStringLiteral("Viewport MSAA 4 samples (Preferences)"));
  CHECK(viewportSamples(QString(), nvidiaVendor, nvidiaRenderer, true, AA::Samples2, 32).samples == 2);
  CHECK(viewportSamples(QString(), nvidiaVendor, nvidiaRenderer, true, AA::Samples4, 32).samples == 4);
  CHECK(viewportSamples(QString(), nvidiaVendor, nvidiaRenderer, true, AA::Samples8, 32).line ==
        QStringLiteral("Viewport MSAA 8 samples (Preferences)"));
  // Off elsewhere: none, without the ray tracer's flag.
  const ViewportSamples prefOff = viewportSamples(QString(), nvidiaVendor, nvidiaRenderer, false, AA::Off, 32);
  CHECK(prefOff.samples == 0 && !prefOff.rayAntialiasing && !prefOff.lowered);
  CHECK(prefOff.line == QStringLiteral("Viewport MSAA off (Preferences)"));
  CHECK(viewportSamples(QString(), mesaVendor, mesaRenderer, false, AA::Samples2, 8).samples == 2);
  // Before the driver is known (no limit yet) the choice as it is.
  CHECK(viewportSamples(QString(), QString(), QString(), false, AA::Samples8, 0).samples == 8);

  // MITCAD_VIEWPORT_AA wins over the setting.
  CHECK(viewportSamples(QStringLiteral("off"), nvidiaVendor, nvidiaRenderer, true, AA::Samples8, 32).samples == 0);
  CHECK(viewportSamples(QStringLiteral("msaa2"), mesaVendor, mesaRenderer, false, AA::Samples4, 8).samples == 2);
  CHECK(viewportSamples(QStringLiteral("msaa4"), intelVendor, intelRenderer, true, AA::Off, 8).line ==
        QStringLiteral("Viewport MSAA 4 samples (MITCAD_VIEWPORT_AA=msaa4)"));
  // An unknown value: reported, the setting decides (not on Windows with
  // Intel's driver).
  const ViewportSamples unknownPref =
      viewportSamples(QStringLiteral("msaa8"), nvidiaVendor, nvidiaRenderer, true, AA::Samples2, 8);
  CHECK(!unknownPref.knownValue && unknownPref.samples == 2);
  const ViewportSamples unknownIntelPref =
      viewportSamples(QStringLiteral("msaa8"), intelVendor, intelRenderer, true, AA::Samples4, 8);
  CHECK(!unknownIntelPref.knownValue && unknownIntelPref.samples == 0);
  // Which values decide, and what the row shows for them.
  CHECK(viewportAaVariableDecides(QStringLiteral(" MSAA4 ")));
  CHECK(viewportAaVariableDecides(QStringLiteral("ray-aa")));
  CHECK(!viewportAaVariableDecides(QString()));
  CHECK(!viewportAaVariableDecides(QStringLiteral("msaa8")));
  CHECK(viewportAntialiasingOfVariable(QStringLiteral("msaa4")) == AA::Samples4);
  CHECK(viewportAntialiasingOfVariable(QStringLiteral("msaa2")) == AA::Samples2);
  CHECK(viewportAntialiasingOfVariable(QStringLiteral("off")) == AA::Off);
  CHECK(viewportAntialiasingOfVariable(QStringLiteral("ray-aa")) == AA::Off);
  CHECK(viewportAntialiasingOfVariable(QStringLiteral("msaa8")) == AA::Auto);

  // MITCAD_VIEWPORT_SCALE (mitcad#7624): a value at which the view would draw
  // nothing, or not what was asked, is refused.
  CHECK(viewportScale(QStringLiteral("0.5")) == 0.5F);
  for (const char* refused : {"0", "-1", "2", "nan", "half"}) {
    CHECK(!viewportScale(QString::fromLatin1(refused)).has_value());
  }

  // 8x within the driver's limit: the most of 8, 4 and 2 it allows, and the
  // log says so.
  CHECK(allowedViewportSamples(8, 16) == 8);
  CHECK(allowedViewportSamples(8, 8) == 8);
  CHECK(allowedViewportSamples(8, 6) == 4);
  CHECK(allowedViewportSamples(8, 4) == 4);
  CHECK(allowedViewportSamples(4, 2) == 2);
  CHECK(allowedViewportSamples(2, 1) == 0);
  CHECK(allowedViewportSamples(0, 8) == 0);
  CHECK(allowedViewportSamples(8, 0) == 8);
  const ViewportSamples lowered = viewportSamples(QString(), mesaVendor, mesaRenderer, false, AA::Samples8, 4);
  CHECK(lowered.samples == 4 && lowered.lowered);
  CHECK(lowered.line == QStringLiteral("Viewport MSAA 4 samples (Preferences: 8 asked, the driver allows at most 4)"));
  const ViewportSamples none = viewportSamples(QString(), mesaVendor, mesaRenderer, false, AA::Samples2, 1);
  CHECK(none.samples == 0 && none.lowered);
  CHECK(none.line == QStringLiteral("Viewport MSAA off (Preferences: 2 asked, the driver allows at most 1)"));

  return failures;
}

MITCAD_UNIT_TEST(viewportSamplesTests);
