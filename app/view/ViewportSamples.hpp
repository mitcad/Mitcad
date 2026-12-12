// SPDX-License-Identifier: MIT
//
// The 3D view's multisampling (OCCT's Graphic3d_RenderingParams::
// NbMsaaSamples), chosen once the view's OpenGL context names its driver
// (OcctViewer::attachGl, before the view's first frame, so that OCCT never
// makes its framebuffers with samples first).
//
// Four samples by default. On Windows with an Intel graphics driver none
// (mitcad#2874, GitHub mitcad/Mitcad#924): on computers with Intel UHD/HD
// 620 or 630 alone, MitCad 0.78.0 and later froze or left the window white
// as soon as the window was resized or maximized, with the processor idle
// (a wait in the driver). MITCAD_VIEWPORT_AA=off, which draws without
// samples, drew and never froze on the same computer, while
// MITCAD_DIAG_GL_FINISH and MITCAD_DIAG_NO_RESET_NOTIFICATION still froze.
//
// MITCAD_VIEWPORT_AA always decides when set: msaa4 or msaa2 brings the
// samples back on an Intel driver too, off and ray-aa draw without (ray-aa
// also sets OCCT's ray tracer's flag, which does not affect this raster
// view). Another value is reported and the default kept.
//
// Plain Qt Core, so that the decision is tested on every platform
// (app.unit, tests/viewport_samples.cpp).
#pragma once

#include <QString>

namespace mitcad {

// Whether the OpenGL driver is Intel's: GL_VENDOR "Intel" ("Intel Inc.",
// "Intel Open Source Technology Center"), or a renderer that names an Intel
// card ("Intel(R) UHD Graphics 620", "Mesa Intel(R) UHD Graphics 620",
// "D3D12 (Intel(R) UHD Graphics 620)").
inline bool intelGraphics(const QString& vendor, const QString& renderer) {
  return vendor.contains(QLatin1String("intel"), Qt::CaseInsensitive) ||
         renderer.contains(QLatin1String("intel"), Qt::CaseInsensitive);
}

struct ViewportSamples {
  // NbMsaaSamples.
  int samples = 4;
  // IsAntialiasingEnabled (MITCAD_VIEWPORT_AA=ray-aa).
  bool rayAntialiasing = false;
  // MITCAD_VIEWPORT_AA was unset, empty or one of its values.
  bool knownValue = true;
  // The session log's line: "Viewport MSAA off on Intel GPU (mitcad#2874)…".
  QString line;
};

// The samples for MITCAD_VIEWPORT_AA's value `aa` (empty when unset) and
// the driver's GL_VENDOR and GL_RENDERER; `windows` is the platform whose
// Intel driver froze (only there does an Intel driver drop the samples).
inline ViewportSamples viewportSamples(const QString& aa, const QString& vendor, const QString& renderer,
                                       bool windows) {
  ViewportSamples chosen;
  const QString value = aa.trimmed().toLower();
  if (value == QLatin1String("msaa4") || value == QLatin1String("msaa2")) {
    chosen.samples = value == QLatin1String("msaa4") ? 4 : 2;
    chosen.line = QStringLiteral("Viewport MSAA %1 samples (MITCAD_VIEWPORT_AA=%2)").arg(chosen.samples).arg(value);
    return chosen;
  }
  if (value == QLatin1String("off") || value == QLatin1String("ray-aa")) {
    chosen.samples = 0;
    chosen.rayAntialiasing = value == QLatin1String("ray-aa");
    chosen.line = QStringLiteral("Viewport MSAA off (MITCAD_VIEWPORT_AA=%1)").arg(value);
    return chosen;
  }
  chosen.knownValue = value.isEmpty();
  if (windows && intelGraphics(vendor, renderer)) {
    chosen.samples = 0;
    chosen.line = QStringLiteral("Viewport MSAA off on Intel GPU (mitcad#2874); MITCAD_VIEWPORT_AA=msaa4 turns it on");
    return chosen;
  }
  chosen.line = QStringLiteral("Viewport MSAA %1 samples (default)").arg(chosen.samples);
  return chosen;
}

} // namespace mitcad
