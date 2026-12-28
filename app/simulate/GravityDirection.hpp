// SPDX-License-Identifier: MIT
// The Gravity panel's Direction and what it stands for: an axis one way or
// the other, or, for a load that a command gave along no axis, "custom", the
// load's own direction, which the panel keeps.
#pragma once

#include <cmath>

#include <QJsonArray>
#include <QString>

namespace mitcad::simulate {

inline const QString kOwnDirection = QStringLiteral("custom");

// The length of `acceleration` (mm/s²).
inline double gravitySize(const QJsonArray& acceleration) {
  return std::hypot(acceleration.at(0).toDouble(), acceleration.at(1).toDouble(), acceleration.at(2).toDouble());
}

// `acceleration`'s choice: "-z" and the like, "custom" along no axis.
inline QString gravityDirection(const QJsonArray& acceleration) {
  const double size = gravitySize(acceleration);
  if (size <= 0.0) {
    return QStringLiteral("-z");
  }
  const char* const names[] = {"x", "y", "z"};
  for (int k = 0; k < 3; ++k) {
    // Within a millionth of the size the other two are rounding.
    const double along = acceleration.at(k).toDouble();
    if (std::hypot(acceleration.at((k + 1) % 3).toDouble(), acceleration.at((k + 2) % 3).toDouble()) <= 1e-6 * size) {
      return (along < 0.0 ? QStringLiteral("-") : QString()) + QString::fromLatin1(names[k]);
    }
  }
  return kOwnDirection;
}

// The acceleration of `size` along the choice `direction`; "custom" is along
// `own`.
inline QJsonArray gravityAlong(const QString& direction, double size, const QJsonArray& own) {
  if (direction == kOwnDirection) {
    const double length = gravitySize(own);
    const double share = length > 0.0 ? size / length : 0.0;
    return {share * own.at(0).toDouble(), share * own.at(1).toDouble(), share * own.at(2).toDouble()};
  }
  const double signedSize = direction.startsWith(QLatin1Char('-')) ? -size : size;
  const QChar axis = direction.isEmpty() ? QChar(QLatin1Char('z')) : direction.back();
  return {axis == QLatin1Char('x') ? signedSize : 0.0, axis == QLatin1Char('y') ? signedSize : 0.0,
          axis == QLatin1Char('z') ? signedSize : 0.0};
}

} // namespace mitcad::simulate
