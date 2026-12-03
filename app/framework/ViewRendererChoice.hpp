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
// Plain Qt Core, no EGL: read by the unit test view_renderer_choice.
#pragma once

#include <QString>

namespace mitcad {

// Whether `renderer` (a context's GL_RENDERER) names a software rasterizer:
// Mesa's llvmpipe (also under zink or a virtual GPU), softpipe, swrast and
// its "Software Rasterizer", OpenSWR, and the Microsoft Basic Render Driver
// of a WSL graphics stack. An empty name counts as a graphics card's.
bool isSoftwareRenderer(const QString& renderer);

// The choice among the candidates whose contexts were made, offered in the
// order they are tried.
class ViewRendererChoice {
public:
  enum class Offer {
    Discard,    // a software renderer after another kept one: drop it
    Keep,       // the first software renderer: keep it, and try the next
    KeepAndStop // a graphics card: keep it in place of any kept one, and stop
  };

  // Candidate `index` made a context that draws on `renderer`.
  Offer offer(int index, const QString& renderer);
  // Whether a candidate known to be a software renderer before its context
  // is made (an EGL device with EGL_MESA_device_software) can be skipped:
  // a context is kept already, and a software one cannot replace it.
  bool skipsSoftware() const { return m_chosen >= 0; }
  // The kept candidate's index; -1 while none is kept.
  int chosen() const { return m_chosen; }
  // Whether the kept candidate draws on a software renderer.
  bool software() const { return m_software; }

private:
  int m_chosen = -1;
  bool m_software = false;
};

} // namespace mitcad
