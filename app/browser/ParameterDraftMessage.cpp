// SPDX-License-Identifier: MIT
#include "ParameterDraftMessage.hpp"

namespace mitcad {

QString messageAfterDraftEdit(const QString& shown, const QString& draftLine) {
  if (!draftLine.isEmpty() && shown == draftLine) {
    return QString();
  }
  return shown;
}

} // namespace mitcad
