// SPDX-License-Identifier: MIT
//
// The 3D view's multisampling (OCCT's Graphic3d_RenderingParams::
// NbMsaaSamples), chosen once the view's OpenGL context names its driver
// (OcctViewer::attachGl, before the view's first frame, so that OCCT never
// makes its framebuffers with samples first).
//
// Auto (the default) gives four samples. On Windows with an Intel graphics
// driver none (mitcad#2874, GitHub mitcad/Mitcad#924): on computers with
// Intel UHD/HD 620 or 630 alone, MitCad 0.78.0 and later froze or left the
// window white as soon as the window was resized or maximized, with the
// processor idle (a wait in the driver). MITCAD_VIEWPORT_AA=off, which
// draws without samples, drew and never froze on the same computer, while
// MITCAD_DIAG_GL_FINISH and MITCAD_DIAG_NO_RESET_NOTIFICATION still froze.
//
// Preferences › Graphics › Anti-aliasing (mitcad#5002, GitHub
// mitcad/Mitcad#1649; view/ViewportAntialiasingPreference.hpp) chooses
// otherwise: Off, 2x, 4x or 8x win over Auto's choice; a number of samples
// above the driver's GL_MAX_SAMPLES is lowered to the most it allows (2, 4
// or 8), and the log says so.
//
// Not on Windows with an Intel driver (mitcad#7299): there a saved 2x, 4x or
// 8x draws without samples too, and the log and the row say so. From 0.94.0
// to 0.97.0 it won there as well, and a computer with Intel HD 620 and 4x
// saved started maximized with a white window. Dropping the samples only
// while the size changes is no way out: 0.81.0 to 0.86.0 did just that
// (view/LiveResize.hpp, mitcad#2967) and left the same computers' windows
// white after the first resize, until 0.87.0 kept them and froze again.
// Without samples throughout (0.88.0) the window drew on them.
//
// MITCAD_VIEWPORT_AA always decides when set, over Preferences too: msaa4
// or msaa2 brings the samples back on an Intel driver too, off and ray-aa
// draw without (ray-aa also sets OCCT's ray tracer's flag, which does not
// affect this raster view). Another value is reported and Preferences'
// choice (Auto: the default) kept.
//
// Plain Qt Core, so that the decision is tested on every platform
// (app.unit, tests/viewport_samples.cpp).
#pragma once

#include <initializer_list>
#include <optional>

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

// Whether a driver gets no samples unless MITCAD_VIEWPORT_AA asks for them,
// whatever Preferences' Anti-aliasing says (mitcad#2874, mitcad#7299):
// Intel's on Windows (`windows`). The Anti-aliasing row then shows Off and is
// disabled.
inline bool viewportSamplesWithheld(const QString& vendor, const QString& renderer, bool windows) {
  return windows && intelGraphics(vendor, renderer);
}

// Preferences › Graphics › Anti-aliasing (mitcad#5002), in the row's order.
enum class ViewportAntialiasing { Auto, Off, Samples2, Samples4, Samples8 };

// The id kept in the settings ("view/viewportAntialiasing") and logged:
// "auto", "off", "2x", "4x", "8x".
inline QString viewportAntialiasingId(ViewportAntialiasing choice) {
  switch (choice) {
  case ViewportAntialiasing::Auto:
    break;
  case ViewportAntialiasing::Off:
    return QStringLiteral("off");
  case ViewportAntialiasing::Samples2:
    return QStringLiteral("2x");
  case ViewportAntialiasing::Samples4:
    return QStringLiteral("4x");
  case ViewportAntialiasing::Samples8:
    return QStringLiteral("8x");
  }
  return QStringLiteral("auto");
}

// The choice of an id; nullopt for another.
inline std::optional<ViewportAntialiasing> viewportAntialiasingFromId(const QString& id) {
  for (const ViewportAntialiasing choice :
       {ViewportAntialiasing::Auto, ViewportAntialiasing::Off, ViewportAntialiasing::Samples2,
        ViewportAntialiasing::Samples4, ViewportAntialiasing::Samples8}) {
    if (id == viewportAntialiasingId(choice)) {
      return choice;
    }
  }
  return std::nullopt;
}

// The samples an explicit choice asks for (Off none); -1 for Auto.
inline int viewportAntialiasingSamples(ViewportAntialiasing choice) {
  switch (choice) {
  case ViewportAntialiasing::Auto:
    break;
  case ViewportAntialiasing::Off:
    return 0;
  case ViewportAntialiasing::Samples2:
    return 2;
  case ViewportAntialiasing::Samples4:
    return 4;
  case ViewportAntialiasing::Samples8:
    return 8;
  }
  return -1;
}

// The samples of `requested` (2, 4 or 8) a driver whose GL_MAX_SAMPLES is
// `maxSamples` allows: the most of 8, 4 and 2 within both, none below 2;
// `requested` itself while the limit is not known (0).
inline int allowedViewportSamples(int requested, int maxSamples) {
  if (requested <= 0) {
    return 0;
  }
  if (maxSamples <= 0) {
    return requested;
  }
  for (const int samples : {8, 4, 2}) {
    if (samples <= requested && samples <= maxSamples) {
      return samples;
    }
  }
  return 0;
}

