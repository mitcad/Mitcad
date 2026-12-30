// SPDX-License-Identifier: MIT
#include "TimberSections.hpp"

#include <cmath>
#include <limits>

#include <QCoreApplication>
#include <QJsonObject>

#include "../framework/LengthUnits.hpp"

namespace mitcad::build {

namespace {

QString nameOf(const QJsonValue& section) {
  return section.toObject().value(QStringLiteral("name")).toString();
}

} // namespace

QString sectionText(const QJsonValue& value, bool withUnit) {
  const QJsonObject section = value.toObject();
  // A nominal section sold by its name (lumber's 2x4, mitcad#3210): the name,
  // not the size in millimetres it stands for.
  const QString name = nameOf(section);
  if (!name.isEmpty()) {
    return name;
  }
  constexpr double kNaN = std::numeric_limits<double>::quiet_NaN();
  const double width = section.value(QStringLiteral("width")).toDouble(kNaN);
  const double height = section.value(QStringLiteral("height")).toDouble(kNaN);
  if (!std::isfinite(width) || !std::isfinite(height)) {
    return QString();
  }
  const QString size = QStringLiteral("%1 × %2").arg(height, 0, 'g', 6).arg(width, 0, 'g', 6);
  return keptOnOneLine(withUnit ? size + QStringLiteral(" mm") : size);
}

bool namedNominals(const QJsonArray& rows) {
  for (const QJsonValue& value : rows) {
    if (!nameOf(value.toObject().value(QStringLiteral("nominal"))).isEmpty()) {
      return true;
    }
  }
  return false;
}

QString nominalHeader(bool named) {
  return named ? QCoreApplication::translate("QObject", "Nominal")
               : QCoreApplication::translate("QObject", "Nominal (mm)");
}

} // namespace mitcad::build
