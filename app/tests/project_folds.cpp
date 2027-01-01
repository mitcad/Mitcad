// SPDX-License-Identifier: MIT
// The Projects panel's folded folders (mitcad#2619, GitHub
// mitcad/Mitcad#691): Collapse All on a project folds every folder below
// it; a folder opened by hand is kept open; the folds are per project and
// survive the setting written and read again (a restart); a fresh profile has
// none; folds of folders that are gone are dropped.
#include "UnitTests.hpp"
#include "projects/ProjectFolds.hpp"

#include <cstdio>

#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "project_folds.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::ProjectFolds;

const QString kShop = QStringLiteral("/work/projects/Shop");
const QString kYard = QStringLiteral("/work/projects/Yard");

// Three levels in two branches, as the Projects tree lists them.
const QStringList kShopFolders = {
    QStringLiteral("frame"),       QStringLiteral("frame/rails"), QStringLiteral("frame/rails/ends"),
    QStringLiteral("frame/posts"), QStringLiteral("parts"),       QStringLiteral("parts/small"),
};

void collapseTests() {
  // A fresh profile: everything open.
  ProjectFolds folds;
  CHECK(folds.isEmpty());
  CHECK(!folds.isFolded(kShop, QStringLiteral("frame")));

  // A folder closed by hand in the second project before.
  CHECK(folds.setFolded(kYard, QStringLiteral("posts/caps"), true));
  CHECK(!folds.setFolded(kYard, QStringLiteral("posts/caps"), true));

  // Collapse All on the project's row: every folder of the project, none of
  // the other project's changed.
  CHECK(folds.foldBranch(kShop, QString(), kShopFolders));
  // Sorted.
  CHECK(folds.folded(kShop) == (QStringList{QStringLiteral("frame"), QStringLiteral("frame/posts"),
                                            QStringLiteral("frame/rails"), QStringLiteral("frame/rails/ends"),
                                            QStringLiteral("parts"), QStringLiteral("parts/small")}));
  for (const QString& folder : kShopFolders) {
    CHECK(folds.isFolded(kShop, folder));
  }
  CHECK(folds.folded(kYard) == QStringList{QStringLiteral("posts/caps")});
  // Again: nothing changes.
  CHECK(!folds.foldBranch(kShop, QString(), kShopFolders));

  // A nested folder opened by hand, then its parent: they stay open, the
  // deeper one stays folded.
  CHECK(folds.setFolded(kShop, QStringLiteral("frame"), false));
  CHECK(folds.setFolded(kShop, QStringLiteral("frame/rails"), false));
  CHECK(!folds.setFolded(kShop, QStringLiteral("frame/rails"), false));
  CHECK(!folds.isFolded(kShop, QStringLiteral("frame")));
  CHECK(!folds.isFolded(kShop, QStringLiteral("frame/rails")));
  CHECK(folds.isFolded(kShop, QStringLiteral("frame/rails/ends")));
}

void goneTests() {
  ProjectFolds folds;
  CHECK(folds.foldBranch(kShop, QString(), kShopFolders));
  // frame/posts renamed to frame/legs outside MitCad, parts/small deleted: their folds go,
  // the new name starts open.
  const QStringList now = {QStringLiteral("frame"),      QStringLiteral("frame/rails"),
                           QStringLiteral("frame/rails/ends"), QStringLiteral("frame/legs"),
                           QStringLiteral("parts")};
  CHECK(folds.keepOnly(kShop, now));
  CHECK(!folds.isFolded(kShop, QStringLiteral("frame/posts")));
  CHECK(!folds.isFolded(kShop, QStringLiteral("parts/small")));
  CHECK(!folds.isFolded(kShop, QStringLiteral("frame/legs")));
  CHECK(folds.isFolded(kShop, QStringLiteral("frame/rails/ends")));
  CHECK(!folds.keepOnly(kShop, now));
  // A project without folds: nothing to drop.
  CHECK(!folds.keepOnly(kYard, {}));
  // Every folder gone: the project is no longer kept.
  CHECK(folds.keepOnly(kShop, {}));
  CHECK(folds.isEmpty());
}

