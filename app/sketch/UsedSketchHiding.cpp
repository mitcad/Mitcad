// SPDX-License-Identifier: MIT
#include "UsedSketchHiding.hpp"

#include <QLatin1String>
#include <QSettings>
#include <QVariant>

namespace mitcad::sketch {

namespace {

const char* const kHideUsedSketchesSetting = "sketch/hideUsedSketches";

} // namespace

QString usedSketchHidingId(UsedSketchHiding choice) {
  switch (choice) {
  case UsedSketchHiding::None:
    return QStringLiteral("none");
  case UsedSketchHiding::NonConstruction:
    return QStringLiteral("non_construction");
  case UsedSketchHiding::All:
    break;
  }
  return QStringLiteral("all");
}

UsedSketchHiding usedSketchHidingOf(const QString& id) {
  // The check box of mitcad#2393 saved a bool: off is None, on All.
  if (id == QStringLiteral("none") || id == QStringLiteral("false")) {
    return UsedSketchHiding::None;
  }
  if (id == QStringLiteral("non_construction")) {
    return UsedSketchHiding::NonConstruction;
  }
  return UsedSketchHiding::All;
}

UsedSketchHiding usedSketchHiding() {
  return usedSketchHidingOf(QSettings().value(QLatin1String(kHideUsedSketchesSetting)).toString());
}

void storeUsedSketchHiding(UsedSketchHiding choice) {
  QSettings().setValue(QLatin1String(kHideUsedSketchesSetting), usedSketchHidingId(choice));
}

} // namespace mitcad::sketch
