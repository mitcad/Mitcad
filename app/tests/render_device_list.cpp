// SPDX-License-Identifier: MIT
// The render device list as Preferences and the diagnostics show it
// (mitcad#5527, render::RenderDeviceList): the Automatic item names the
// device the automatic choice renders on, in chooseDevice's order (the
// first OptiX, CUDA, HIP, Metal or oneAPI GPU, else the CPU); with no GPU
// listed, why, from the worker's "gpu_types" (the build's GPU types and
// why none of each was found); the diagnostics' words for the same.
#include "UnitTests.hpp"
#include "render/RenderDevice.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "render_device_list.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject device(const char* id, const char* type, const char* name) {
  return {{QStringLiteral("id"), QString::fromLatin1(id)},
          {QStringLiteral("type"), QString::fromLatin1(type)},
          {QStringLiteral("name"), QString::fromLatin1(name)}};
}

const QJsonObject cpu = device("CPU", "CPU", "Test CPU @ 1.80GHz");
const QJsonObject cuda = device("CUDA_Test_0000:01:00", "CUDA", "Test GPU One");
const QJsonObject hip = device("HIP_Test_0000:02:00", "HIP", "Test GPU Two");

// The worker's --list-devices answer with these devices and, when given,
// these GPU types ({type, missing}).
mitcad::render::RenderDeviceList listOf(const QJsonArray& devices, const QJsonArray* gpuTypes = nullptr) {
  QJsonObject answer{{QStringLiteral("protocol"), 1}, {QStringLiteral("devices"), devices}};
  if (gpuTypes != nullptr) {
    answer.insert(QStringLiteral("gpu_types"), *gpuTypes);
  }
  return mitcad::render::RenderDeviceList::fromJson(answer);
}

QJsonObject gpuType(const char* type, const char* missing) {
  QJsonObject entry{{QStringLiteral("type"), QString::fromLatin1(type)}};
  if (missing != nullptr) {
    entry.insert(QStringLiteral("missing"), QString::fromLatin1(missing));
  }
  return entry;
}

} // namespace

