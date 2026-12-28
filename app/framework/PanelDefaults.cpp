// SPDX-License-Identifier: MIT
#include "PanelDefaults.hpp"

#include "LengthUnits.hpp"

#include <cmath>

#include <QRegularExpression>
#include <QSettings>
#include <QtGlobal>

namespace mitcad {

bool panelDefaultsUsed() { return qgetenv("MITCAD_PANEL_DEFAULTS").trimmed() != "0"; }

QString madeDefaultKey(const QString& command, const QString& input) {
  return QStringLiteral("panel-defaults/%1/%2").arg(command, input);
}

QString madeDefault(const QString& command, const QString& input) {
  return QSettings().value(madeDefaultKey(command, input)).toString().trimmed();
}

void makeDefault(const QString& command, const QString& input, const QString& text) {
  if (text.trimmed().isEmpty()) {
    clearMadeDefault(command, input);
    return;
  }
  QSettings().setValue(madeDefaultKey(command, input), text.trimmed());
}

QString lengthDefaultText(const QString& text, double millimetres, const QString& unit) {
  // Digits and arithmetic only: no unit and no parameter.
  static const QRegularExpression bare(QStringLiteral(R"(^[\d\s.,+\-*/^()]*\d[\d\s.,+\-*/^()]*$)"));
  if (!std::isfinite(millimetres) || !bare.match(text).hasMatch()) {
    return text;
  }
  return exactLengthText(millimetres, unit);
}

void clearMadeDefault(const QString& command, const QString& input) {
  QSettings().remove(madeDefaultKey(command, input));
}

} // namespace mitcad
