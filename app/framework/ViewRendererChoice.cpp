// SPDX-License-Identifier: MIT
// The 3D view's own EGL context's choice of display (mitcad#3052): see
// ViewRendererChoice.hpp.
#include "framework/ViewRendererChoice.hpp"

#include <QLatin1String>
#include <QStringList>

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

namespace {

// Whether LIBGL_ALWAYS_SOFTWARE asks for a software renderer, as Mesa reads
// it: "0", "false" and "no" ask for nothing.
bool asksForSoftware(const QString& alwaysSoftware) {
  const QString always = alwaysSoftware.trimmed().toLower();
  return !always.isEmpty() && always != QLatin1String("0") && always != QLatin1String("false") &&
         always != QLatin1String("no");
}

// The kernel's name of the card that DRI_PRIME names; empty: none of `cards`.
QString driPrimeCard(const QString& value, const std::vector<GraphicsCard>& cards) {
  if (value.startsWith(QLatin1String("pci-"))) {
    for (const GraphicsCard& card : cards) {
      QString tag = card.address.toLower();
      tag.replace(QLatin1Char(':'), QLatin1Char('_')).replace(QLatin1Char('.'), QLatin1Char('_'));
      if (!tag.isEmpty() && value.mid(4) == tag) {
        return card.name;
      }
    }
    return QString();
  }
  if (value.contains(QLatin1Char(':'))) {
    for (const GraphicsCard& card : cards) {
      if (value == card.ids.toLower()) {
        return card.name;
      }
    }
    return QString();
  }
  // The Nth card that is not the default one, which is the boot display.
  bool isNumber = false;
  int left = value.toInt(&isNumber);
  bool bootKnown = false;
  for (const GraphicsCard& card : cards) {
    bootKnown = bootKnown || card.bootDisplay;
  }
  if (!isNumber || left < 1 || !bootKnown) {
    return QString();
  }
  for (const GraphicsCard& card : cards) {
    if (!card.bootDisplay && !card.address.isEmpty() && --left == 0) {
      return card.name;
    }
  }
  return QString();
}

} // namespace

bool RenderOffload::gives(const QString& vendor, const QString& contextCard) const {
  switch (gpu) {
  case Gpu::Nvidia:
    return vendor.startsWith(QLatin1String("NVIDIA"));
  case Gpu::Card:
    return !card.isEmpty() && contextCard == card;
  case Gpu::None:
    break;
  }
  return false;
}

RenderOffload renderOffload(const OffloadLaunch& launch, const std::vector<GraphicsCard>& cards) {
  RenderOffload offload;
  if (asksForSoftware(launch.alwaysSoftware) || !launch.eglVendorFiles.isEmpty() ||
      !launch.xcbGlIntegration.isEmpty()) {
    return offload;
  }
  const QString nvOffload = launch.nvOffload.trimmed();
  const QString nvProvider = launch.nvProvider.trimmed();
  const QString glxVendor = launch.glxVendor.trimmed();
  const bool nvidiaAsked = (!nvOffload.isEmpty() && nvOffload != QLatin1String("0")) || !nvProvider.isEmpty();
  if (nvidiaAsked && (glxVendor.isEmpty() || glxVendor == QLatin1String("nvidia"))) {
    offload.gpu = RenderOffload::Gpu::Nvidia;
    QStringList variables;
    if (!nvOffload.isEmpty()) {
      variables << QStringLiteral("__NV_PRIME_RENDER_OFFLOAD=%1").arg(nvOffload);
    }
    if (!nvProvider.isEmpty()) {
      variables << QStringLiteral("__NV_PRIME_RENDER_OFFLOAD_PROVIDER=%1").arg(nvProvider);
    }
    if (!glxVendor.isEmpty()) {
      variables << QStringLiteral("__GLX_VENDOR_LIBRARY_NAME=%1").arg(glxVendor);
    }
    offload.variables = variables.join(QStringLiteral(", "));
    return offload;
  }
  // "!" after a card (Mesa's, for Vulkan) hides the others.
  QString value = launch.driPrime.trimmed().toLower();
  if (value.endsWith(QLatin1Char('!'))) {
    value.chop(1);
  }
  if (value.isEmpty() || value == QLatin1String("0")) {
    return offload;
  }
  offload.gpu = RenderOffload::Gpu::Card;
  offload.card = driPrimeCard(value, cards);
  offload.variables = QStringLiteral("DRI_PRIME=%1").arg(launch.driPrime.trimmed());
  return offload;
}

ViewRendererChoice::Offer ViewRendererChoice::offer(int index, const QString& renderer, const QString& vendor,
                                                    const QString& card) {
  const bool software = isSoftwareRenderer(renderer);
  if (!software && (!m_offload.asked() || m_offload.gives(vendor, card))) {
    m_chosen = index;
    m_software = false;
    return Offer::KeepAndStop;
  }
  // The first one, and a graphics card in place of a software renderer.
  if (m_chosen >= 0 && (software || !m_software)) {
    return Offer::Discard;
  }
  m_chosen = index;
  m_software = software;
  return Offer::Keep;
}

bool looksForGraphicsCard(const GraphicsCardStart& start) {
  if (start.windowRenderer.isEmpty() || !isSoftwareRenderer(start.windowRenderer) || start.tried) {
    return false;
  }
  return !asksForSoftware(start.alwaysSoftware) && start.eglVendorFiles.isEmpty() && start.xcbGlIntegration.isEmpty();
}

bool startsAgainForGraphicsCard(const GraphicsCardStart& start, bool made, bool software) {
  return looksForGraphicsCard(start) && made && !software;
}

} // namespace mitcad
