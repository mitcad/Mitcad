// SPDX-License-Identifier: MIT
// What a Linux session's graphics run on (mitcad#2031, GitHub
// mitcad/Mitcad#434), for the start-up's "Graphics environment:" line after
// "Display platform:": the session type and desktop, the graphics cards
// the kernel lists (a laptop with Intel and NVIDIA has two), the variables
// that send OpenGL to another card (NVIDIA's render offload, Mesa's
// DRI_PRIME) and those that scale Qt's window. The GPU that draws is the
// "OpenGL renderer:" line once the 3D view starts; this line says what
// else there was to choose from and what the launch asked for.
// Plain Qt Core, so that app.unit tests it on every platform.
#pragma once

#include <QString>
#include <QStringList>

#include <vector>

namespace mitcad {

// A graphics card as the kernel lists it (/sys/class/drm/cardN).
struct GraphicsCard {
  QString name;        // "card1"
  QString vendor;      // "NVIDIA", "Intel", "AMD", or "vendor 0x1234"
  QString driver;      // the kernel driver ("nvidia", "i915"); empty: none named
  bool bootDisplay = false; // the card the firmware started the display on
  QString address{};        // its PCI address, "0000:01:00.0"; empty: not PCI
  QString ids{};            // its PCI vendor and device, "10DE:1C8D"
};

struct GraphicsEnvironment {
  QString sessionType; // XDG_SESSION_TYPE ("wayland", "x11")
  QString desktop;     // XDG_CURRENT_DESKTOP ("GNOME", "KDE")
  std::vector<GraphicsCard> cards;
  // "NAME=value" of the render offload and scaling variables that are set,
  // in a fixed order.
  QStringList offload;
  QStringList scaling;
};

// The cards under `drmRoot` (normally /sys/class/drm): every "cardN"
// directory whose device names a vendor or a driver (a card without PCI,
// as on many ARM boards, has only its driver), in the order of their
// numbers.
// The vendor comes from device/vendor (or device/uevent's PCI_ID), the
// driver, the PCI address and the PCI ids from device/uevent's DRIVER,
// PCI_SLOT_NAME and PCI_ID, the boot display from
// device/boot_vga. Nothing when the folder does not exist (not Linux).
std::vector<GraphicsCard> graphicsCards(const QString& drmRoot);

// The current process's: its variables and the cards under /sys/class/drm.
GraphicsEnvironment graphicsEnvironment();

// The line after "Graphics environment: ", e.g. "session wayland (GNOME);
// cards: card0 Intel (i915, boot display), card1 NVIDIA (nvidia); render
// offload: __NV_PRIME_RENDER_OFFLOAD=1, __GLX_VENDOR_LIBRARY_NAME=nvidia;
// scaling: Qt's from the screen".
QString graphicsEnvironmentDescription(const GraphicsEnvironment& environment);

// NVIDIA's driver in two halves (mitcad#3155): the kernel module the
// running kernel loaded and the libraries a process loads for OpenGL and
// EGL (libEGL_nvidia, libnvidia-glcore, ...), whose file names carry their
// version. An update installs new libraries at once, but the running
// kernel keeps its module until the computer restarts; until then NVIDIA's
// libraries refuse the card (no EGL device, no GLX context), and OpenGL
// falls back to the software renderer without a word of why.

// The kernel module's version from the text of /sys/module/nvidia/version
// ("580.178.04") or /proc/driver/nvidia/version ("NVRM version: NVIDIA
// UNIX x86_64 Kernel Module  580.178.04  ...", also "... Open Kernel Module
// for x86_64  580.178.04 ..."); empty when the text names none.
QString nvidiaKernelModuleVersion(const QString& text);

// The version an NVIDIA library's file name carries: "580.196.07" of
// ".../libnvidia-glcore.so.580.196.07" or ".../libEGL_nvidia.so.580.196.07";
// empty for any other file (Mesa's, a soname such as "libEGL_nvidia.so.0").
QString nvidiaLibraryVersion(const QString& path);

// What is wrong when the libraries' versions are not the kernel module's,
// in words for the start-up log, e.g. "NVIDIA's kernel module is
// 580.178.04, but its graphics libraries are 580.196.07: ..."; empty when
// they agree, or when either is unknown (no NVIDIA module, no NVIDIA
// library loaded).
QString nvidiaDriverMismatch(const QString& kernelModule, const QStringList& libraryVersions);

// The current process's: the module's version read from /sys or /proc, and
// the versions of the NVIDIA libraries loaded so far (Linux; elsewhere
// empty). Called after the start-up's graphics check, which has loaded the
// EGL vendors' libraries by then.
QString currentNvidiaDriverMismatch();

} // namespace mitcad
