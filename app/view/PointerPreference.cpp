// SPDX-License-Identifier: MIT
#include "view/PointerPreference.hpp"

#include <QSettings>
#include <QVariant>

namespace mitcad {
namespace {

constexpr const char* kKey = "view/highContrastPointer";
constexpr const char* kSketchPenKey = "view/sketchPenPointer"; // mitcad#3911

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

bool savedSketchPenPointer() { return QSettings().value(QLatin1String(kSketchPenKey), true).toBool(); }

bool saveSketchPenPointer(bool on) {
  if (on == savedSketchPenPointer()) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(QLatin1String(kSketchPenKey), on);
  }
  emit PointerNotifier::instance().sketchPenChanged(on);
  return true;
}

PointerNotifier& PointerNotifier::instance() {
  static PointerNotifier notifier;
  return notifier;
}

} // namespace mitcad
