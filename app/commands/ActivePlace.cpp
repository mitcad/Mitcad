// SPDX-License-Identifier: MIT
#include "ActivePlace.hpp"

#include <exception>
#include <functional>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>

#include "../browser/DocumentSnapshot.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelShapes.hpp"

namespace mitcad::cmd {
namespace {

const QString kRoot = QStringLiteral("C0");

} // namespace

Active activeOf(const CommandContext& context) {
  Active active{kRoot, QString(), gp_Trsf(), shownComponentName(kRoot, QStringLiteral("Root"))};
  QJsonObject components;
  try {
    components = context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
  } catch (const std::exception&) {
    return active;
  }
  active.component = components.value(QStringLiteral("active")).toString(kRoot);
  for (const QJsonValue& value : components.value(QStringLiteral("components")).toArray()) {
    if (str(value.toObject(), "uid") == active.component) {
      active.name = shownComponentName(active.component, str(value.toObject(), "name"));
    }
  }
  if (active.component == kRoot) {
    return active;
  }
  // Its first placement, depth first as the tree lists them.
  bool found = false;
  std::function<void(const QJsonArray&, const QString&)> walk = [&](const QJsonArray& level, const QString& parent) {
    for (const QJsonValue& value : level) {
      if (found) {
        return;
      }
      const QJsonObject node = value.toObject();
      const QString path = parent.isEmpty() ? str(node, "uid") : parent + QLatin1Char('/') + str(node, "uid");
      if (str(node, "component") == active.component) {
        active.path = path;
        active.world = trsfOf(node.value(QStringLiteral("world")).toArray());
        found = true;
        return;
      }
      walk(node.value(QStringLiteral("children")).toArray(), path);
    }
  };
  walk(components.value(QStringLiteral("occurrences")).toArray(), QString());
  return active;
}

std::optional<QString> pathFromActive(const QString& path, const Active& active) {
  if (active.path.isEmpty()) {
    return path;
  }
  if (path == active.path) {
    return QString();
  }
  if (path.startsWith(active.path + QLatin1Char('/'))) {
    return path.mid(active.path.size() + 1);
  }
  return std::nullopt;
}

std::optional<QString> pathFromActive(const SelectionItem& item, const Active& active) {
  return pathFromActive(item.occurrence, active);
}

} // namespace mitcad::cmd
