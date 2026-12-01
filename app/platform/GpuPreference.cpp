// SPDX-License-Identifier: MIT
#include "GpuPreference.hpp"

#include <algorithm>

namespace mitcad {

namespace {

bool hasVendor(const std::vector<GraphicsAdapter>& adapters, unsigned vendor) {
  return std::any_of(adapters.begin(), adapters.end(),
                     [vendor](const GraphicsAdapter& adapter) { return adapter.vendor == vendor; });
}

} // namespace

GpuPreferenceMode gpuPreferenceMode(const QString& value, bool* known) {
  const QString text = value.trimmed().toLower();
  if (known != nullptr) {
    *known = true;
  }
  if (text == QLatin1String("default") || text == QLatin1String("integrated") || text == QLatin1String("off") ||
      text == QLatin1String("0")) {
    return GpuPreferenceMode::Default;
  }
  if (text == QLatin1String("high-performance") || text == QLatin1String("dedicated") ||
      text == QLatin1String("on") || text == QLatin1String("1")) {
    return GpuPreferenceMode::HighPerformance;
  }
  if (known != nullptr && !text.isEmpty() && text != QLatin1String("auto")) {
    *known = false;
  }
  return GpuPreferenceMode::Automatic;
}

QString graphicsAdaptersSignature(const std::vector<GraphicsAdapter>& adapters) {
  QStringList ids;
  for (const GraphicsAdapter& adapter : adapters) {
    ids << (adapter.id.isEmpty() ? QStringLiteral("VEN_%1").arg(adapter.vendor, 4, 16, QLatin1Char('0')).toUpper()
                                 : adapter.id.toUpper());
  }
  ids.sort();
  return ids.join(QLatin1Char(';'));
}

QString graphicsAdaptersText(const std::vector<GraphicsAdapter>& adapters) {
  if (adapters.empty()) {
    return QStringLiteral("none found");
  }
  QStringList parts;
  for (const GraphicsAdapter& adapter : adapters) {
    const QString name = adapter.name.isEmpty() ? QStringLiteral("unnamed") : adapter.name;
    parts << (adapter.id.isEmpty() ? name : QStringLiteral("%1 (%2)").arg(name, adapter.id));
  }
  return parts.join(QStringLiteral(", "));
}

GpuRequest chooseGpuRequest(const std::vector<GraphicsAdapter>& adapters, GpuPreferenceMode mode,
                            const QString& ineffectiveSignature) {
  GpuRequest request;
  switch (mode) {
  case GpuPreferenceMode::Default:
    request.reason = QStringLiteral("MITCAD_GPU_PREFERENCE asks for the default GPU");
    return request;
  case GpuPreferenceMode::HighPerformance:
    request.nvidia = true;
    request.amd = true;
    request.reason = QStringLiteral("MITCAD_GPU_PREFERENCE asks for the high-performance GPU");
    return request;
  case GpuPreferenceMode::Automatic: break;
  }
  const bool nvidia = hasVendor(adapters, kGpuVendorNvidia);
  const bool amd = hasVendor(adapters, kGpuVendorAmd);
  if (adapters.size() < 2) {
    request.reason = QStringLiteral("fewer than two graphics cards");
    return request;
  }
  if (!nvidia && !amd) {
    request.reason = QStringLiteral("no NVIDIA or AMD card among the graphics cards");
    return request;
  }
  if (!ineffectiveSignature.isEmpty() && ineffectiveSignature == graphicsAdaptersSignature(adapters)) {
    request.reason = QStringLiteral("an earlier request did not move the 3D view onto the dedicated GPU");
    return request;
  }
  request.nvidia = nvidia;
  request.amd = amd;
  request.reason = QStringLiteral("two graphics cards");
  return request;
}

bool rendererOnRequestedGpu(const GpuRequest& request, const QString& renderer) {
  const auto has = [&renderer](const char* word) {
    return renderer.contains(QLatin1String(word), Qt::CaseInsensitive);
  };
  if (request.nvidia && (has("NVIDIA") || has("GeForce") || has("Quadro") || has("RTX"))) {
    return true;
  }
  return request.amd && (has("AMD") || has("Radeon") || has("ATI "));
}

} // namespace mitcad
