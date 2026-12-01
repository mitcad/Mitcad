// SPDX-License-Identifier: MIT
//
// Which graphics card a Windows start asks the drivers for (mitcad#2743,
// mitcad#2874). mitcad.exe exports NvOptimusEnablement and
// AmdPowerXpressRequestHighPerformance (platform/windows/
// HighPerformanceGpu.cpp); the NVIDIA and AMD drivers read them to start a
// process on the dedicated GPU of a computer with two graphics cards.
//
// 0.78.0 exported both with the value 1 on every computer, and a computer
// whose 3D view drew on Intel UHD Graphics showed a black main window from
// that release on (GitHub mitcad/Mitcad#924; 0.77.0, without the exports,
// drew it). Now the exports hold 0 in the file and the start sets them
// before any OpenGL context, from this decision:
//
// - MITCAD_GPU_PREFERENCE=default asks for nothing (as 0.77.0);
//   high-performance asks both drivers (as 0.78.0); unset or auto decides
//   from the graphics cards.
// - Automatic: only a computer with two or more graphics cards, one of them
//   NVIDIA or AMD, asks, and only that card's driver.
// - A request that did not move the 3D view (its OpenGL renderer names no
//   NVIDIA or AMD card) is remembered with the cards it was made with, and
//   later starts with the same cards ask for nothing: it brought no faster
//   view and only risked the driver's other effects.
//
// Plain Qt Core, so that the decision is tested on every platform (app.unit,
// tests/gpu_preference.cpp); the Windows part reads the cards and sets the
// exports.
#pragma once

#include <vector>

#include <QString>
#include <QStringList>

namespace mitcad {

// PCI vendor ids of the graphics cards the decision knows.
inline constexpr unsigned kGpuVendorNvidia = 0x10DE;
inline constexpr unsigned kGpuVendorAmd = 0x1002;
inline constexpr unsigned kGpuVendorIntel = 0x8086;

// A graphics card of the computer: a started display device on PCI.
struct GraphicsAdapter {
  unsigned vendor = 0;
  QString name; // as its driver names it
  QString id;   // its PCI hardware id (VEN_…&DEV_…)
};

enum class GpuPreferenceMode { Automatic, Default, HighPerformance };

// MITCAD_GPU_PREFERENCE's value: "default" (also "integrated", "off", "0"),
// "high-performance" (also "dedicated", "on", "1"), else Automatic.
// `known` is false for a value that is none of these nor empty or "auto".
GpuPreferenceMode gpuPreferenceMode(const QString& value, bool* known = nullptr);

// What the start asks for.
struct GpuRequest {
  bool nvidia = false; // NvOptimusEnablement = 1
  bool amd = false;    // AmdPowerXpressRequestHighPerformance = 1
  QString reason;      // for the log
  bool any() const { return nvidia || amd; }
};

// The cards as one text that changes when a card does (the remembered
// ineffective request's key): their ids, sorted.
QString graphicsAdaptersSignature(const std::vector<GraphicsAdapter>& adapters);

// The cards for the log: "Intel(R) UHD Graphics 620 (VEN_8086&DEV_3EA0), …".
QString graphicsAdaptersText(const std::vector<GraphicsAdapter>& adapters);

// The decision. `ineffectiveSignature` is the cards' signature of a request
// that did not move the 3D view (empty if none).
GpuRequest chooseGpuRequest(const std::vector<GraphicsAdapter>& adapters, GpuPreferenceMode mode,
                            const QString& ineffectiveSignature);

// Whether the 3D view's OpenGL renderer is on a card `request` asked for.
bool rendererOnRequestedGpu(const GpuRequest& request, const QString& renderer);

#ifdef _WIN32
// Before any OpenGL context and before the application object (whose
// shared context is the first one), after the settings' names are set:
// reads the cards and MITCAD_GPU_PREFERENCE, sets the exports and returns
// the log's lines.
QStringList requestWindowsGpu();

// The 3D view's renderer once it started: logs whether the request moved
// it, and remembers a request that did not (see above).
void noteWindowsGpuRenderer(const QString& renderer);
#endif

} // namespace mitcad