// Whether MITCAD_VIEWPORT_AA's value `aa` decides (one of its values): the
// Anti-aliasing row then shows it and is disabled.
inline bool viewportAaVariableDecides(const QString& aa) {
  const QString value = aa.trimmed().toLower();
  return value == QLatin1String("msaa4") || value == QLatin1String("msaa2") || value == QLatin1String("off") ||
         value == QLatin1String("ray-aa");
}

// The Anti-aliasing row's choice that shows MITCAD_VIEWPORT_AA's value
// (msaa4 4x, msaa2 2x, off and ray-aa Off); Auto for another.
inline ViewportAntialiasing viewportAntialiasingOfVariable(const QString& aa) {
  const QString value = aa.trimmed().toLower();
  if (value == QLatin1String("msaa4")) {
    return ViewportAntialiasing::Samples4;
  }
  if (value == QLatin1String("msaa2")) {
    return ViewportAntialiasing::Samples2;
  }
  if (value == QLatin1String("off") || value == QLatin1String("ray-aa")) {
    return ViewportAntialiasing::Off;
  }
  return ViewportAntialiasing::Auto;
}

struct ViewportSamples {
  // NbMsaaSamples.
  int samples = 4;
  // IsAntialiasingEnabled (MITCAD_VIEWPORT_AA=ray-aa).
  bool rayAntialiasing = false;
  // MITCAD_VIEWPORT_AA was unset, empty or one of its values.
  bool knownValue = true;
  // Preferences' explicit choice was lowered to the driver's limit.
  bool lowered = false;
  // The session log's line: "Viewport MSAA off on Intel GPU (mitcad#2874)…".
  QString line;
};

// The samples for MITCAD_VIEWPORT_AA's value `aa` (empty when unset) and
// the driver's GL_VENDOR and GL_RENDERER; `windows` is the platform whose
// Intel driver froze (only there does an Intel driver drop the samples).
// `choice` is Preferences' Anti-aliasing, `maxSamples` the driver's
// GL_MAX_SAMPLES (0 while not known).
inline ViewportSamples viewportSamples(const QString& aa, const QString& vendor, const QString& renderer,
                                       bool windows,
                                       ViewportAntialiasing choice = ViewportAntialiasing::Auto,
                                       int maxSamples = 0) {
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
  const int requested = viewportAntialiasingSamples(choice);
  if (requested != 0 && viewportSamplesWithheld(vendor, renderer, windows)) {
    // Auto, and a saved 2x, 4x or 8x too (mitcad#7299).
    chosen.samples = 0;
    const QString saved = requested > 0 ? QStringLiteral(", Preferences' %1 is not used").arg(viewportAntialiasingId(choice))
                                        : QString();
    chosen.line = QStringLiteral("Viewport MSAA off on Intel GPU (mitcad#2874)%1; MITCAD_VIEWPORT_AA=msaa4 turns it on")
                      .arg(saved);
    return chosen;
  }
  if (requested >= 0) {
    // Preferences' Off, 2x, 4x or 8x (mitcad#5002), within the driver's
    // limit.
    chosen.samples = allowedViewportSamples(requested, maxSamples);
    chosen.lowered = chosen.samples != requested;
    if (chosen.lowered) {
      const QString samples =
          chosen.samples > 0 ? QStringLiteral("%1 samples").arg(chosen.samples) : QStringLiteral("off");
      chosen.line = QStringLiteral("Viewport MSAA %1 (Preferences: %2 asked, the driver allows at most %3)")
                        .arg(samples)
                        .arg(requested)
                        .arg(maxSamples);
    } else if (chosen.samples == 0) {
      chosen.line = QStringLiteral("Viewport MSAA off (Preferences)");
    } else {
      chosen.line = QStringLiteral("Viewport MSAA %1 samples (Preferences)").arg(chosen.samples);
    }
    return chosen;
  }
  chosen.line = QStringLiteral("Viewport MSAA %1 samples (default)").arg(chosen.samples);
  return chosen;
}

// MITCAD_VIEWPORT_SCALE (mitcad#7624), for a UI test that reads no pixels of
// the view: the part of the view's width and height that OCCT draws the
// scene at (Graphic3d_RenderingParams::RenderResolutionScale), stretched to
// the view's size. The view's size, its camera, its picks and the places it
// logs are the same as without it; on a software renderer a frame costs
// less, above all in the Floating layout, whose view is as large as the
// window. From 0.1 to 1, 1 when the variable is not set; below 1 OCCT draws
// without samples. Null for another value (at 0 nothing could be drawn).
inline std::optional<float> viewportScale(const QString& value) {
  const QString text = value.trimmed();
  if (text.isEmpty()) {
    return 1.0F;
  }
  bool number = false;
  const float scale = text.toFloat(&number);
  // Written so that a NaN is refused too.
  if (!number || !(scale >= 0.1F && scale <= 1.0F)) {
    return std::nullopt;
  }
  return scale;
}

} // namespace mitcad
