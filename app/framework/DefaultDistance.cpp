// SPDX-License-Identifier: MIT
#include "DefaultDistance.hpp"

#include <cmath>

#include <QLatin1String>
#include <QSettings>

#include "LengthUnits.hpp"

namespace mitcad {
namespace {

constexpr const char* kKey = "panels/defaultDistance";

} // namespace

std::optional<double> defaultDistanceFrom(const QString& text, const QString& bareUnit) {
  const std::optional<double> millimetres = plainLength(text.trimmed(), bareUnit);
  if (!millimetres || !std::isfinite(*millimetres) || *millimetres < 0.0 ||
      *millimetres > kMaxDefaultDistanceMillimetres) {
    return std::nullopt;
  }
  return *millimetres;
}

QString defaultDistanceText(double value, const QString& unit) {
  if (!std::isfinite(value) || !(value > 0.0)) {
    return QString();
  }
  return exactLengthText(value * lengthUnitSize(unit), unit);
}

QString savedDefaultDistanceText() { return QSettings().value(QLatin1String(kKey)).toString().trimmed(); }

std::optional<double> savedDefaultDistance() {
  const QString text = savedDefaultDistanceText();
  if (text.isEmpty()) {
    return std::nullopt;
  }
  const std::optional<double> millimetres = defaultDistanceFrom(text, QStringLiteral("mm"));
  if (!millimetres || !(*millimetres > 0.0)) {
    return std::nullopt;
  }
  return millimetres;
}

bool saveDefaultDistance(double value, const QString& unit) {
  const QString text = defaultDistanceText(value, unit);
  QSettings settings;
  if (text.isEmpty()) {
    if (!settings.contains(QLatin1String(kKey))) {
      return false;
    }
    settings.remove(QLatin1String(kKey));
    return true;
  }
  if (settings.value(QLatin1String(kKey)).toString() == text) {
    return false;
  }
  settings.setValue(QLatin1String(kKey), text);
  return true;
}

QString defaultDistanceStart(const std::optional<double>& millimetres, const QString& designUnit,
                             double stepMinimum, bool aboveMinimum) {
  if (!millimetres || !std::isfinite(*millimetres) || !(*millimetres > 0.0)) {
    return QString();
  }
  if (*millimetres < stepMinimum || (aboveMinimum && *millimetres <= stepMinimum)) {
    return QString();
  }
  return exactLengthText(*millimetres, designUnit);
}

} // namespace mitcad
