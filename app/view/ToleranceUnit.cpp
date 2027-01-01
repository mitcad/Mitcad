// SPDX-License-Identifier: MIT
#include "ToleranceUnit.hpp"

#include <algorithm>
#include <cmath>

#include "../framework/LengthUnits.hpp"

namespace mitcad {

ToleranceUnit toleranceUnit(const QString& symbol) {
  ToleranceUnit unit;
  const double size = lengthUnitSize(symbol);
  if (size == 1.0) {
    // Millimetres, or a unit the table does not know: the fields as before.
    return unit;
  }
  unit.symbol = symbol;
  unit.size = size;
  // As many decimals as resolve 0.0001 mm in a power of ten of the
  // millimetre (5 in cm, 7 in m, 1 in um), one decade more for the others
  // (6 in inches, 7 in feet, 3 in mils).
  const double decades = std::log10(size);
  unit.decimals = std::clamp(4 + static_cast<int>(std::ceil(decades - 1e-9)), 0, 8);
  // A power of ten near 0.01 mm for the arrows, ten of it to start from.
  const int stepDecade = static_cast<int>(std::round(std::log10(0.01 / size)));
  unit.step = std::pow(10.0, stepDecade);
  unit.start = std::pow(10.0, stepDecade + 1);
  return unit;
}

double toleranceShown(double millimetres, const ToleranceUnit& unit) {
  // As a spin box rounds what it is given to its decimals.
  return QString::number(millimetres / unit.size, 'f', unit.decimals).toDouble() + 0.0;
}

double toleranceMillimetres(double typed, const ToleranceUnit& unit) {
  if (unit.size == 1.0) {
    return typed;
  }
  return std::round(typed * unit.size * 1e9) / 1e9 + 0.0;
}

double toleranceKept(double typed, double shown, std::optional<double> stored, const ToleranceUnit& unit) {
  if (stored && typed == shown) {
    return *stored;
  }
  return toleranceMillimetres(typed, unit);
}

QString toleranceWords(const QJsonObject& tolerance, const ToleranceUnit& unit) {
  const auto shown = [&](const char* field) {
    return toleranceShown(tolerance.value(QLatin1String(field)).toDouble(), unit);
  };
  const auto plain = [&](double value) {
    QString text = QString::number(value, 'f', unit.decimals);
    while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
      const bool point = text.endsWith(QLatin1Char('.'));
      text.chop(1);
      if (point) {
        break;
      }
    }
    return text;
  };
  const QString type = tolerance.value(QLatin1String("type")).toString();
  if (type == QLatin1String("fit")) {
    return tolerance.value(QLatin1String("code")).toString();
  }
  if (type == QLatin1String("symmetric")) {
    return QStringLiteral("±%1 %2").arg(plain(shown("value")), unit.symbol);
  }
  if (type.isEmpty()) {
    return QString();
  }
  const auto signedText = [&](double value) { return (value > 0.0 ? QStringLiteral("+") : QString()) + plain(value); };
  return QStringLiteral("%1/%2 %3").arg(signedText(shown("upper")), signedText(shown("lower")), unit.symbol);
}

} // namespace mitcad
