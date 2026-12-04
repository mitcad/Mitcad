// SPDX-License-Identifier: MIT
#include "view/PointerPreference.hpp"

#include <QSettings>
#include <QVariant>

namespace mitcad {
namespace {

constexpr const char* kKey = "view/highContrastPointer";

} // namespace

bool savedHighContrastPointer() { return QSettings().value(QLatin1String(kKey), false).toBool(); }

bool saveHighContrastPointer(bool on) {
  if (on == savedHighContrastPointer()) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(QLatin1String(kKey), on);
  }
  emit PointerNotifier::instance().changed(on);
  return true;
}

PointerNotifier& PointerNotifier::instance() {
  static PointerNotifier notifier;
  return notifier;
}

} // namespace mitcad
