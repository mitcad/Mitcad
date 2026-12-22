// SPDX-License-Identifier: MIT
#include "StartResources.hpp"

#include <QCoreApplication>

namespace mitcad {

namespace {

// The dim line under a row's name; the page's own words (its translations
// stay with the Start page's).
QString lineOf(const QString& id) {
  if (id == QLatin1String("insert.library_component")) {
    return QCoreApplication::translate("mitcad::StartPage", "Standard components to place");
  }
  if (id == QLatin1String("help.user_guide")) {
    return QCoreApplication::translate("mitcad::StartPage", "Tools and workflows");
  }
  if (id == QLatin1String("help.tutorials")) {
    return QCoreApplication::translate("mitcad::StartPage", "Learn step by step in a design");
  }
  if (id == QLatin1String("help.shortcuts")) {
    return QCoreApplication::translate("mitcad::StartPage", "Every key and the mouse");
  }
  if (id == QLatin1String("help.connect_assistant")) {
    return QCoreApplication::translate("mitcad::StartPage", "Set up your preferred agent");
  }
  return QString();
}

} // namespace

QVector<QString> startResourceIds(bool tutorials) {
  QVector<QString> ids{QStringLiteral("insert.library_component"), QStringLiteral("help.user_guide")};
  if (tutorials) {
    ids << QStringLiteral("help.tutorials");
  }
  ids << QStringLiteral("help.shortcuts") << QStringLiteral("help.connect_assistant");
  return ids;
}

QVector<StartResource> startResources(const std::function<StartCommandLook(const QString& id)>& look, bool tutorials) {
  QVector<StartResource> rows;
  if (!look) {
    return rows;
  }
  for (const QString& id : startResourceIds(tutorials)) {
    const StartCommandLook command = look(id);
    if (command.name.isEmpty()) {
      continue;
    }
    rows << StartResource{id, command.name, command.icon, lineOf(id)};
  }
  return rows;
}

QString startActionIcon(const QString& id, const std::function<StartCommandLook(const QString& id)>& look) {
  if (!look) {
    return QString();
  }
  const StartCommandLook command = look(id);
  if (command.name.isEmpty()) {
    return QString();
  }
  if (id == QLatin1String("file.new_design")) {
    return QStringLiteral("new-design");
  }
  return command.icon;
}

QString startActionName(const QString& id, const std::function<StartCommandLook(const QString& id)>& look) {
  if (!look) {
    return QString();
  }
  const StartCommandLook command = look(id);
  if (command.name.isEmpty()) {
    return QString();
  }
  if (id == QLatin1String("file.new_design")) {
    return QCoreApplication::translate("mitcad::StartPage", "New Design");
  }
  return command.name;
}

} // namespace mitcad
