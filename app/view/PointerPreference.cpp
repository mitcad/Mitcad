// SPDX-License-Identifier: MIT
#include "view/PointerPreference.hpp"

#include <QSettings>
#include <QVariant>

namespace mitcad {
namespace {

constexpr const char* kKey = "view/highContrastPointer";
constexpr const char* kSketchPenKey = "view/sketchPenPointer";         // mitcad#3911
constexpr const char* kSketchCrossKey = "view/sketchPrecisionCross"; // mitcad#4442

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

// Off by default since mitcad#4442: the system's arrow.
bool savedSketchPenPointer() { return QSettings().value(QLatin1String(kSketchPenKey), false).toBool(); }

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

bool savedSketchPrecisionCross() { return QSettings().value(QLatin1String(kSketchCrossKey), false).toBool(); }

bool saveSketchPrecisionCross(bool on) {
  if (on == savedSketchPrecisionCross()) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(QLatin1String(kSketchCrossKey), on);
  }
  emit PointerNotifier::instance().sketchCrossChanged(on);
  return true;
}

PointerNotifier& PointerNotifier::instance() {
  static PointerNotifier notifier;
  return notifier;
}

} // namespace mitcad