// A folder renamed or moved by MitCad keeps its fold and those in it, so that
// the rows below it keep their places.
void movedTests() {
  ProjectFolds folds;
  folds.foldBranch(kShop, QStringLiteral("frame"), kShopFolders);
  folds.setFolded(kShop, QStringLiteral("frame/posts"), false);
  folds.setFolded(kShop, QStringLiteral("frames"), true); // no folder of frame
  folds.setFolded(kYard, QStringLiteral("frame"), true);
  CHECK(folds.moveBranch(kShop, QStringLiteral("frame"), QStringLiteral("parts/base")));
  CHECK(folds.folded(kShop) == (QStringList{QStringLiteral("frames"), QStringLiteral("parts/base"),
                                            QStringLiteral("parts/base/rails"), QStringLiteral("parts/base/rails/ends")}));
  CHECK(folds.folded(kYard) == QStringList{QStringLiteral("frame")});
  // Every window's panel does it: the second time nothing changes.
  CHECK(!folds.moveBranch(kShop, QStringLiteral("frame"), QStringLiteral("parts/base")));
}

void settingTests() {
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString file = directory.filePath(QStringLiteral("folds.ini"));
  {
    // A fresh profile: no setting, nothing folded.
    const QSettings fresh(file, QSettings::IniFormat);
    CHECK(ProjectFolds::load(fresh).isEmpty());
  }
  {
    QSettings settings(file, QSettings::IniFormat);
    ProjectFolds folds;
    folds.foldBranch(kShop, QString(), kShopFolders);
    folds.setFolded(kShop, QStringLiteral("frame"), false);
    folds.setFolded(kYard, QStringLiteral("posts"), true);
    folds.save(settings);
    settings.sync();
  }
  {
    // Read again, as after a restart.
    const QSettings settings(file, QSettings::IniFormat);
    const ProjectFolds folds = ProjectFolds::load(settings);
    CHECK(!folds.isFolded(kShop, QStringLiteral("frame")));
    CHECK(folds.isFolded(kShop, QStringLiteral("frame/rails")));
    CHECK(folds.isFolded(kShop, QStringLiteral("parts/small")));
    CHECK(folds.isFolded(kYard, QStringLiteral("posts")));
    CHECK(!folds.isFolded(kYard, QStringLiteral("posts/caps")));
    CHECK(folds.folded(kShop).size() == kShopFolders.size() - 1);
  }
  {
    // Everything opened again: the setting is removed.
    QSettings settings(file, QSettings::IniFormat);
    ProjectFolds folds = ProjectFolds::load(settings);
    for (const QString& folder : kShopFolders) {
      folds.setFolded(kShop, folder, false);
    }
    folds.setFolded(kYard, QStringLiteral("posts"), false);
    CHECK(folds.isEmpty());
    folds.save(settings);
    CHECK(!settings.contains(ProjectFolds::settingKey()));
  }
  // Text that is not the setting's: nothing folded.
  CHECK(ProjectFolds::fromText(QStringLiteral("[1, 2]")).isEmpty());
  CHECK(ProjectFolds::fromText(QStringLiteral("not json")).isEmpty());
  CHECK(ProjectFolds::fromText(QStringLiteral("{\"/a\": [3, \"b\"]}")).folded(QStringLiteral("/a")) ==
        QStringList{QStringLiteral("b")});
  // The text is stable: sorted keys and folders.
  ProjectFolds folds;
  folds.setFolded(kShop, QStringLiteral("parts"), true);
  folds.setFolded(kShop, QStringLiteral("frame"), true);
  CHECK(folds.toText() ==
        QStringLiteral("{\"%1\":[\"frame\",\"parts\"]}").arg(ProjectFolds::projectKey(kShop)));
  CHECK(ProjectFolds::fromText(folds.toText()).toText() == folds.toText());
}

} // namespace

int projectFoldsTests() {
  failures = 0;
  collapseTests();
  goneTests();
  movedTests();
  settingTests();
  return failures;
}
MITCAD_UNIT_TEST(projectFoldsTests);