int renderDeviceListTests() {
  failures = 0;
  // {CPU}: Automatic names the CPU as its item does.
  const QJsonArray noDriver{gpuType("CUDA", "driver")};
  const auto cpuOnly = listOf({cpu}, &noDriver);
  CHECK(cpuOnly.automaticDevice() != nullptr && cpuOnly.automaticDevice()->id == QLatin1String("CPU"));
  CHECK(cpuOnly.automaticText() == QLatin1String("Automatic (CPU: Test CPU @ 1.80GHz)"));
  CHECK(!cpuOnly.hasGpu());
  // {CPU, CUDA}: the GPU.
  const QJsonArray cudaFound{gpuType("CUDA", nullptr)};
  const auto withCuda = listOf({cpu, cuda}, &cudaFound);
  CHECK(withCuda.automaticText() == QLatin1String("Automatic (Test GPU One (CUDA))"));
  CHECK(withCuda.hasGpu());
  // With a GPU listed: no note, no reason.
  CHECK(withCuda.noGpuReason().isEmpty() && withCuda.noGpuNote().isEmpty());
  // {CPU, HIP, CUDA}: CUDA before HIP, whatever the listed order.
  const auto both = listOf({cpu, hip, cuda});
  CHECK(both.automaticDevice() != nullptr && both.automaticDevice()->type == QLatin1String("CUDA"));
  CHECK(both.automaticText() == QLatin1String("Automatic (Test GPU One (CUDA))"));
  // {CPU, HIP}: the HIP GPU.
  const auto hipOnly = listOf({cpu, hip});
  CHECK(hipOnly.automaticText() == QLatin1String("Automatic (Test GPU Two (HIP))"));
  // Nothing listed: no device, no text (Preferences keeps its generic one).
  mitcad::render::RenderDeviceList none;
  none.error = QStringLiteral("the render worker did not list its devices");
  CHECK(none.automaticDevice() == nullptr && none.automaticText().isEmpty());
  CHECK(none.noGpuReason() == QLatin1String("Render devices not listed: the render worker did not list its devices"));
  CHECK(none.noGpuNote() == QLatin1String("Render devices not listed: the render worker did not list its devices."));

  // No GPU: why, from the build's GPU types.
  CHECK(cpuOnly.gpuTypesKnown && cpuOnly.gpuTypes.size() == 1);
  CHECK(cpuOnly.noGpuReason() ==
        QLatin1String("No GPU for rendering: this MitCad renders on NVIDIA CUDA GPUs, but their driver was not found"));
  CHECK(cpuOnly.noGpuNote() ==
        QLatin1String("No GPU for rendering: this MitCad renders on NVIDIA CUDA GPUs, but their driver was not "
                      "found. Rendering uses the CPU."));
  const QJsonArray noDevice{gpuType("CUDA", "device")};
  CHECK(listOf({cpu}, &noDevice).noGpuNote() ==
        QLatin1String("No GPU for rendering: this MitCad renders on NVIDIA CUDA GPUs, and none was found. Rendering "
                      "uses the CPU."));
  const QJsonArray noKernels{gpuType("CUDA", "kernels")};
  CHECK(listOf({cpu}, &noKernels).noGpuReason() ==
        QLatin1String("No GPU for rendering: this MitCad renders on NVIDIA CUDA GPUs, but this installation lacks the "
                      "programs that render on them"));
  const QJsonArray two{gpuType("CUDA", "driver"), gpuType("HIP", "device")};
  CHECK(listOf({cpu}, &two).noGpuReason() ==
        QLatin1String("No GPU for rendering: this MitCad renders on NVIDIA CUDA GPUs, but their driver was not found; "
                      "AMD HIP GPUs, and none was found"));
  // A build of the CPU only, and a worker that does not tell its types.
  const QJsonArray noTypes;
  CHECK(listOf({cpu}, &noTypes).noGpuNote() ==
        QLatin1String("No GPU for rendering: this MitCad renders on the CPU only."));
  CHECK(!listOf({cpu}).gpuTypesKnown);
  CHECK(listOf({cpu}).noGpuNote() == QLatin1String("No GPU for rendering was found. Rendering uses the CPU."));

  // The diagnostics, in English.
  CHECK(cpuOnly.settingDiagnostics(QStringLiteral("auto")) == QLatin1String("auto (CPU: Test CPU @ 1.80GHz)"));
  CHECK(cpuOnly.gpuTypesDiagnostics() == QLatin1String("build GPU types CUDA (none found: driver not loaded)"));
  CHECK(listOf({cpu}, &noDevice).gpuTypesDiagnostics() == QLatin1String("build GPU types CUDA (none found)"));
  CHECK(listOf({cpu}, &noKernels).gpuTypesDiagnostics() ==
        QLatin1String("build GPU types CUDA (none found: kernels missing)"));
  CHECK(withCuda.settingDiagnostics(QStringLiteral("auto")) == QLatin1String("auto (Test GPU One (CUDA))"));
  CHECK(withCuda.settingDiagnostics(QStringLiteral("cpu")) == QLatin1String("cpu (CPU: Test CPU @ 1.80GHz)"));
  CHECK(withCuda.gpuTypesDiagnostics() == QLatin1String("build GPU types CUDA (found)"));
  CHECK(both.settingDiagnostics(QStringLiteral("HIP_Test_0000:02:00")) ==
        QLatin1String("HIP_Test_0000:02:00 (Test GPU Two (HIP))"));
  CHECK(both.settingDiagnostics(QStringLiteral("CUDA_gone")) == QLatin1String("CUDA_gone (not listed)"));
  CHECK(listOf({cpu}, &noTypes).gpuTypesDiagnostics() == QLatin1String("build GPU types none (the CPU only)"));
  CHECK(listOf({cpu}).gpuTypesDiagnostics() == QLatin1String("build GPU types not told by the worker"));
  return failures;
}
MITCAD_UNIT_TEST(renderDeviceListTests);
