// SPDX-License-Identifier: MIT
#include "SimulationPreferences.hpp"

#include <QLatin1String>
#include <QSettings>

namespace mitcad::simulate {

namespace {

const char* const kGpuSetting = "simulate/gpu";
const char* const kGlyphStyleSetting = "simulate/glyphStyle";

} // namespace

bool gpuAllowed() { return QSettings().value(QLatin1String(kGpuSetting), true).toBool(); }

void setGpuAllowed(bool on) {
  if (on == gpuAllowed()) {
    return;
  }
  QSettings().setValue(QLatin1String(kGpuSetting), on);
}

QString glyphStyleId(GlyphStyle style) {
  return style == GlyphStyle::Shaded ? QStringLiteral("shaded") : QStringLiteral("lines");
}

GlyphStyle glyphStyleFromId(const QString& id) {
  return id == glyphStyleId(GlyphStyle::Shaded) ? GlyphStyle::Shaded : GlyphStyle::Lines;
}

GlyphStyle glyphStyle() { return glyphStyleFromId(QSettings().value(QLatin1String(kGlyphStyleSetting)).toString()); }

bool setGlyphStyle(GlyphStyle style) {
  if (style == glyphStyle()) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(QLatin1String(kGlyphStyleSetting), glyphStyleId(style));
  }
  emit GlyphStyleNotifier::instance().changed();
  return true;
}

GlyphStyleNotifier& GlyphStyleNotifier::instance() {
  static GlyphStyleNotifier notifier;
  return notifier;
}

} // namespace mitcad::simulate
