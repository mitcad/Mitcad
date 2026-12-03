// SPDX-License-Identifier: MIT
// A project's storage as New Project and Project Settings offer it
// (mitcad#2628, files/ProjectStorage.hpp): one control of Local, Git and
// MitCad Cloud, MitCad Cloud only while it is on; the git-shared kind is Git
// for people while its log word stays "cloud"; what changing the storage
// does (Local -> Git shares, Git -> Local stops syncing, Local or Git ->
// MitCad Cloud moves the project there, a MitCad Cloud project is not
// changed here); and the kind's one name (mitcad#2634) for the Project
// submenu's title, the project indicator and the Projects panel.
#include "UnitTests.hpp"
#include "files/ProjectStorage.hpp"

#include <cstdio>

#include <QString>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "project_storage.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

void choicesFollowMitCadCloud() {
  // Off: Local and Git only.
  const QVector<ProjectStorage> off = projectStorageChoices(false);
  CHECK(off.size() == 2);
  CHECK(off.value(0) == ProjectStorage::Local);
  CHECK(off.value(1) == ProjectStorage::Git);
  CHECK(projectStorageChoicesText(false) == QStringLiteral("Local | Git"));
  // On: MitCad Cloud last.
  const QVector<ProjectStorage> on = projectStorageChoices(true);
  CHECK(on.size() == 3);
  CHECK(on.value(2) == ProjectStorage::MitCadCloud);
  CHECK(projectStorageChoicesText(true) == QStringLiteral("Local | Git | MitCad Cloud"));
}

void namesSayGitNotCloud() {
  CHECK(projectStorageName(ProjectStorage::Local) == QStringLiteral("Local"));
  CHECK(projectStorageName(ProjectStorage::Git) == QStringLiteral("Git"));
  CHECK(projectStorageName(ProjectStorage::MitCadCloud) == QStringLiteral("MitCad Cloud"));
  // The word "Cloud" alone is MitCad Cloud's: never the git-shared kind's.
  CHECK(!projectStorageName(ProjectStorage::Git).contains(QStringLiteral("Cloud")));
  // The logs keep the core's word for Git, so that old tests read them.
  CHECK(projectStorageLogWord(ProjectStorage::Local) == QStringLiteral("local"));
  CHECK(projectStorageLogWord(ProjectStorage::Git) == QStringLiteral("cloud"));
  CHECK(projectStorageLogWord(ProjectStorage::MitCadCloud) == QStringLiteral("mitcad cloud"));
}

void kindsAndTheirNames() {
  CHECK(projectStorageOf(ProjectState::Kind::Local) == ProjectStorage::Local);
  CHECK(projectStorageOf(ProjectState::Kind::Cloud) == ProjectStorage::Git);
  CHECK(projectStorageOf(ProjectState::Kind::MitCadCloud) == ProjectStorage::MitCadCloud);
  CHECK(!projectStorageOf(ProjectState::Kind::None).has_value());
  CHECK(!projectStorageOf(ProjectState::Kind::NoHistory).has_value());
  // The one kind name (mitcad#2634): the Project submenu's "Project:
  // Bracket (Git)", the project indicator and the Projects panel take these.
  CHECK(projectKindName(ProjectState::Kind::Local) == QStringLiteral("Local"));
  CHECK(projectKindName(ProjectState::Kind::Cloud) == QStringLiteral("Git"));
  CHECK(projectKindName(ProjectState::Kind::MitCadCloud) == QStringLiteral("MitCad Cloud"));
  CHECK(projectKindName(ProjectState::Kind::None).isEmpty());
  CHECK(projectKindName(ProjectState::Kind::None, true).isEmpty());
  // A Local repository with remotes it follows none of: Git, as Project
  // Settings' Storage shows it until a remote is chosen.
  CHECK(projectKindName(ProjectState::Kind::Local, true) == QStringLiteral("Git"));
  CHECK(projectKindName(ProjectState::Kind::Cloud, true) == QStringLiteral("Git"));
  // A folder without versions has no storage, and says so.
  CHECK(projectKindName(ProjectState::Kind::NoHistory) == QStringLiteral("No versions"));
}

void whatAChangeDoes() {
  using S = ProjectStorage;
  // The same storage: nothing.
  for (const S storage : {S::Local, S::Git, S::MitCadCloud}) {
    CHECK(projectStorageChange(storage, storage) == StorageChange::None);
  }
  // Local -> Git: Share (the address first); Git -> Local: Stop Syncing.
  CHECK(projectStorageChange(S::Local, S::Git) == StorageChange::Share);
  CHECK(projectStorageChange(S::Git, S::Local) == StorageChange::StopSyncing);
  // Local or Git -> MitCad Cloud: the move (Move Project to MitCad Cloud's
  // card and checks).
  CHECK(projectStorageChange(S::Local, S::MitCadCloud) == StorageChange::MoveToMitCadCloud);
  CHECK(projectStorageChange(S::Git, S::MitCadCloud) == StorageChange::MoveToMitCadCloud);
  // A MitCad Cloud project is not moved back here: Local and Git are off.
  CHECK(projectStorageChange(S::MitCadCloud, S::Local) == StorageChange::NotOffered);
  CHECK(projectStorageChange(S::MitCadCloud, S::Git) == StorageChange::NotOffered);
  CHECK(!projectStorageChoiceEnabled(S::MitCadCloud, S::Local));
  CHECK(!projectStorageChoiceEnabled(S::MitCadCloud, S::Git));
  CHECK(projectStorageChoiceEnabled(S::MitCadCloud, S::MitCadCloud));
  // Every choice is open to a Local or a Git project.
  for (const S from : {S::Local, S::Git}) {
    for (const S to : {S::Local, S::Git, S::MitCadCloud}) {
      CHECK(projectStorageChoiceEnabled(from, to));
    }
  }
}

int projectStorageTests() {
  failures = 0;
  choicesFollowMitCadCloud();
  namesSayGitNotCloud();
  kindsAndTheirNames();
  whatAChangeDoes();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(projectStorageTests);
