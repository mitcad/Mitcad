// SPDX-License-Identifier: MIT
// The render device list as Preferences and the diagnostics show it
// (mitcad#5527, render::RenderDeviceList): the Automatic item names the
// device the automatic choice renders on, in chooseDevice's order (the
// first OptiX, CUDA, HIP, Metal or oneAPI GPU, else the CPU); with no GPU
// listed, why, from the worker's "gpu_types" (the build's GPU types and
// why none of each was found) and, where the 3D view draws on a GPU none
// of them is for, that GPU's name (mitcad#6956), or that of a GPU the
// build has a type but no kernels for (an older AMD GPU, mitcad#7165); the
// diagnostics' words for the same.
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

  // The GPU the 3D view draws on (mitcad#6956, GitHub mitcad/Mitcad#1991).
  // One no GPU type of the build is for: named, and no driver of another
  // maker missing.
  const QString radeon = QStringLiteral("Radeon RX Vega M GH Graphics");
  CHECK(cpuOnly.rendersOnOthersOnly(radeon));
  CHECK(cpuOnly.noGpuReason(radeon) ==
        QLatin1String("The Rendered view and Render Image use the CPU: this MitCad renders on NVIDIA CUDA GPUs only, "
                      "and this computer's GPU (Radeon RX Vega M GH Graphics) is not one"));
  CHECK(cpuOnly.noGpuNote(radeon) ==
        QLatin1String("The Rendered view and Render Image use the CPU: this MitCad renders on NVIDIA CUDA GPUs only, "
                      "and this computer's GPU (Radeon RX Vega M GH Graphics) is not one. The 3D view still draws on "
                      "it."));
  CHECK(cpuOnly.gpuTypesDiagnostics(radeon) ==
        QLatin1String("build GPU types CUDA (not for this computer's GPU, Radeon RX Vega M GH Graphics)"));
  // The names Mesa gives, without its own details; whatever is missing of
  // the build's type.
  const struct {
    const char* renderer;
    const char* name;
  } others[] = {
      {"AMD Radeon RX 580 Series (radeonsi, polaris10, LLVM 15.0.7, DRM 3.49, 6.1.0)", "AMD Radeon RX 580 Series"},
      {"AMD Radeon(TM) Graphics", "AMD Radeon(TM) Graphics"},
      {"Mesa Intel(R) UHD Graphics 620 (KBL GT2)", "Intel(R) UHD Graphics 620"},
      {"D3D12 (AMD Radeon RX 6800 XT)", "AMD Radeon RX 6800 XT"},
  };
  for (const auto& other : others) {
    for (const auto& listed : {cpuOnly, listOf({cpu}, &noDevice), listOf({cpu}, &noKernels)}) {
      const QString note = listed.noGpuNote(QString::fromLatin1(other.renderer));
      CHECK(note.contains(QStringLiteral("this computer's GPU (%1) is not one").arg(QLatin1String(other.name))));
      CHECK(!note.contains(QLatin1String("driver")));
    }
  }
  // An NVIDIA GPU, also under nouveau, a software renderer and no name: as
  // without the renderer.
  for (const char* renderer : {"NVIDIA GeForce GTX 1060 3GB/PCIe/SSE2", "Quadro P2000/PCIe/SSE2", "NV137", "Mesa NV166",
                               "llvmpipe (LLVM 19.1.7, 256 bits)", "D3D12 (Microsoft Basic Render Driver)", ""}) {
    const QString name = QString::fromLatin1(renderer);
    CHECK(!cpuOnly.rendersOnOthersOnly(name));
    CHECK(cpuOnly.noGpuReason(name) == cpuOnly.noGpuReason());
    CHECK(cpuOnly.noGpuNote(name) == cpuOnly.noGpuNote());
    CHECK(cpuOnly.gpuTypesDiagnostics(name) == cpuOnly.gpuTypesDiagnostics());
  }
  // A build with a type for the GPU: what is missing of that type only.
  const QString plainRadeon = QStringLiteral("AMD Radeon(TM) Graphics");
  CHECK(listOf({cpu}, &two).noGpuNote(plainRadeon) ==
        QLatin1String("No GPU for rendering: this MitCad renders on AMD HIP GPUs, and none was found. Rendering uses "
                      "the CPU."));
  CHECK(listOf({cpu}, &two).gpuTypesDiagnostics(plainRadeon) ==
        QLatin1String("build GPU types CUDA (not for this computer's GPU, AMD Radeon(TM) Graphics), HIP (none found)"));
  // An AMD GPU with a build that has HIP (mitcad#7165), as a release has it
  // beside CUDA and oneAPI. Found: it renders, nothing to say.
  const QJsonArray hipFound{gpuType("CUDA", "driver"), gpuType("HIP", nullptr), gpuType("ONEAPI", "device")};
  const auto withHip = listOf({cpu, hip}, &hipFound);
  const QString newRadeon = QStringLiteral("AMD Radeon RX 6800 XT (radeonsi, navi21, LLVM 19.1.1, DRM 3.61, 6.14.0)");
  CHECK(withHip.automaticText() == QLatin1String("Automatic (Test GPU Two (HIP))"));
  CHECK(withHip.noGpuReason(newRadeon).isEmpty() && withHip.noGpuNote(newRadeon).isEmpty());
  CHECK(withHip.gpuTypesDiagnostics(newRadeon) ==
        QLatin1String("build GPU types CUDA (not for this computer's GPU, AMD Radeon RX 6800 XT), HIP (found), ONEAPI "
                      "(not for this computer's GPU, AMD Radeon RX 6800 XT)"));
  // Its driver missing: that driver only.
  const QJsonArray noDrivers{gpuType("CUDA", "driver"), gpuType("HIP", "driver"), gpuType("ONEAPI", "device")};
  const auto release = listOf({cpu}, &noDrivers);
  for (const char* renderer : {"AMD Radeon RX 6800 XT", "AMD Radeon RX 5700 XT", "AMD Radeon RX 5500M", "AMD Radeon RX 6400",
                               "AMD Radeon RX 7600 (radeonsi, navi33, LLVM 19.1.1)", "AMD Radeon RX 9070 XT",
                               "AMD Radeon Pro W5700", "AMD Radeon Pro 5500M", "AMD Radeon 780M Graphics",
                               "AMD Radeon 610M", "AMD Radeon(TM) Graphics"}) {
    CHECK(release.noGpuNote(QString::fromLatin1(renderer)) ==
          QLatin1String("No GPU for rendering: this MitCad renders on AMD HIP GPUs, but their driver was not found. "
                        "Rendering uses the CPU."));
  }
  // No kernels for it, as the worker says when the driver has the GPU.
  QJsonObject unsupported = gpuType("HIP", "unsupported");
  unsupported.insert(QStringLiteral("gpus"), QJsonArray{QStringLiteral("AMD Radeon VII")});
  const QJsonArray noHipKernel{gpuType("CUDA", "driver"), unsupported, gpuType("ONEAPI", "device")};
  const auto oldHip = listOf({cpu}, &noHipKernel);
  const QString noPrograms = QStringLiteral("The Rendered view and Render Image use the CPU: this MitCad renders on %1, but "
                                            "has no programs for this computer's GPU (%2)");
  const QString hipGpus = QStringLiteral("AMD HIP GPUs");
  CHECK(oldHip.noGpuReason() == noPrograms.arg(hipGpus, QStringLiteral("AMD Radeon VII")));
  CHECK(oldHip.noGpuNote() == oldHip.noGpuReason() + QLatin1Char('.'));
  CHECK(oldHip.noGpuNote(QStringLiteral("AMD Radeon VII (radeonsi, vega20, LLVM 19.1.1)")) ==
        oldHip.noGpuReason() + QStringLiteral(". The 3D view still draws on it."));
  CHECK(oldHip.gpuTypesDiagnostics() ==
        QLatin1String("build GPU types CUDA (none found: driver not loaded), HIP (no kernels for this computer's GPU, "
                      "AMD Radeon VII), ONEAPI (none found)"));
  // The 3D view on an NVIDIA GPU: its driver is what is missing.
  CHECK(oldHip.noGpuNote(QStringLiteral("Quadro P2000/PCIe/SSE2")) == cpuOnly.noGpuNote());
  // No kernels for it, told by its name: an older GPU's driver has no HIP,
  // so the worker finds no driver or no GPU.
  const struct {
    const char* renderer;
    const char* name;
  } older[] = {
      {"Radeon RX Vega M GH Graphics", "Radeon RX Vega M GH Graphics"},
      {"AMD Radeon RX 580 Series (radeonsi, polaris10, LLVM 15.0.7, DRM 3.49, 6.1.0)", "AMD Radeon RX 580 Series"},
      {"AMD Radeon(TM) RX Vega 10 Graphics", "AMD Radeon(TM) RX Vega 10 Graphics"},
      {"AMD Radeon Graphics (radeonsi, renoir, LLVM 19.1.1, DRM 3.61, 6.14.0)", "AMD Radeon Graphics"},
      {"AMD Radeon R9 200 Series", "AMD Radeon R9 200 Series"},
      {"AMD Radeon HD 7700 Series", "AMD Radeon HD 7700 Series"},
      {"Radeon Pro 560X", "Radeon Pro 560X"},
      {"Radeon (TM) Pro WX 7100 Graphics", "Radeon (TM) Pro WX 7100 Graphics"},
      {"D3D12 (AMD Radeon RX 590)", "AMD Radeon RX 590"},
  };
  const QJsonArray noAmd{gpuType("CUDA", "driver"), gpuType("HIP", "device"), gpuType("ONEAPI", "device")};
  for (const auto& gpu : older) {
    const QString reason = noPrograms.arg(hipGpus, QLatin1String(gpu.name));
    for (const auto& listed : {release, listOf({cpu}, &noAmd)}) {
      CHECK(listed.noGpuReason(QString::fromLatin1(gpu.renderer)) == reason);
      CHECK(listed.noGpuNote(QString::fromLatin1(gpu.renderer)) ==
            reason + QStringLiteral(". The 3D view still draws on it."));
    }
  }
  CHECK(release.gpuTypesDiagnostics(radeon) ==
        QLatin1String("build GPU types CUDA (not for this computer's GPU, Radeon RX Vega M GH Graphics), HIP (no kernels "
                      "for this computer's GPU, Radeon RX Vega M GH Graphics), ONEAPI (not for this computer's GPU, "
                      "Radeon RX Vega M GH Graphics)"));
  // An installation without its kernels stays that.
  const QJsonArray hipKernelsGone{gpuType("HIP", "kernels")};
  CHECK(listOf({cpu}, &hipKernelsGone).noGpuNote(radeon) ==
        QLatin1String("No GPU for rendering: this MitCad renders on AMD HIP GPUs, but this installation lacks the "
                      "programs that render on them. Rendering uses the CPU."));
  // Intel: Arc without a found device, and the GPUs before it.
  CHECK(release.noGpuNote(QStringLiteral("Mesa Intel(R) Arc(tm) A770 Graphics (DG2)")) ==
        QLatin1String("No GPU for rendering: this MitCad renders on Intel oneAPI GPUs, and none was found. Rendering "
                      "uses the CPU."));
  for (const char* name : {"Intel(R) UHD Graphics 620", "Intel(R) HD Graphics 4000", "Intel(R) Iris(R) Xe Graphics"}) {
    CHECK(release.noGpuNote(QString::fromLatin1(name)) ==
          noPrograms.arg(QStringLiteral("Intel oneAPI GPUs"), QLatin1String(name)) +
              QStringLiteral(". The 3D view still draws on it."));
  }
  // No name to tell: every type of the build and what it lacks.
  CHECK(release.noGpuNote(QStringLiteral("llvmpipe (LLVM 19.1.7, 256 bits)")) ==
        QLatin1String("No GPU for rendering: this MitCad renders on NVIDIA CUDA GPUs, but their driver was not found; AMD "
                      "HIP GPUs, but their driver was not found; Intel oneAPI GPUs, and none was found. Rendering uses "
                      "the CPU."));
  // Unchanged: a listed GPU, a build of the CPU only, a worker that does not
  // tell its types, and Metal on a Mac's GPU of any maker.
  CHECK(withCuda.noGpuReason(radeon).isEmpty() && withCuda.noGpuNote(radeon).isEmpty());
  CHECK(withCuda.gpuTypesDiagnostics(radeon) == QLatin1String("build GPU types CUDA (found)"));
  CHECK(listOf({cpu}, &noTypes).noGpuNote(radeon) == listOf({cpu}, &noTypes).noGpuNote());
  CHECK(listOf({cpu}).noGpuNote(radeon) == listOf({cpu}).noGpuNote());
  CHECK(none.noGpuNote(radeon) == none.noGpuNote());
  const QJsonArray noMetal{gpuType("METAL", "device")};
  for (const char* renderer : {"Apple M2", "AMD Radeon Pro 5500M OpenGL Engine", "Intel(R) Iris(TM) Plus Graphics"}) {
    CHECK(listOf({cpu}, &noMetal).noGpuNote(QString::fromLatin1(renderer)) == listOf({cpu}, &noMetal).noGpuNote());
  }

  // A GPU type skipped because its driver failed while the worker looked for
  // devices (mitcad#8167): said also beside a listed GPU, whatever the 3D
  // view draws on, and after the other types' reasons.
  const QString nvidia = QStringLiteral("NVIDIA GeForce RTX 3080/PCIe/SSE2");
  const QString stopped =
      QStringLiteral("Intel oneAPI GPUs were skipped: their driver stopped while MitCad looked for devices");
  const QJsonArray besideCuda{gpuType("CUDA", nullptr), gpuType("ONEAPI", "crashed")};
  const auto reported = listOf({cpu, cuda}, &besideCuda);
  CHECK(reported.automaticText() == QLatin1String("Automatic (Test GPU One (CUDA))"));
  CHECK(reported.noGpuReason(nvidia) == stopped);
  CHECK(reported.noGpuNote(nvidia) == stopped + QLatin1Char('.'));
  CHECK(reported.gpuTypesDiagnostics(nvidia) ==
        QLatin1String("build GPU types CUDA (found), ONEAPI (skipped: its driver stopped while MitCad looked for devices)"));
  const QJsonArray noOther{gpuType("CUDA", "driver"), gpuType("ONEAPI", "crashed")};
  CHECK(listOf({cpu}, &noOther).noGpuNote(nvidia) == cpuOnly.noGpuNote() + QLatin1Char(' ') + stopped + QLatin1Char('.'));
  // The computer's GPU is the skipped type's: that is the whole reason.
  CHECK(listOf({cpu}, &noOther).noGpuNote(QStringLiteral("Intel(R) UHD Graphics 620")) ==
        stopped + QStringLiteral(". Rendering uses the CPU."));
  const QJsonArray hung{gpuType("ONEAPI", "timeout")};
  CHECK(listOf({cpu}, &hung).noGpuNote() ==
        QLatin1String("Intel oneAPI GPUs were skipped: their driver did not answer while MitCad looked for devices. "
                      "Rendering uses the CPU."));
  // A worker that rendered told it: the next one does not wait for the type
  // that did not answer, and asks a crashed one again.
  mitcad::render::noteWorkerGpuTypes(
      {{QStringLiteral("gpu_types"), QJsonArray{gpuType("HIP", "crashed"), gpuType("ONEAPI", "timeout")}}});
  CHECK(mitcad::render::unansweredGpuTypes() == QJsonArray{QStringLiteral("ONEAPI")});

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
