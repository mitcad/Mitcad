// SPDX-License-Identifier: MIT
#include "ChatRowText.hpp"

#include <QCoreApplication>
#include <QChar>

namespace mitcad::agent {

QString userRowText(const QString& text, int pictures, const QString& delivery) {
  QString shown = text;
  // Real line breaks: the row's label shows plain text (mitcad#4958).
  if (pictures > 0) {
    shown += QLatin1Char('\n');
    shown += QLatin1Char('\n');
    shown += QCoreApplication::translate("mitcad::agent::ChatPanel",
                                         "%n picture(s) went with this message; the history does not keep them.",
                                         nullptr, pictures);
  }
  if (delivery == QStringLiteral("uncertain")) {
    shown += QLatin1Char('\n') + QCoreApplication::translate("mitcad::agent::ChatPanel", "Delivery uncertain");
  } else if (delivery == QStringLiteral("accepted")) {
    shown += QLatin1Char('\n') + QCoreApplication::translate("mitcad::agent::ChatPanel", "Correction accepted");
  } else if (delivery == QStringLiteral("sent")) {
    shown += QLatin1Char('\n') + QCoreApplication::translate("mitcad::agent::ChatPanel", "Sent");
  }
  return shown;
}

} // namespace mitcad::agent
