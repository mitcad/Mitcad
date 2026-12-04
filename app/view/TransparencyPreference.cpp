// SPDX-License-Identifier: MIT
#include "view/TransparencyPreference.hpp"

#include <algorithm>

#include <QSettings>
#include <QVariant>

namespace mitcad {
namespace {

constexpr const char* kKey = "view/transparency";

} // namespace

int boundedTransparency(int percent) { return std::clamp(percent, kMinTransparency, kMaxTransparency); }

int savedTransparency() {
  bool number = false;
  const int percent = QSettings().value(QLatin1String(kKey)).toInt(&number);
  return number ? boundedTransparency(percent) : kDefaultTransparency;
}

bool saveTransparency(int percent) {
  const int level = boundedTransparency(percent);
  if (level == savedTransparency()) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(QLatin1String(kKey), level);
  }
  emit TransparencyNotifier::instance().changed(level);
  return true;
}

TransparencyNotifier& TransparencyNotifier::instance() {
  static TransparencyNotifier notifier;
  return notifier;
}

} // namespace mitcad
