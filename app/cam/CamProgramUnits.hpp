// SPDX-License-Identifier: MIT
// The Program Units a new CAM setup starts with (mitcad#3314): the design's
// length unit, not the machine's. An inch or foot design writes its
// program in inches, any other in millimetres; the setup keeps what the
// user then chooses.
#pragma once

#include <QString>

namespace mitcad::cam {

// "inches" for the length units `in` and `ft`, else "millimetres" (the
// setup's `post.units` values).
inline QString programUnitsFor(const QString& lengthUnit) {
  return lengthUnit == QLatin1String("in") || lengthUnit == QLatin1String("ft") ? QStringLiteral("inches")
                                                                                 : QStringLiteral("millimetres");
}

// The length unit a program of these Program Units is written in, for
// Simulate's readouts (mitcad#6456): "in" for "inches", else "mm".
inline QString programLengthUnit(const QString& programUnits) {
  return programUnits == QLatin1String("inches") ? QStringLiteral("in") : QStringLiteral("mm");
}

} // namespace mitcad::cam
