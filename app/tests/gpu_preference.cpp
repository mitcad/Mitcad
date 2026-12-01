// SPDX-License-Identifier: MIT
// Which graphics card a Windows start asks the drivers for (mitcad#2874,
// platform/GpuPreference.hpp): MITCAD_GPU_PREFERENCE's values, nothing on a
// computer with one card or with no NVIDIA or AMD card (Intel UHD Graphics
// alone, GitHub mitcad/Mitcad#924), only the present vendor's driver on a
// computer with two, nothing again after a request that did not move the
// 3D view with the same cards, and the renderer check that finds such a
// request.
#include "UnitTests.hpp"
#include "platform/GpuPreference.hpp"

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "gpu_preference.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

GraphicsAdapter intel() {
  return {kGpuVendorIntel, QStringLiteral("Intel(R) UHD Graphics 620"), QStringLiteral("VEN_8086&DEV_3EA0")};
}
GraphicsAdapter nvidia() {
  return {kGpuVendorNvidia, QStringLiteral("NVIDIA GeForce MX250"), QStringLiteral("VEN_10DE&DEV_1D13")};
}
GraphicsAdapter amd() {
  return {kGpuVendorAmd, QStringLiteral("AMD Radeon(TM) 530"), QStringLiteral("VEN_1002&DEV_6900")};
}

int gpuPreferenceTests() {
  failures = 0;

  // MITCAD_GPU_PREFERENCE.
  bool known = false;
  CHECK(gpuPreferenceMode(QString(), &known) == GpuPreferenceMode::Automatic && known);
  CHECK(gpuPreferenceMode(QStringLiteral("auto"), &known) == GpuPreferenceMode::Automatic && known);
  CHECK(gpuPreferenceMode(QStringLiteral("default"), &known) == GpuPreferenceMode::Default && known);
  CHECK(gpuPreferenceMode(QStringLiteral(" Integrated "), &known) == GpuPreferenceMode::Default && known);
  CHECK(gpuPreferenceMode(QStringLiteral("0"), &known) == GpuPreferenceMode::Default && known);
  CHECK(gpuPreferenceMode(QStringLiteral("high-performance"), &known) == GpuPreferenceMode::HighPerformance && known);
  CHECK(gpuPreferenceMode(QStringLiteral("dedicated"), &known) == GpuPreferenceMode::HighPerformance && known);
  CHECK(gpuPreferenceMode(QStringLiteral("fastest"), &known) == GpuPreferenceMode::Automatic && !known);

  // Intel UHD Graphics alone: nothing asked (as 0.77.0).
  const GpuRequest alone = chooseGpuRequest({intel()}, GpuPreferenceMode::Automatic, QString());
  CHECK(!alone.any());
  CHECK(alone.reason.contains(QStringLiteral("fewer than two")));
  // No card found (a virtual machine's display is not on PCI): nothing.
  CHECK(!chooseGpuRequest({}, GpuPreferenceMode::Automatic, QString()).any());
  // Two cards, neither NVIDIA nor AMD: nothing.
  GraphicsAdapter second = intel();
  second.id = QStringLiteral("VEN_8086&DEV_56A0");
  CHECK(!chooseGpuRequest({intel(), second}, GpuPreferenceMode::Automatic, QString()).any());
  // One NVIDIA card alone: nothing (its driver has no other card to leave).
  CHECK(!chooseGpuRequest({nvidia()}, GpuPreferenceMode::Automatic, QString()).any());

  // Intel and NVIDIA: NVIDIA's driver only; Intel and AMD: AMD's only.
  const GpuRequest optimus = chooseGpuRequest({intel(), nvidia()}, GpuPreferenceMode::Automatic, QString());
  CHECK(optimus.nvidia && !optimus.amd);
  const GpuRequest powerXpress = chooseGpuRequest({amd(), intel()}, GpuPreferenceMode::Automatic, QString());
  CHECK(powerXpress.amd && !powerXpress.nvidia);

  // A request with these cards did not move the 3D view: nothing; another
  // set of cards asks again.
  const QString signature = graphicsAdaptersSignature({intel(), nvidia()});
  CHECK(signature == graphicsAdaptersSignature({nvidia(), intel()}));
  const GpuRequest remembered = chooseGpuRequest({nvidia(), intel()}, GpuPreferenceMode::Automatic, signature);
  CHECK(!remembered.any());
  CHECK(remembered.reason.contains(QStringLiteral("earlier request")));
  CHECK(chooseGpuRequest({intel(), amd()}, GpuPreferenceMode::Automatic, signature).amd);

  // The variable decides over the cards and the remembered request.
  CHECK(!chooseGpuRequest({intel(), nvidia()}, GpuPreferenceMode::Default, QString()).any());
  const GpuRequest forced = chooseGpuRequest({intel()}, GpuPreferenceMode::HighPerformance, signature);
  CHECK(forced.nvidia && forced.amd);

  // The renderer check.
  CHECK(rendererOnRequestedGpu(optimus, QStringLiteral("NVIDIA GeForce MX250/PCIe/SSE2")));
  CHECK(!rendererOnRequestedGpu(optimus, QStringLiteral("Intel(R) UHD Graphics 620")));
  CHECK(rendererOnRequestedGpu(powerXpress, QStringLiteral("AMD Radeon(TM) 530")));
  CHECK(!rendererOnRequestedGpu(powerXpress, QStringLiteral("NVIDIA GeForce MX250/PCIe/SSE2")));
  CHECK(!rendererOnRequestedGpu(alone, QStringLiteral("NVIDIA GeForce MX250/PCIe/SSE2")));

  // The log's list of cards.
  CHECK(graphicsAdaptersText({}) == QStringLiteral("none found"));
  CHECK(graphicsAdaptersText({intel()}) == QStringLiteral("Intel(R) UHD Graphics 620 (VEN_8086&DEV_3EA0)"));

  return failures;
}

} // namespace

MITCAD_UNIT_TEST(gpuPreferenceTests);
