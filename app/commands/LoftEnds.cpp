// SPDX-License-Identifier: MIT
#include "LoftEnds.hpp"

namespace mitcad::cmd {
namespace {

// The state's object holding an end as the edited loft had it.
QString keptKey(const QString& endKey) { return endKey + QStringLiteral("_kept"); }

// The keys the panel writes from its own inputs (addLoftEnds).
bool panelWrites(const QString& key) {
  return key == QStringLiteral("type") || key == QStringLiteral("weight") || key == QStringLiteral("angle") ||
         key == QStringLiteral("face");
}

} // namespace

void keepLoftEnd(CommandState& state, const QString& endKey, const QJsonObject& end) {
  state.setObject(keptKey(endKey), end);
}

void addKeptLoftEnd(QJsonObject& end, const CommandState& state, const QString& endKey) {
  const QJsonObject kept = state.object(keptKey(endKey));
  const QString type = end.value(QStringLiteral("type")).toString();
  if (kept.isEmpty() || type.isEmpty() || kept.value(QStringLiteral("type")).toString() != type) {
    return;
  }
  for (auto it = kept.constBegin(); it != kept.constEnd(); ++it) {
    if (!panelWrites(it.key()) && !end.contains(it.key())) {
      end.insert(it.key(), it.value());
    }
  }
}

} // namespace mitcad::cmd
