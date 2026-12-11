// SPDX-License-Identifier: MIT
#include "PatternFollow.hpp"

#include <exception>

#include <QJsonObject>
#include <QJsonValue>

namespace mitcad::cmd {

QString followedFeature(const SelectionItem& item) {
  return item.kind == SelectKind::Feature ? item.owner : item.creatingFeature();
}

bool followablePattern(const QString& uid, const CommandContext& context) {
  if (uid.isEmpty()) {
    return false;
  }
  // Asked on hover and pick: a feature the model does not know (a face
  // named after no feature of this design) is not one to follow, and its
  // refusal must not leave the pointer's handler (mitcad#4158).
  QString type;
  try {
    type = context.queryObject({{"query", "feature"}, {"uid", uid}}).value(QStringLiteral("type")).toString();
  } catch (const std::exception&) {
    return false;
  }
  return type == QStringLiteral("rectangular_pattern") || type == QStringLiteral("circular_pattern") ||
         type == QStringLiteral("path_pattern") || type == QStringLiteral("pattern_at_points");
}

bool followablePick(const SelectionItem& item, const CommandContext& context) {
  return followablePattern(followedFeature(item), context);
}

} // namespace mitcad::cmd
