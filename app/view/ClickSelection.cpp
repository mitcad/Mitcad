// SPDX-License-Identifier: MIT
#include "view/ClickSelection.hpp"

#include <QLatin1String>
#include <QSettings>
#include <QVariant>

namespace mitcad {
namespace {

constexpr const char* kKey = "view/clickAddsToSelection";

} // namespace

bool viewClickAddsToSelection() { return QSettings().value(QLatin1String(kKey), false).toBool(); }

bool saveViewClickAddsToSelection(bool on) {
  if (on == viewClickAddsToSelection()) {
    return false;
  }
  QSettings().setValue(QLatin1String(kKey), on);
  return true;
}

bool clickKeepsSelection(const ClickSelectionRule& rule, bool pickedSomething, Qt::KeyboardModifiers modifiers) {
  // Ctrl or Shift adds everywhere, sketch mode included (mitcad#3607,
  // GitHub mitcad/Mitcad#1219); Shift there also widens the click to the
  // filter's empty rows, which the view decides before the pick arrives.
  const bool addingKey = bool(modifiers & (Qt::ControlModifier | Qt::ShiftModifier));
  if (rule.clickAdds && !rule.window) {
    return pickedSomething || addingKey;
  }
  return addingKey;
}

} // namespace mitcad
