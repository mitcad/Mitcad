// SPDX-License-Identifier: MIT
#include "ChoiceDropDowns.hpp"

#include <QLatin1String>
#include <QSettings>
#include <QVariant>

namespace mitcad {

bool choiceDropDownsPreferred() {
  return QSettings().value(QLatin1String(kChoiceDropDownsSetting), false).toBool();
}

bool saveChoiceDropDownsPreferred(bool on) {
  if (choiceDropDownsPreferred() == on) {
    return false;
  }
  QSettings().setValue(QLatin1String(kChoiceDropDownsSetting), on);
  emit ChoiceDropDownsNotifier::instance().choiceDropDownsChanged();
  return true;
}

ChoiceDropDownsNotifier& ChoiceDropDownsNotifier::instance() {
  static ChoiceDropDownsNotifier notifier;
  return notifier;
}

} // namespace mitcad
