// SPDX-License-Identifier: MIT
#include "SketchFieldStyle.hpp"

#include "../framework/Theme.hpp"

#include <QLatin1Char>
#include <QString>

#include <algorithm>

namespace mitcad::sketch {

QString valueFieldStyle(bool invalid, bool dark) {
  const auto value = [dark](ColorRole role) { return themeColor(role, dark).name(); };
  // The light field keeps its near-white background as before (mitcad#2086);
  // the dark one is the dark surface, opaque.
  const QString background = invalid ? value(ColorRole::ErrorFill)
                             : dark  ? value(ColorRole::Surface)
                                     : QStringLiteral("rgba(255, 255, 255, 240)");
  return QStringLiteral("QLineEdit { background: %1; color: %2; border: 1px solid %3;"
                        " border-radius: 3px; padding: 1px 4px; selection-background-color: %4;"
                        " selection-color: %5; }")
      .arg(background, value(ColorRole::Text), invalid ? value(ColorRole::ErrorBorder) : value(ColorRole::Hover),
           value(ColorRole::Action), value(ColorRole::AccentText));
}

QString sizeSwitchStyle(bool dark) {
  const auto value = [dark](ColorRole role) { return themeColor(role, dark).name(); };
  return QStringLiteral("QToolButton { background: transparent; color: %1; border: none; border-radius: 2px;"
                        " padding: 0px 3px; }"
                        " QToolButton:checked { background: %2; color: %3; }")
      .arg(value(ColorRole::Text), value(ColorRole::Action), value(ColorRole::AccentText));
}

QString fieldLabelStyle(bool dark) {
  return QStringLiteral("QLabel { color: %1; background: %2; padding: 2px 4px; }")
      .arg(themeColor(ColorRole::Text, dark).name(), themeColor(ColorRole::Surface, dark).name());
}

QString editorNameStyle(bool dark) {
  if (!dark) {
    return QStringLiteral("color: palette(mid); background: transparent; padding-left: 4px;");
  }
  return QStringLiteral("color: %1; background: transparent; padding-left: 4px;")
      .arg(themeColor(ColorRole::TextSecondary, true).name());
}

} // namespace mitcad::sketch

// The width a drawing tool's numeric value field starts at (mitcad#5161).
namespace mitcad::sketch {

namespace {

// The room `characters` digits take as `metrics` draw them.
int digitsWidth(int characters, const QFontMetrics& metrics) {
  return metrics.horizontalAdvance(QString(characters, QLatin1Char('0')));
}

} // namespace

int valueFieldDefaultCharacters(const QFontMetrics& metrics) {
  const int room = kValueFieldWidth - kValueFieldFrame - kValueFieldIconButton;
  int characters = kMinValueFieldCharacters;
  // At most a character per pixel: the loop ends for any font.
  while (characters < room && digitsWidth(characters + 1, metrics) <= room) {
    ++characters;
  }
  return characters;
}

int valueFieldWidth(int characters, const QFontMetrics& metrics) {
  if (characters <= 0 || characters >= valueFieldDefaultCharacters(metrics)) {
    return kValueFieldWidth;
  }
  const int counted = std::max(characters, kMinValueFieldCharacters);
  return std::min(kValueFieldWidth, kValueFieldFrame + kValueFieldIconButton + digitsWidth(counted, metrics));
}

} // namespace mitcad::sketch
