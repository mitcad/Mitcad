// SPDX-License-Identifier: MIT
#include "BodyReferenceConstruction.hpp"

#include <QSettings>

namespace mitcad::sketch {

QString projectBodyReferencesAsConstructionKey() {
  return QStringLiteral("sketch/projectBodyReferencesAsConstruction");
}

bool projectBodyReferencesAsConstruction() {
  return QSettings().value(projectBodyReferencesAsConstructionKey(), false).toBool();
}

bool storeProjectBodyReferencesAsConstruction(bool on) {
  const bool before = projectBodyReferencesAsConstruction();
  QSettings().setValue(projectBodyReferencesAsConstructionKey(), on);
  return on != before;
}

} // namespace mitcad::sketch
