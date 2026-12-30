// SPDX-License-Identifier: MIT
// A project's other files (mitcad#2204) in File > Open from Project: a
// place's contents with them after its sub-folders and designs, sorted by
// name; and on the Start page (mitcad#7844): their cards in Tree, and where a
// file or a folder dropped on a folder goes.
#include "UnitTests.hpp"
#include "files/StartBrowser.hpp"
#include "projects/ProjectBrowserData.hpp"
#include "projects/ProjectRowText.hpp"

#include <cstdio>

#include <QHash>
#include <QString>
#include <QStringList>
#include <QVector>

#include "projects/ProjectsTree.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "project_files.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

ProjectFileRow file(const QString& path, bool recorded, bool changed) {
  ProjectFileRow row;
  row.path = path;
  row.size = 1024;
  row.recorded = recorded;
  row.changed = changed;
  return row;
}

void browserTests() {
  ProjectRow shop;
  shop.kind = ProjectRow::Kind::Local;
  shop.root = QStringLiteral("/work/Shop");
  shop.name = QStringLiteral("Shop");
  shop.folderName = QStringLiteral("Shop");
  shop.folders = {QStringLiteral("docs")};
  ProjectDesignRow plate;
  plate.path = QStringLiteral("plate.mitcad");
  plate.version = 1;
  plate.recorded = true;
  shop.designs << plate;
  shop.files << file(QStringLiteral("zebra.pdf"), true, false) << file(QStringLiteral("Photo.png"), false, true)
             << file(QStringLiteral("docs/datasheet.pdf"), true, true);
  const QVector<BrowserEntry> top = folderContents(shop, QStringLiteral("Shop"), QString());
  QStringList words;
  for (const BrowserEntry& entry : top) {
    words << entryWords(entry);
  }
  // Sub-folders, designs, then the other files by name (case ignored).
  CHECK(words == (QStringList{QStringLiteral("docs/"), QStringLiteral("plate.mitcad v1"),
                              QStringLiteral("Photo.png file, not recorded"),
                              QStringLiteral("zebra.pdf file, recorded")}));
  CHECK(top.size() == 4 && top[2].kind == BrowserEntry::Kind::File);
  CHECK(top.size() == 4 && top[2].name == QStringLiteral("Photo.png"));
  CHECK(top.size() == 4 && top[2].key() == QStringLiteral("Shop/Photo.png"));
  const QVector<BrowserEntry> docs = folderContents(shop, QStringLiteral("Shop"), QStringLiteral("docs"));
  CHECK(docs.size() == 1 && entryWords(docs[0]) == QStringLiteral("datasheet.pdf file, changed"));
  // The Start page (mitcad#7844): in Tree the other files after the designs,
  // each with its whole name; a folder that holds nothing else is not empty.
  // In Cards the designs alone.
  const QString plateKey = QStringLiteral("Shop/plate.mitcad");
  QStringList shown;
  for (const start::Card& card : start::placeCards(top, {}, true)) {
    shown << card.key;
    CHECK((card.kind == start::Card::Kind::File) == (card.key != plateKey));
  }
  CHECK(shown == (QStringList{plateKey, QStringLiteral("Shop/Photo.png"), QStringLiteral("Shop/zebra.pdf")}));
  CHECK(start::placeCards(top, {}).size() == 1);
  CHECK(start::placeLine(QStringLiteral("Shop"), top) ==
        QStringLiteral("Start page place: Shop (1 folders, 1 designs, 2 files)"));
  const QVector<start::Card> inDocs = start::placeCards(docs, {}, true);
  CHECK(inDocs.size() == 1 && inDocs[0].name == QStringLiteral("datasheet.pdf") &&
        inDocs[0].type == QStringLiteral("PDF") && !inDocs[0].pinned);
  // A file dropped on another folder of its project keeps its name; not on
  // the folder it is in, nor in a MitCad Cloud working copy.
  if (inDocs.size() == 1) {
    CHECK(start::movedPath(inDocs[0], shop.root, QString(), {shop}) == QStringLiteral("datasheet.pdf"));
    CHECK(start::movedPath(inDocs[0], shop.root, QStringLiteral("docs"), {shop}).isEmpty());
    ProjectRow cloud = shop;
    cloud.kind = ProjectRow::Kind::MitCadCloud;
    CHECK(start::movedPath(inDocs[0], shop.root, QString(), {cloud}).isEmpty());
  }
  // A folder: into another one and back to the top, never into itself or a
  // folder below it (one whose name only begins alike is another).
  ProjectRow nested = shop;
  nested.folders = {QStringLiteral("docs"), QStringLiteral("docs/old"), QStringLiteral("docs-2027")};
  const start::Card folder = start::folderCard(nested, QStringLiteral("Shop"), QStringLiteral("docs"));
  const start::Card inner = start::folderCard(nested, QStringLiteral("Shop"), QStringLiteral("docs/old"));
  CHECK(start::movedPath(folder, shop.root, QStringLiteral("docs-2027"), {nested}) == QStringLiteral("docs-2027/docs"));
  CHECK(start::movedPath(inner, shop.root, QString(), {nested}) == QStringLiteral("old"));
  for (const QString& refused : {QString(), QStringLiteral("docs"), QStringLiteral("docs/old")}) {
    CHECK(start::movedPath(folder, shop.root, refused, {nested}).isEmpty());
  }
  // The search finds designs only.
  QHash<QString, QString> keys;
  keys.insert(shop.root, QStringLiteral("Shop"));
  CHECK(searchDesigns({shop}, keys, QStringLiteral("photo"), QString()).isEmpty());
}

} // namespace

int projectFileTests() {
  failures = 0;
  browserTests();
  return failures;
}
MITCAD_UNIT_TEST(projectFileTests);
