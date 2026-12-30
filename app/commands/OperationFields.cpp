// SPDX-License-Identifier: MIT
#include "OperationFields.hpp"

#include <QString>

namespace mitcad::cmd {

QJsonArray bodyUids(const Selection& items) {
  QJsonArray uids;
  for (const SelectionItem& item : items) {
    uids.append(item.owner);
  }
  return uids;
}

bool operationMakesBodies(const QString& operation) {
  return operation == QStringLiteral("new_body") || operation == QStringLiteral("new_bodies") ||
         operation == QStringLiteral("new_component") || operation == QStringLiteral("new_components");
}

void addOperation(QJsonObject& def, const CommandState& state) {
  const QString operation = state.choice(QStringLiteral("operation"));
  def.insert(QStringLiteral("operation"), operation);
  const Selection& objects = state.items(QStringLiteral("objects"));
  if (!operationMakesBodies(operation) && !objects.isEmpty()) {
    def.insert(QStringLiteral("participants"), bodyUids(objects));
  }
}

} // namespace mitcad::cmd
