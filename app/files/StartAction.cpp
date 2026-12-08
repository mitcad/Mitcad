// SPDX-License-Identifier: MIT
#include "StartAction.hpp"

#include <QFileInfo>
#include <QObject>

#include "../framework/AppSettings.hpp"

namespace mitcad {

QList<StartAction> startActions() {
  return {StartAction::StartPage, StartAction::NewDesign, StartAction::OpenLastDesign, StartAction::BrowseForFile};
}

QString startActionId(StartAction action) {
  switch (action) {
  case StartAction::NewDesign:
    return QStringLiteral("new_design");
  case StartAction::OpenLastDesign:
    return QStringLiteral("open_last_design");
  case StartAction::BrowseForFile:
    return QStringLiteral("browse");
  case StartAction::StartPage:
    break;
  }
  return QStringLiteral("start_page");
}

std::optional<StartAction> startActionFromId(const QString& id) {
  for (const StartAction action : startActions()) {
    if (startActionId(action) == id) {
      return action;
    }
  }
  return std::nullopt;
}

QString startActionLabel(StartAction action) {
  switch (action) {
  case StartAction::NewDesign:
    return QObject::tr("New design");
  case StartAction::OpenLastDesign:
    return QObject::tr("Open last design");
  case StartAction::BrowseForFile:
    return QObject::tr("Browse for a file");
  case StartAction::StartPage:
    break;
  }
  return QObject::tr("Show Start page");
}

QString startActionToolTip(StartAction action) {
  switch (action) {
  case StartAction::NewDesign:
    return QObject::tr("MitCad starts with a new design in the default units");
  case StartAction::OpenLastDesign:
    return QObject::tr("MitCad opens the design you opened or saved last");
  case StartAction::BrowseForFile:
    return QObject::tr("MitCad starts with the file dialog to choose a design");
  case StartAction::StartPage:
    break;
  }
  return QObject::tr("MitCad starts on the Start page");
}

StartAction savedStartAction() {
  return startActionFromId(GeneralSettings::load().startAction).value_or(StartAction::StartPage);
}

QString lastNativeDesign(const QStringList& recentFiles) {
  for (const QString& path : recentFiles) {
    if (QFileInfo(path).suffix().compare(QStringLiteral("mitcad"), Qt::CaseInsensitive) == 0) {
      return path;
    }
  }
  return {};
}

StartActionStep planStartAction(StartAction chosen, const QString& before, const QStringList& recentFiles) {
  StartActionStep step;
  if (chosen == StartAction::StartPage) {
    return step;
  }
  if (!before.isEmpty()) {
    step.why = before;
    return step;
  }
  if (chosen == StartAction::OpenLastDesign) {
    const QString path = lastNativeDesign(recentFiles);
    if (path.isEmpty()) {
      step.why = QStringLiteral("no recent design");
      return step;
    }
    if (!QFileInfo(path).isFile()) {
      step.why = QStringLiteral("the last design is missing");
      step.lastMissing = true;
      return step;
    }
    step.path = path;
  }
  step.run = chosen;
  return step;
}

} // namespace mitcad
