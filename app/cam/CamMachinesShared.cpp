// SPDX-License-Identifier: MIT
// The fields that keep the stored length they show (CamMachinesShared.hpp;
// mitcad#6456) and the refusal of one without a length: a source of their
// own, which app.unit links with Edit Machine's Table page without the
// window. The header's other functions are in CamMachinesDialog.cpp.
#include "CamMachinesShared.hpp"

#include <optional>

#include <QCoreApplication>
#include <QLineEdit>
#include <QRegularExpression>
#include <QString>
#include <QVariant>

#include "../framework/LengthUnits.hpp"

namespace mitcad::cammachines {

namespace {
const char* const kShownText = "camShownText";
const char* const kShownLength = "camShownLength";
} // namespace

void showLength(QLineEdit* edit, const QString& shown, double millimetres) {
  edit->setText(shown);
  edit->setProperty(kShownText, shown);
  edit->setProperty(kShownLength, millimetres);
}

std::optional<double> shownLength(const QLineEdit* edit) {
  const QVariant length = edit->property(kShownLength);
  if (!length.isValid() || edit->text().trimmed() != edit->property(kShownText).toString()) {
    return std::nullopt;
  }
  return length.toDouble();
}

QString lengthRefusal(const QString& what, const QString& unit) {
  if (!millimetreUnit(unit)) {
    return QCoreApplication::translate("mitcad::CamMachinesDialog", "%1 needs a length, such as %2.")
        .arg(what, lengthToRead(lengthUnitSize(unit), unit));
  }
  // The language's own text has the numbers in it: the space after each,
  // not the one after the placeholder.
  static const QRegularExpression number(QStringLiteral("(?<![%0-9])([0-9]+) "));
  return QCoreApplication::translate("mitcad::CamMachinesDialog", "%1 needs a length, such as 25 mm or 1 in.")
      .replace(number, QStringLiteral("\\1") + kNoBreakSpace)
      .arg(what);
}

} // namespace mitcad::cammachines
