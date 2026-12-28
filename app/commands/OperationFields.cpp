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

void addOperation(QJsonObject& def, const CommandState& state) {
  const QString operation = state.choice(QStringLiteral("operation"));
  def.insert(QStringLiteral("operation"), operation);
  const Selection& objects = state.items(QStringLiteral("objects"));
  if (operation != QStringLiteral("new_body") && operation != QStringLiteral("new_component") && !objects.isEmpty()) {
    def.insert(QStringLiteral("participants"), bodyUids(objects));
  }
}

} // namespace mitcad::cmd
