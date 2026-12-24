// SPDX-License-Identifier: MIT
#include "DesignRead.hpp"

#include <exception>
#include <utility>

#include <QJsonValue>
#include <QObject>

namespace mitcad::build {
namespace {

// A query's answer; empty when the model refuses it.
QJsonObject answerOf(const CommandContext& context, const QString& query) {
  try {
    return context.queryObject({{QStringLiteral("query"), query}});
  } catch (const std::exception&) {
    return {};
  }
}

} // namespace

QHash<QString, QString> componentNames(const QJsonObject& components) {
  const QJsonArray listed = components.value(QStringLiteral("components")).toArray();
  QHash<QString, QString> names;
  names.reserve(listed.size());
  for (const QJsonValue& value : listed) {
    const QJsonObject component = value.toObject();
    names.insert(component.value(QStringLiteral("uid")).toString(),
                 component.value(QStringLiteral("name")).toString());
  }
  return names;
}

QString junctionText(const QJsonObject& junction, const QHash<QString, QString>& names) {
  const auto partName = [&junction, &names](const QString& side) {
    const QString component =
        junction.value(side).toObject().value(QStringLiteral("component")).toString();
    return names.value(component, component);
  };
  QString shown = QObject::tr("%1 junction of %2 and %3")
                      .arg(junction.value(QStringLiteral("kind")).toString(), partName(QStringLiteral("a")),
                           partName(QStringLiteral("b")));
  if (!junction.value(QStringLiteral("connectors")).toArray().isEmpty()) {
    shown += QObject::tr(", connected");
  }
  return shown;
}

DesignRead readDesign(const CommandContext& context) {
  DesignRead read;
  read.components = answerOf(context, QStringLiteral("components"));
  read.parts = answerOf(context, QStringLiteral("build_parts")).value(QStringLiteral("parts")).toArray();
  read.junctions =
      answerOf(context, QStringLiteral("build_junctions")).value(QStringLiteral("junctions")).toArray();
  const QHash<QString, QString> names = componentNames(read.components);
  read.junctionChoices.reserve(read.junctions.size());
  for (const QJsonValue& value : std::as_const(read.junctions)) {
    const QJsonObject junction = value.toObject();
    read.junctionChoices.append({junction.value(QStringLiteral("id")).toString(), junctionText(junction, names)});
  }
  return read;
}

} // namespace mitcad::build
