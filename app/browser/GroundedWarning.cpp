// SPDX-License-Identifier: MIT
// Warn when no component is grounded (mitcad#6027): the setting, the rule
// and the message (GroundedWarning.hpp).
#include "GroundedWarning.hpp"

#include <QCoreApplication>
#include <QSettings>

namespace mitcad {
namespace {
const char* const kWarnNoGroundedSetting = "assembly/warnNoGroundedComponent";
} // namespace

bool warnNoGroundedComponent() {
  return QSettings().value(QLatin1String(kWarnNoGroundedSetting), false).toBool();
}

bool setWarnNoGroundedComponent(bool on) {
  const QString key = QLatin1String(kWarnNoGroundedSetting);
  QSettings settings;
  if (settings.contains(key) && settings.value(key).toBool() == on) {
    return false;
  }
  const bool changed = warnNoGroundedComponent() != on;
  settings.setValue(key, on);
  return changed;
}

bool lacksGroundedComponent(const QVector<DocumentSnapshot::Occurrence>& occurrences) {
  if (occurrences.isEmpty()) {
    return false;
  }
  for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
    if (occurrence.grounded) {
      return false;
    }
  }
  return true;
}

QString noGroundedComponentMessage() {
  return QCoreApplication::translate("GroundedWarning",
                                     "This design has no grounded component, so a drag can move every component. "
                                     "To keep one in place, right-click it in the Browser and choose Ground.");
}

} // namespace mitcad
