// SPDX-License-Identifier: MIT
#include "SelectChipStyle.hpp"

#include <QColor>

#include "Theme.hpp"

namespace mitcad {

QString selectChipStyleSheet(const QPalette& palette, int radius) {
  // The text on the accent (AccentText, mitcad#2727): near black on the
  // dark theme's light accent.
  const QColor accent = accentColor(palette);
  const QColor accentText = accentTextColor(palette);
  return QStringLiteral(
             "QPushButton { border: 1px solid rgba(128, 128, 128, 70); background: rgba(128, 128, 128, 25);"
             " border-radius: %3px; padding: 0 12px; }"
             "QPushButton:hover { background: rgba(128, 128, 128, 55); }"
             "QPushButton:checked { border: 1px solid %1; background: %1; color: %2; }"
             "QPushButton[missing=\"true\"]:!checked { border: 1px solid %4; color: %4; }"
             "QPushButton[warned=\"true\"]:!checked { border: 1px solid %5; color: %5; }")
      .arg(accent.name(), accentText.name())
      .arg(radius)
      .arg(errorColor(palette).name(), warningColor(palette).name());
}

} // namespace mitcad
