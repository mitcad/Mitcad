// SPDX-License-Identifier: MIT
#include "SheetRulesCopy.hpp"

#include <exception>

#include <QDebug>

#include "../browser/DocumentHost.hpp"
#include "../framework/Command.hpp"
#include "../print/PrintLibrary.hpp"

namespace mitcad {

QString sheetRulesPlaceName(const QString& library) {
  return placeName(library == QStringLiteral("built_in") ? QStringLiteral("mitcad") : library);
}

QJsonObject sheetRulesDefinition(const CommandContext& context, const QString& uid) {
  try {
    return context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}})
        .value(QStringLiteral("def"))
        .toObject();
  } catch (const std::exception&) {
    return {};
  }
}

bool copySheetRulesToLibrary(DocumentHost& host, const QString& uid, const QString& library) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.save")},
                      {QStringLiteral("feature"), uid},
                      {QStringLiteral("library"), library}};
  const QString project = host.projectFolder();
  if (!project.isEmpty()) {
    command.insert(QStringLiteral("project"), project);
  }
  QJsonObject saved;
  const bool done = host.runModelCommand(command, &saved);
  qDebug().noquote() << QStringLiteral("Sheet rules copied to %1: %2")
                            .arg(library, done ? saved.value(QStringLiteral("name")).toString()
                                               : QStringLiteral("refused"));
  return done;
}

} // namespace mitcad
