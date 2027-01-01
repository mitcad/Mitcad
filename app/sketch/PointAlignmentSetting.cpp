// SPDX-License-Identifier: MIT
#include "PointAlignmentSetting.hpp"

#include <QSettings>
#include <QString>

namespace mitcad::sketch {

bool snapToPointAlignment() { return QSettings().value(QStringLiteral("sketch/pointAlignment"), true).toBool(); }

void saveSnapToPointAlignment(bool on) { QSettings().setValue(QStringLiteral("sketch/pointAlignment"), on); }

} // namespace mitcad::sketch
