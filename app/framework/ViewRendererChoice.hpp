// SPDX-License-Identifier: MIT
// Which EGL display the 3D view's own EGL context is made on, where Qt
// composes the window with GLX (mitcad#3052, GitHub mitcad/Mitcad#1022;
// framework/GraphicsStart.hpp, ViewEglContext).
//
// ViewEglContext::make tries EGL's default display, every EGL device and
// Mesa's surfaceless platform in that order and reads each context's
// GL_RENDERER. Under libglvnd the default display is the first vendor's
// that answers for it, which on a computer with NVIDIA's and Mesa's EGL
// vendors can be Mesa's software renderer (llvmpipe) while the graphics
// card's own device is listed as well: the view then drew on the CPU. A
// context on a graphics card wins over one on a software renderer,
// whatever their order; the first hardware one ends the search, so a
// default display that is a graphics card stays the choice, and where no
// candidate gives a hardware renderer the first software one is used.
// A launch with a render offload (prime-run, DRI_PRIME) asks for one graphics
// card: that one ends the search instead of the first (mitcad#8180,
// RenderOffload).
// Plain Qt Core, no EGL: read by the unit test view_renderer_choice.
#pragma once

#include "framework/GraphicsEnvironment.hpp"

#include <QString>

#include <utility>
#include <vector>

namespace mitcad {

// Whether `renderer` (a context's GL_RENDERER) names a software rasterizer:
// Mesa's llvmpipe (also under zink or a virtual GPU), softpipe, swrast and
// its "Software Rasterizer", OpenSWR, and the Microsoft Basic Render Driver
// of a WSL graphics stack. An empty name counts as a graphics card's.
bool isSoftwareRenderer(const QString& renderer);

// The graphics card that the launch asks for with a render offload
// (mitcad#8180, GitHub mitcad/Mitcad#2161: prime-run on a laptop with Intel's and
// NVIDIA's cards, where the first graphics card, Intel's, drew the view).
struct RenderOffload {
  enum class Gpu {
    None,   // no offload asked for
    Nvidia, // the one that NVIDIA's driver draws on
    Card    // the kernel's card `card`
  };
  Gpu gpu = Gpu::None;
  // "card1"; empty where DRI_PRIME names no card of this computer.
  QString card;
  // The variables that ask for it, for the log: "DRI_PRIME=1".
  QString variables;

  bool asked() const { return gpu != Gpu::None; }
  // Whether a context is on that card: `vendor`, its GL_VENDOR, and `card`,
  // the kernel's name of its EGL device's card (empty: not known).
  bool gives(const QString& vendor, const QString& contextCard) const;
};

// The launch's variables, each as the user set it.
struct OffloadLaunch {
  QString nvOffload;  // __NV_PRIME_RENDER_OFFLOAD
  QString nvProvider; // __NV_PRIME_RENDER_OFFLOAD_PROVIDER
  QString glxVendor;  // __GLX_VENDOR_LIBRARY_NAME
  QString driPrime;   // DRI_PRIME
  // A renderer that the user chose is kept: no offload then.
  QString alwaysSoftware;   // LIBGL_ALWAYS_SOFTWARE
  QString eglVendorFiles;   // __EGL_VENDOR_LIBRARY_FILENAMES
  QString xcbGlIntegration; // QT_XCB_GL_INTEGRATION
};

// What the launch asks for, among `cards` (graphicsCards()). NVIDIA's offload
// goes before DRI_PRIME, whose forms are Mesa's: a number N for the Nth card
// that is not the boot display, pci-0000_01_00_0, and vendor:device.
RenderOffload renderOffload(const OffloadLaunch& launch, const std::vector<GraphicsCard>& cards);

// The choice among the candidates whose contexts were made, offered in the
// order they are tried.
class ViewRendererChoice {
public:
  enum class Offer {
    Discard,    // no better than the one kept: drop it
    Keep,       // the best so far: keep it in place of any kept one, and try the next
    KeepAndStop // the one to draw on: keep it in place of any kept one, and stop
  };

  // Without an offload the first graphics card ends the search. With one the
  // card it asks for does, and the first graphics card is kept until then.
  explicit ViewRendererChoice(RenderOffload offload = RenderOffload()) : m_offload(std::move(offload)) {}

  // Candidate `index` made a context that draws on `renderer`; `vendor` and
  // `card` as RenderOffload::gives takes them.
  Offer offer(int index, const QString& renderer, const QString& vendor = QString(), const QString& card = QString());
  // Whether a candidate known to be a software renderer before its context
  // is made (an EGL device with EGL_MESA_device_software) can be skipped:
  // a context is kept already, and a software one cannot replace it.
  bool skipsSoftware() const { return m_chosen >= 0; }
  // The kept candidate's index; -1 while none is kept.
  int chosen() const { return m_chosen; }
  // Whether the kept candidate draws on a software renderer.
  bool software() const { return m_software; }

private:
  RenderOffload m_offload;
  int m_chosen = -1;
  bool m_software = false;
};

// A start whose window draws on a software renderer while a graphics card
// answers EGL (mitcad#8086, GitHub mitcad/Mitcad#2133): on X11 with Qt's EGL
// integration the window's display is the X11 one, which libglvnd can give to
// Mesa's llvmpipe on a computer whose card (a Quadro K4100M) has an EGL device
// of its own, and the 3D view drew where the window did. MitCad then starts
// again on X11 with GLX, where the view has a context of its own on the card
// (ViewEglContext). What the decision reads:
struct GraphicsCardStart {
  // The GL_RENDERER the window draws on through Qt's EGL integration on X11;
  // empty for any other window (GLX, Wayland).
  QString windowRenderer;
  // The launch's own variables: LIBGL_ALWAYS_SOFTWARE,
  // __EGL_VENDOR_LIBRARY_FILENAMES, and QT_XCB_GL_INTEGRATION as the start
  // found it. Each is the user's choice of a renderer and is kept.
  QString alwaysSoftware;
  QString eglVendorFiles;
  QString xcbGlIntegration;
  // A start of this run was for the card already.
  bool tried = false;
};

// Whether a graphics card is to be looked for in place of that renderer.
bool looksForGraphicsCard(const GraphicsCardStart& start);

// Whether to start again for the card, once the displays were tried: `made`,
// whether one gave a context, `software`, whether that one draws on a software
// renderer (ViewRendererChoice).
bool startsAgainForGraphicsCard(const GraphicsCardStart& start, bool made, bool software);

} // namespace mitcad
