// SPDX-License-Identifier: MIT
//
// The high-performance graphics card on Windows computers with two of them
// (mitcad#2743, GitHub mitcad/Mitcad#818), asked for only where it can
// help (mitcad#2874, GitHub mitcad/Mitcad#924). On a laptop with an
// integrated GPU and a dedicated NVIDIA or AMD one, the graphics drivers
// start a process on the integrated GPU unless the user chose otherwise for
// it or its executable exports one of these two variables with the value 1.
// They must be exported by mitcad.exe itself (not by a DLL).
//
// 0.78.0 exported both with the value 1 on every computer; on one whose 3D
// view drew on Intel UHD Graphics the main window stayed black from that
// release on, although the view's renderer was the same as in 0.77.0. Now
// the file holds 0 (nothing asked) and requestWindowsGpu sets them before
// the application object makes the first OpenGL context, by the decision
// in GpuPreference.hpp: only on a computer with two or more graphics cards,
// one of them NVIDIA or AMD, only that card's variable, never where an
// earlier request with the same cards did not move the 3D view, and as
// MITCAD_GPU_PREFERENCE says when it is set. A driver that read them before
// that would read 0, which is how 0.77.0 started.
//
// They are a default, not a choice over the user's: the per-app preference
// in Windows' Graphics settings (Power saving or High performance) and the
// driver's own per-program setting still decide when they are set.
//
// The ctest app.windows-gpu-preference-exports checks that the built
// executable exports both, with 0 in the file
// (tests/gpu_preference_exports.cpp).

#ifdef _WIN32

#include "platform/GpuPreference.hpp"

#include <QSettings>
#include <QtDebug>

// clang-format off
#include <windows.h>
#include <cfgmgr32.h>
#include <setupapi.h>
// GUID_DEVCLASS_DISPLAY defined in this file (initguid.h before devguid.h).
#include <initguid.h>
#include <devguid.h>
// clang-format on

// A diagnostic build configured with -DMITCAD_GPU_EXPORTS=OFF
// (MITCAD_NO_GPU_EXPORTS, mitcad#2874) keeps the two variables but exports
// neither: mitcad.exe then has no export table, as 0.77.0 had none.
#ifdef MITCAD_NO_GPU_EXPORTS
#define MITCAD_GPU_EXPORT
#else
#define MITCAD_GPU_EXPORT __declspec(dllexport)
#endif

extern "C" {
// NVIDIA Optimus: "Enabling High Performance Graphics Rendering on Optimus
// Systems" (a DWORD; 1 requests the dedicated GPU).
MITCAD_GPU_EXPORT extern unsigned long NvOptimusEnablement;
MITCAD_GPU_EXPORT unsigned long NvOptimusEnablement = 0x00000000UL;
// AMD PowerXpress / switchable graphics: an int, 1 requests the dedicated
// GPU.
MITCAD_GPU_EXPORT extern int AmdPowerXpressRequestHighPerformance;
MITCAD_GPU_EXPORT int AmdPowerXpressRequestHighPerformance = 0;
}

