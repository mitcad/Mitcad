// SPDX-License-Identifier: MIT
// The 3D view's own EGL context's choice of display (mitcad#3052): see
// ViewRendererChoice.hpp.
#include "framework/ViewRendererChoice.hpp"

#include <QLatin1String>

namespace mitcad {

bool isSoftwareRenderer(const QString& renderer) {
  const QString name = renderer.trimmed().toLower();
  // "llvmpipe (LLVM 23.1.4, 256 bits)", "zink (llvmpipe ...)",
  // "softpipe", "Software Rasterizer", "swrast", "D3D12 (Microsoft Basic
  // Render Driver)".
  static const char* const words[] = {"llvmpipe", "softpipe", "software rasterizer", "swrast",
                                      "basic render driver"};
  for (const char* word : words) {
    if (name.contains(QLatin1String(word))) {
      return true;
    }
  }
  // OpenSWR: "SWR (LLVM 12.0.0, 256 bits)".
  return name == QLatin1String("swr") || name.startsWith(QLatin1String("swr "));
}

ViewRendererChoice::Offer ViewRendererChoice::offer(int index, const QString& renderer) {
  if (!isSoftwareRenderer(renderer)) {
    m_chosen = index;
    m_software = false;
    return Offer::KeepAndStop;
  }
  if (m_chosen >= 0) {
    return Offer::Discard;
  }
  m_chosen = index;
  m_software = true;
  return Offer::Keep;
}

} // namespace mitcad
