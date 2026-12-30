// SPDX-License-Identifier: MIT
#include "SawTools.hpp"

#include <QCoreApplication>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "SawText.hpp"

namespace mitcad::saw {

QString lengthText(double millimetres, const QString& unit) {
  return plainDecimal(millimetres / lengthUnitSize(unit), decimalsInUnit(1, unit)) + kNoBreakSpace + unit;
}

QString sizeText(double length, double width, const QString& unit) {
  return plainDecimal(length / lengthUnitSize(unit), decimalsInUnit(1, unit)) + kNoBreakSpace + QChar(0x00D7) +
         kNoBreakSpace + lengthText(width, unit);
}

QString groupText(const QString& material, double thickness, const QString& unit) {
  return material.isEmpty() ? lengthText(thickness, unit)
                            : QStringLiteral("%1, %2").arg(material, lengthText(thickness, unit));
}

QString sheetsText(int count, int bound) {
  const QString sheets = Text::tr("%n sheet(s)", nullptr, count);
  return count <= bound ? Text::tr("%1, the fewest possible").arg(sheets)
                        : Text::tr("%1, at least %2 needed").arg(sheets).arg(bound);
}

void showRefusal(DocumentHost& host) {
  if (!host.lastCancelled()) {
    host.showStatus(modelMessage(host.lastError()), NoticeLevel::Error);
  }
}

bool computeAgain(DocumentHost& host, const QString& drawing) {
  QJsonObject result;
  if (!host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("plan_saw_cuts")},
                             {QStringLiteral("drawing"), drawing}},
                            &result)) {
    showRefusal(host);
    return false;
  }
  tellPlan(host, result);
  return true;
}

void tellPlan(DocumentHost& host, const QJsonObject& plan) {
  const int count = plan.value(QStringLiteral("count")).toInt();
  const QString name = plan.value(QStringLiteral("name")).toString();
  QStringList warnings;
  for (const QJsonValue& warning : plan.value(QStringLiteral("warnings")).toArray()) {
    warnings << modelMessage(userText(warning.toString()));
  }
  qInfo().noquote() << QStringLiteral("Saw plan %1: %2 sheet(s), %3 warning(s)")
                           .arg(logname::text(name))
                           .arg(count)
                           .arg(warnings.size());
  if (warnings.isEmpty()) {
    host.showStatus(Text::tr("%1: %2.").arg(name, Text::tr("%n sheet(s)", nullptr, count)), NoticeLevel::Success);
  } else {
    host.showStatus(warnings.join(QLatin1Char(' ')), NoticeLevel::Warning);
  }
}

} // namespace mitcad::saw