namespace mitcad {

namespace {

// The setting that remembers the cards of a request that did not move the
// 3D view.
const char* const kIneffectiveKey = "graphics/ineffectiveGpuRequest";

struct StartRequest {
  GpuRequest request;
  bool automatic = false;
  QString signature;
  bool noted = false;
};

StartRequest& startRequest() {
  static StartRequest request;
  return request;
}

// The started display devices on PCI (the display device class), read
// through SetupAPI: no graphics driver is loaded for it.
std::vector<GraphicsAdapter> windowsGraphicsAdapters() {
  std::vector<GraphicsAdapter> adapters;
  const HDEVINFO set = SetupDiGetClassDevsW(&GUID_DEVCLASS_DISPLAY, nullptr, nullptr, DIGCF_PRESENT);
  if (set == INVALID_HANDLE_VALUE) {
    return adapters;
  }
  SP_DEVINFO_DATA device{};
  device.cbSize = sizeof(device);
  for (DWORD index = 0; SetupDiEnumDeviceInfo(set, index, &device); ++index) {
    ULONG status = 0;
    ULONG problem = 0;
    if (CM_Get_DevNode_Status(&status, &problem, device.DevInst, 0) != CR_SUCCESS || (status & DN_STARTED) == 0) {
      continue; // disabled or without a working driver
    }
    wchar_t buffer[1024] = {};
    if (!SetupDiGetDeviceRegistryPropertyW(set, &device, SPDRP_HARDWAREID, nullptr, reinterpret_cast<PBYTE>(buffer),
                                           sizeof(buffer) - 2 * sizeof(wchar_t), nullptr)) {
      continue;
    }
    // The first of the hardware ids: PCI\VEN_8086&DEV_3EA0&SUBSYS_…&REV_…
    const QString hardwareId = QString::fromWCharArray(buffer).toUpper();
    if (!hardwareId.startsWith(QLatin1String("PCI\\"))) {
      continue; // a virtual display (remote desktop, indirect display drivers)
    }
    GraphicsAdapter adapter;
    const qsizetype vendorAt = hardwareId.indexOf(QLatin1String("VEN_"));
    if (vendorAt >= 0) {
      bool ok = false;
      adapter.vendor = hardwareId.mid(vendorAt + 4, 4).toUInt(&ok, 16);
      const qsizetype deviceAt = hardwareId.indexOf(QLatin1String("DEV_"), vendorAt);
      adapter.id = deviceAt >= 0 ? hardwareId.mid(vendorAt, deviceAt + 8 - vendorAt) : hardwareId.mid(vendorAt, 8);
      if (!ok) {
        adapter.vendor = 0;
      }
    }
    wchar_t name[512] = {};
    if (SetupDiGetDeviceRegistryPropertyW(set, &device, SPDRP_DEVICEDESC, nullptr, reinterpret_cast<PBYTE>(name),
                                          sizeof(name) - sizeof(wchar_t), nullptr)) {
      adapter.name = QString::fromWCharArray(name);
    }
    adapters.push_back(adapter);
  }
  SetupDiDestroyDeviceInfoList(set);
  return adapters;
}

} // namespace

QStringList requestWindowsGpu() {
  QStringList log;
  const std::vector<GraphicsAdapter> adapters = windowsGraphicsAdapters();
  bool known = true;
  const QString variable = qEnvironmentVariable("MITCAD_GPU_PREFERENCE");
  const GpuPreferenceMode mode = gpuPreferenceMode(variable, &known);
  StartRequest& start = startRequest();
  start.signature = graphicsAdaptersSignature(adapters);
  start.automatic = mode == GpuPreferenceMode::Automatic;
  const QString ineffective = QSettings().value(QLatin1String(kIneffectiveKey)).toString();
  start.request = chooseGpuRequest(adapters, mode, ineffective);
  NvOptimusEnablement = start.request.nvidia ? 1UL : 0UL;
  AmdPowerXpressRequestHighPerformance = start.request.amd ? 1 : 0;

  log << QStringLiteral("Graphics cards: %1").arg(graphicsAdaptersText(adapters));
  if (!known) {
    log << QStringLiteral("GPU preference: MITCAD_GPU_PREFERENCE=%1 is not default, high-performance or auto; "
                          "deciding automatically")
               .arg(variable);
  }
  QStringList asked;
  if (start.request.nvidia) {
    asked << QStringLiteral("NVIDIA");
  }
  if (start.request.amd) {
    asked << QStringLiteral("AMD");
  }
  const QString choice = asked.isEmpty()
                             ? QStringLiteral("the default GPU, nothing asked of the drivers")
                             : QStringLiteral("the dedicated GPU asked of the %1 driver")
                                   .arg(asked.join(QStringLiteral(" and ")));
  log << QStringLiteral("GPU preference: %1 (%2)").arg(choice, start.request.reason);
  return log;
}

void noteWindowsGpuRenderer(const QString& renderer) {
  StartRequest& start = startRequest();
  if (start.noted || !start.request.any()) {
    return;
  }
  start.noted = true;
  if (rendererOnRequestedGpu(start.request, renderer)) {
    qInfo().noquote() << QStringLiteral("GPU preference: the 3D view draws on the dedicated GPU");
    return;
  }
  qWarning().noquote() << QStringLiteral("GPU preference: the dedicated GPU was asked for, but the 3D view draws on %1")
                              .arg(renderer);
  if (start.automatic && !start.signature.isEmpty()) {
    // Nothing gained, only the driver's other effects risked: later starts
    // with these cards ask for nothing (mitcad#2874).
    QSettings().setValue(QLatin1String(kIneffectiveKey), start.signature);
    qInfo().noquote() << QStringLiteral("GPU preference: later starts with these graphics cards ask for nothing "
                                        "(MITCAD_GPU_PREFERENCE=high-performance asks again)");
  }
}

} // namespace mitcad

#endif
