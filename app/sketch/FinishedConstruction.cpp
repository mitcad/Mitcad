// SPDX-License-Identifier: MIT
#include "FinishedConstruction.hpp"

#include <QLatin1String>
#include <QSettings>
#include <QVariant>

namespace mitcad::sketch {

namespace {

const char* const kHideFinishedConstructionSetting = "sketch/hideFinishedConstruction";

} // namespace

bool hideFinishedConstruction() {
  return QSettings().value(QLatin1String(kHideFinishedConstructionSetting), false).toBool();
}

void storeHideFinishedConstruction(bool on) {
  QSettings().setValue(QLatin1String(kHideFinishedConstructionSetting), on);
}

bool leavesOutConstructionOf(bool hiding, bool edited, bool inputTakesSketchCurves) {
  return hiding && !edited && !inputTakesSketchCurves;
}

bool isLeftOutConstruction(bool construction, const QString& geometry, bool centerline, bool projected) {
  return construction && geometry != QLatin1String("point") && geometry != QLatin1String("text") && !centerline &&
         !projected;
}

} // namespace mitcad::sketch
