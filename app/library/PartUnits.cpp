// SPDX-License-Identifier: MIT
#include "PartUnits.hpp"

#include <QSettings>

namespace mitcad {
namespace {

const QString kUnitsKey = QStringLiteral("partPicker/units");

} // namespace

QString unitsName(UnitsShown shown) {
  switch (shown) {
  case UnitsShown::Metric:
    return QStringLiteral("metric");
  case UnitsShown::Inch:
    return QStringLiteral("inch");
  case UnitsShown::Both:
    break;
  }
  return QStringLiteral("both");
}

bool unitsShow(UnitsShown shown, const QString& system) {
  switch (shown) {
  case UnitsShown::Metric:
    return system != QLatin1String("inch");
  case UnitsShown::Inch:
    return system != QLatin1String("metric");
  case UnitsShown::Both:
    break;
  }
  return true;
}

UnitsShown unitsOfDesigns(const QString& lengthUnit) {
  return lengthUnit == QLatin1String("in") || lengthUnit == QLatin1String("ft") ? UnitsShown::Inch
                                                                               : UnitsShown::Metric;
}

UnitsShown savedUnits(const QString& newDesignUnit) {
  const QString kept = QSettings().value(kUnitsKey).toString();
  for (const UnitsShown one : {UnitsShown::Both, UnitsShown::Metric, UnitsShown::Inch}) {
    if (kept == unitsName(one)) {
      return one;
    }
  }
  return unitsOfDesigns(newDesignUnit);
}

bool saveUnits(UnitsShown shown) {
  QSettings settings;
  if (settings.value(kUnitsKey).toString() == unitsName(shown)) {
    return false;
  }
  settings.setValue(kUnitsKey, unitsName(shown));
  return true;
}

} // namespace mitcad
