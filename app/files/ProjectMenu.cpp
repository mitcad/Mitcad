// SPDX-License-Identifier: MIT
#include "ProjectMenu.hpp"

#include <QCoreApplication>

#include "ProjectStorage.hpp"

namespace mitcad::projectmenu {
namespace {

QString text(const char* source) { return QCoreApplication::translate("mitcad::ProjectMenu", source); }

} // namespace

SyncWay syncWay(ProjectState::Kind kind, bool cloudOn) {
  switch (kind) {
  case ProjectState::Kind::Cloud:
    return SyncWay::Git;
  case ProjectState::Kind::MitCadCloud:
    return cloudOn ? SyncWay::MitCadCloud : SyncWay::None;
  case ProjectState::Kind::None:
  case ProjectState::Kind::Local:
  case ProjectState::Kind::NoHistory:
    break;
  }
  return SyncWay::None;
}

QString syncRefusal(ProjectState::Kind kind, bool cloudOn) {
  switch (kind) {
  case ProjectState::Kind::None:
    return text(QT_TRANSLATE_NOOP("mitcad::ProjectMenu", "no project is open"));
  case ProjectState::Kind::Local:
  case ProjectState::Kind::NoHistory:
    return text(QT_TRANSLATE_NOOP("mitcad::ProjectMenu",
                                  "a Local project's versions are on this computer only: Project Settings shares it"));
  case ProjectState::Kind::MitCadCloud:
    return cloudOn ? QString()
                   : text(QT_TRANSLATE_NOOP("mitcad::ProjectMenu", "MitCad Cloud is off: the project's saves stay "
                                                                    "on this computer"));
  case ProjectState::Kind::Cloud:
    break;
  }
  return QString();
}

bool hasWebPage(ProjectState::Kind kind, bool cloudOn) {
  return kind == ProjectState::Kind::Cloud || (kind == ProjectState::Kind::MitCadCloud && cloudOn);
}

QString title(ProjectState::Kind kind, const QString& name, bool remotes) {
  if (kind == ProjectState::Kind::None) {
    return text(QT_TRANSLATE_NOOP("mitcad::ProjectMenu", "&Project"));
  }
  QString shown = name;
  shown.replace(QLatin1Char('&'), QStringLiteral("&&"));
  // The kind as every place names it (mitcad#2634, projectKindName).
  //: The File menu's Project submenu: %1 the project's name, %2 its kind (Local, Git, MitCad Cloud, No versions).
  return QCoreApplication::translate("mitcad::ProjectMenu", "&Project: %1 (%2)")
      .arg(shown, projectKindName(kind, remotes));
}

} // namespace mitcad::projectmenu
