// SPDX-License-Identifier: MIT
#pragma once

// The render worker's devices, listed so that a GPU driver that crashes or
// hangs meanwhile costs only its own GPU type (mitcad#8167,
// docs/rendering.md "Devices"). Each GPU type of the build is listed by a
// child of the worker's own executable (kProbeArgument); the worker itself
// loads only the runtime of the device it renders on, and none for the CPU.
// On macOS Metal, the system's own, is listed in the process.

#include <string>
#include <vector>

#include <QJsonArray>

#include "render/Renderer.hpp"

namespace mitcad::render {

// The worker's first argument when it lists the one GPU type that follows.
constexpr const char* kProbeArgument = "--probe-gpu-type";

struct DeviceListing {
  std::vector<DeviceInfo> devices; // the CPU first
  // The build's GPU types, in the automatic choice's order; none when only
  // the CPU was asked for.
  std::vector<GpuTypeInfo> types;
};

// Every device. The types of `skip` did not answer before in this run of
// the application: they are not asked again (kGpuMissingTimeout).
DeviceListing listDevices(const std::string& kernelFolder, const std::vector<std::string>& skip = {});

// The devices for renders on these choices (chooseDevice): the CPU alone,
// without a look at any GPU, when each is "cpu". From here on Open Image
// Denoise loads only the GPU modules of the devices chosen, so this comes
// before the first renderer.
DeviceListing devicesFor(const std::vector<std::string>& choices, const std::string& kernelFolder,
                         const std::vector<std::string>& skip = {});

// Open Image Denoise loads only the GPU modules of these types from here on
// (not on macOS). It must not have looked for its devices yet.
void keepDenoisers(const std::vector<std::string>& types);

// Whether the type's listing failed (kGpuMissingCrashed and its like).
bool wasSkipped(const GpuTypeInfo& type);

// For a choice that names no device: " (ONEAPI was skipped: ...)" when it is
// of a type whose listing failed, else empty.
std::string skippedNote(const std::string& choice, const DeviceListing& listing);

// "gpu_types" of --list-devices and of "ready".
QJsonArray gpuTypesJson(const std::vector<GpuTypeInfo>& types);

// The child. prepareProbe comes first in main(): a crash of the driver is an
// answer here, so it leaves no crash report, no window and no core dump, and
// a child whose worker is gone ends by itself. runProbe prints the type's
// devices as a line of JSON and ends the process.
void prepareProbe();
[[noreturn]] void runProbe(const std::string& type, const std::string& kernelFolder);

// The tests' switch MITCAD_RENDER_TEST_GPU_LISTING=<type>:crash or
// <type>:hang (setGpuListingHook): listing that type crashes or hangs in
// whichever process does it. A type the build lacks counts as one it has.
void testGpuListing(const char* type);

} // namespace mitcad::render
