// SPDX-License-Identifier: MIT
#include "view/ShadedBrightnessPreference.hpp"

#include <algorithm>

#include <QSettings>
#include <QVariant>

namespace mitcad {
namespace {

constexpr const char* kKey = "view/darkShadedBrightness";

} // namespace

int boundedShadedBrightness(int percent) {
  return std::clamp(percent, kMinShadedBrightness, kMaxShadedBrightness);
}

int savedDarkShadedBrightness() {
  bool number = false;
  const int percent = QSettings().value(QLatin1String(kKey)).toInt(&number);
  return number ? boundedShadedBrightness(percent) : kDefaultDarkShadedBrightness;
}

bool saveDarkShadedBrightness(int percent) {
  const int level = boundedShadedBrightness(percent);
  if (level == savedDarkShadedBrightness()) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(QLatin1String(kKey), level);
  }
  emit ShadedBrightnessNotifier::instance().changed(level);
  return true;
}

int shadedBrightnessFor(bool dark, int darkLevel) {
  return dark ? boundedShadedBrightness(darkLevel) : kStandardShadedBrightness;
}

ShadedBrightnessNotifier& ShadedBrightnessNotifier::instance() {
  static ShadedBrightnessNotifier notifier;
  return notifier;
}

} // namespace mitcad
