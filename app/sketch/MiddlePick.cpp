// SPDX-License-Identifier: MIT
#include "MiddlePick.hpp"

namespace mitcad::sketch {

bool middlePicksCurve(const QString& type, bool curveCompletes) {
  if (type == QStringLiteral("coincident")) {
    return false;
  }
  return curveCompletes;
}

} // namespace mitcad::sketch
