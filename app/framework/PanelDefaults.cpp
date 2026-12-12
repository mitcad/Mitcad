// SPDX-License-Identifier: MIT
#include "PanelDefaults.hpp"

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

void clearMadeDefault(const QString& command, const QString& input) {
  QSettings().remove(madeDefaultKey(command, input));
}

} // namespace mitcad
