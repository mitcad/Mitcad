// SPDX-License-Identifier: MIT
#include "ProjectStorage.hpp"

#include <QCoreApplication>
#include <QStringList>

namespace mitcad {
namespace {

// The file's texts in the context ProjectStorage, where lupdate records them.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(ProjectStorage)
};

} // namespace

std::optional<ProjectStorage> projectStorageOf(ProjectState::Kind kind) {
  switch (kind) {
  case ProjectState::Kind::Local:
    return ProjectStorage::Local;
  case ProjectState::Kind::Cloud:
    return ProjectStorage::Git;
  case ProjectState::Kind::MitCadCloud:
    return ProjectStorage::MitCadCloud;
  case ProjectState::Kind::None:
  case ProjectState::Kind::NoHistory:
    break;
  }
  return std::nullopt;
}

QString projectStorageName(ProjectStorage storage) {
  switch (storage) {
  case ProjectStorage::Local:
    return Text::tr("Local");
  case ProjectStorage::Git:
    return Text::tr("Git");
  case ProjectStorage::MitCadCloud:
    return Text::tr("MitCad Cloud");
  }
  return {};
}

QString projectKindName(ProjectState::Kind kind, bool remotes) {
  if (kind == ProjectState::Kind::Local && remotes) {
    // A Git project still to be set up (mitcad#2634): the project
    // indicator's and the Projects panel's "Git · No remote chosen",
    // Project Settings' Storage Git (the core's kind "cloud").
    return projectStorageName(ProjectStorage::Git);
  }
  if (kind == ProjectState::Kind::NoHistory) {
    // As the project indicator and the Projects panel name it.
    return Text::tr("No versions");
  }
  const std::optional<ProjectStorage> storage = projectStorageOf(kind);
  return storage ? projectStorageName(*storage) : QString();
}

QString projectStorageLogWord(ProjectStorage storage) {
  switch (storage) {
  case ProjectStorage::Local:
    return QStringLiteral("local");
  case ProjectStorage::Git:
    return QStringLiteral("cloud");
  case ProjectStorage::MitCadCloud:
    return QStringLiteral("mitcad cloud");
  }
  return {};
}

QVector<ProjectStorage> projectStorageChoices(bool mitcadCloudOn) {
  QVector<ProjectStorage> choices{ProjectStorage::Local, ProjectStorage::Git};
  if (mitcadCloudOn) {
    choices << ProjectStorage::MitCadCloud;
  }
  return choices;
}

QString projectStorageChoicesText(bool mitcadCloudOn) {
  // Untranslated, for the log.
  QStringList names;
  for (const ProjectStorage storage : projectStorageChoices(mitcadCloudOn)) {
    names << (storage == ProjectStorage::Local ? QStringLiteral("Local")
              : storage == ProjectStorage::Git ? QStringLiteral("Git")
                                               : QStringLiteral("MitCad Cloud"));
  }
  return names.join(QStringLiteral(" | "));
}

StorageChange projectStorageChange(ProjectStorage from, ProjectStorage to) {
  if (from == to) {
    return StorageChange::None;
  }
  if (from == ProjectStorage::MitCadCloud) {
    return StorageChange::NotOffered;
  }
  if (to == ProjectStorage::MitCadCloud) {
    return StorageChange::MoveToMitCadCloud;
  }
  return to == ProjectStorage::Git ? StorageChange::Share : StorageChange::StopSyncing;
}

bool projectStorageChoiceEnabled(ProjectStorage from, ProjectStorage to) {
  return projectStorageChange(from, to) != StorageChange::NotOffered;
}

} // namespace mitcad
