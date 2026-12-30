// SPDX-License-Identifier: MIT
#include "SheetWallPicks.hpp"

#include <exception>
#include <memory>
#include <optional>

#include <QHash>
#include <QJsonValue>
#include <QString>

namespace mitcad::cmd {
namespace {

// The model's answers so far, while it stays the same.
struct Answered {
  std::optional<CommandContext::ModelState> state;
  QHash<QString, bool> walls;
};

// Whether the model answers the item as the wall of a flat face.
bool answeredAsWall(const SelectionItem& item, const CommandContext& context) {
  try {
    return context
        .queryObject({{QStringLiteral("query"), QStringLiteral("sheet_reference")},
                      {QStringLiteral("body"), item.owner},
                      {item.kind == SelectKind::Edge ? QStringLiteral("edge") : QStringLiteral("face"), item.name}})
        .value(QStringLiteral("flat_face"))
        .toBool();
  } catch (const std::exception&) {
    return false; // no sheet, or no wall of it
  }
}

} // namespace

std::function<bool(const SelectionItem&)> takesSheetWalls(const CommandContext& context) {
  const auto answered = std::make_shared<Answered>();
  return [&context, answered](const SelectionItem& item) {
    if (item.kind != SelectKind::Face && item.kind != SelectKind::Edge) {
      return false;
    }
    if (item.name.contains(QStringLiteral(":sheet_side"))) {
      return true;
    }
    if (context.modelBusy()) {
      return false; // asked again once the model can be
    }
    const std::optional<CommandContext::ModelState> state = context.modelState();
    if (!state || !answered->state || !(*answered->state == *state)) {
      answered->walls.clear();
      answered->state = state;
    }
    const QString key = item.owner + QLatin1Char('/') + item.name; // an edge's name starts with "E{"
    const auto known = answered->walls.constFind(key);
    if (known != answered->walls.constEnd()) {
      return *known;
    }
    const bool wall = answeredAsWall(item, context);
    answered->walls.insert(key, wall);
    return wall;
  };
}

QJsonArray wallBoundaries(const QJsonObject& pick) {
  const QJsonArray all = pick.value(QStringLiteral("boundaries")).toArray();
  if (!all.isEmpty()) {
    return all;
  }
  QJsonArray one;
  one.append(pick.value(QStringLiteral("boundary")));
  return one;
}

} // namespace mitcad::cmd
