// SPDX-License-Identifier: MIT
#pragma once

// The render device as the application and mitcad-cli see it (mitcad#50,
// docs/rendering.md "Devices"): the per-machine choice in the user's
// settings (Preferences, Display: render/device) and the devices the
// render worker finds (mitcad-render --list-devices). Qt Core only.

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

namespace mitcad::render {

struct RenderDevice {
  QString id;   // "CPU", or the renderer's id of a GPU
  QString type; // CPU, CUDA, OPTIX, HIP, METAL, ONEAPI
  QString name;
  bool denoisesOnDevice = false;
  bool metalRTAvailable = false;
  bool metalRTDefault = false;
  bool metalRT = false;
  bool denoiserAvailable = false;
  QString denoiserType;
  QString denoiserName;
  QString denoiserMessage;
  bool denoiserExecuted = false;

  static RenderDevice fromJson(const QJsonObject& device);
  // "NVIDIA GeForce ... (CUDA)", or the CPU's name.
  QString label() const;
  // Its item in Preferences' Render device list (mitcad#5527): "CPU: <the
  // CPU's name>", or label() for a GPU.
  QString choiceText() const;
  QString diagnostics() const; // Backend/MetalRT details, for logs rather than UI labels.
};

// A GPU type the worker's build renders on (CUDA, OPTIX, HIP, METAL,
// ONEAPI) and, when this machine lists no device of it, why: "device" (none
// was found), "driver" (its driver's library did not load), "kernels"
// (the installation lacks its kernels) or "unsupported" (the driver has
// `gpus` of the type, and the build has kernels for none of them,
// mitcad#7165); empty when it lists one (the worker's --list-devices
// "gpu_types", mitcad#5527). A type whose listing failed was skipped
// (mitcad#8167): "crashed" (its driver ended the process that looked),
// "timeout" (it did not answer) or "probe" (that process did not start).
struct RenderGpuType {
  QString type;
  QString missing;
  QStringList gpus = {};

  bool skipped() const;
};

// What the worker's --list-devices tells (mitcad#50, mitcad#5527).
struct RenderDeviceList {
  QList<RenderDevice> devices; // the CPU first, as the worker lists them
  QList<RenderGpuType> gpuTypes;
  bool gpuTypesKnown = false; // a worker before mitcad#5527 does not tell them
  QString error;              // why there are no devices: the worker did not list them

  // The answer's devices and GPU types (its protocol is the caller's).
  static RenderDeviceList fromJson(const QJsonObject& answer);
  // The device the automatic choice renders on: the first GPU in
  // chooseDevice's order (RenderDevices.hpp automaticGpuIndex), else the
  // CPU; null when nothing is listed.
  const RenderDevice* automaticDevice() const;
  // Preferences' Automatic item: "Automatic (<that device's item>)"; empty
  // when nothing is listed.
  QString automaticText() const;
  bool hasGpu() const;
  // The GPU types that were skipped and why, in words, without a last
  // period: "Intel oneAPI GPUs were skipped: their driver stopped while
  // MitCad looked for devices"; empty when none was.
  QString skippedReason() const;
  // Why no GPU is listed, in words, one line without a period (the
  // Render device list's tooltip): the build's GPU types with why none of
  // each was found, or that the build renders on the CPU only, or why the
  // devices are not known; empty when a GPU is listed. `renderer`: the 3D
  // view's OpenGL renderer (mitcad#6956), empty when not known. When it is
  // a GPU of a maker none of the build's types is for, the reason names it
  // and says that, not that another maker's driver is missing. A GPU of a
  // type's maker the build has no kernels for (an older one, mitcad#7165)
  // is named too, as the worker or `renderer` tells it. A skipped type's
  // reason (skippedReason) follows, also when a GPU of another is listed.
  QString noGpuReason(const QString& renderer = QString()) const;
  // The same as the note under the list, with what renders instead.
  QString noGpuNote(const QString& renderer = QString()) const;
  // For Send Feedback's diagnostics, in English: "build GPU types CUDA
  // (none found: driver not loaded)", "… CUDA (not for this computer's GPU,
  // Radeon …)", "… HIP (no kernels for this computer's GPU, Radeon …)".
  QString gpuTypesDiagnostics(const QString& renderer = QString()) const;
  // Whether the build has GPU types and none is for the maker of the GPU
  // `renderer` names.
  bool rendersOnOthersOnly(const QString& renderer) const;
  // The setting with the listed device it renders on, in English: "auto
  // (CPU: <name>)", "cpu (CPU: <name>)", "<id> (<the GPU's label>)", or
  // "<id> (not listed)".
  QString settingDiagnostics(const QString& choice) const;
};

// The choice in the settings: "auto" (the default: the best GPU, else the
// CPU), "cpu" or a device's id.
QString renderDeviceChoice();
void setRenderDeviceChoice(const QString& choice);

// A rendering worker's "ready" event (mitcad#8167): remembers and logs the
// GPU types it skipped. Main thread only, as the two below.
void noteWorkerGpuTypes(const QJsonObject& ready);
// The types whose driver did not answer a worker of this run: the next one
// gets them as "skip_gpu_types" and does not wait for them again.
QJsonArray unansweredGpuTypes();
// The types the last worker that looked for GPUs skipped, for a report's
// diagnostics, in English: "ONEAPI (skipped: ...)"; empty for none.
QString workerSkippedGpuTypes();

// The devices of the worker and the build's GPU types (its --list-devices,
// at most once per run of the application: they do not change while it
// runs; mitcad#5527); `error` set when the devices are not known. With `listNow` false only what an earlier call
// of this run got: nothing (an error) when no call listed them.
RenderDeviceList renderDeviceList(const QString& worker, bool listNow = true);

} // namespace mitcad::render
