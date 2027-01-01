// SPDX-License-Identifier: MIT
#include "OccurrenceComponents.hpp"

#include <exception>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>

namespace mitcad::build {
namespace {

void addLevel(const QJsonArray& level, const QString& parent, QHash<QString, QString>& byPath) {
  for (const QJsonValue& value : level) {
    const QJsonObject node = value.toObject();
    const QString uid = node.value(QStringLiteral("uid")).toString();
    const QString path = parent.isEmpty() ? uid : parent + QLatin1Char('/') + uid;
    byPath.insert(path, node.value(QStringLiteral("component")).toString());
    addLevel(node.value(QStringLiteral("children")).toArray(), path, byPath);
  }
}

} // namespace

const QHash<QString, QString>& OccurrenceComponents::byPath() {
  if (!m_byPath) {
    m_byPath.emplace();
    try {
      addLevel(m_context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
                   .value(QStringLiteral("occurrences"))
                   .toArray(),
               QString(), *m_byPath);
    } catch (const std::exception&) {
      // No occurrences then, as cmd::eachOccurrence has it.
    }
  }
  return *m_byPath;
}

QStringList OccurrenceComponents::along(const QString& path) {
  QStringList components;
  QString reached;
  for (const QString& step : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    reached = reached.isEmpty() ? step : reached + QLatin1Char('/') + step;
    const QString component = byPath().value(reached);
    if (!component.isEmpty()) {
      components << component;
    }
  }
  return components;
}

QString OccurrenceComponents::innermost(const QString& path, const QSet<QString>& among) {
  if (among.isEmpty() || path.isEmpty()) {
    return QString();
  }
  const QStringList components = along(path);
  for (auto component = components.crbegin(); component != components.crend(); ++component) {
    if (among.contains(*component)) {
      return *component;
    }
  }
  return QString();
}

} // namespace mitcad::build
