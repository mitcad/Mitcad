// SPDX-License-Identifier: MIT
#include "KeepSelection.hpp"

#include <QSettings>

namespace mitcad::sketch {

QString keepSelectionAfterConstraintKey() { return QStringLiteral("sketch/keepSelectionAfterConstraint"); }

bool keepSelectionAfterConstraint() { return QSettings().value(keepSelectionAfterConstraintKey(), true).toBool(); }

bool storeKeepSelectionAfterConstraint(bool on) {
  const bool before = keepSelectionAfterConstraint();
  QSettings().setValue(keepSelectionAfterConstraintKey(), on);
  return on != before;
}

} // namespace mitcad::sketch
