// SPDX-License-Identifier: MIT
// The Start page's project browser (mitcad#1301, files/StartBrowser.hpp)
// over a fixture of two projects with nested folders, as readProjects'
// rows give them: the row and folder remembered and shown again (a folder
// or project gone falls back), a place's folders and design cards with
// their project and folder, the pins of a project's designs, the search
// over every project and the recent list (a recent design in a project
// listed once, by its project key), a preview found on this computer, the
// Tree / Cards view remembered and a project's tree (mitcad#2093), and the
// logs' lines.
#include "UnitTests.hpp"
#include "files/StartBrowser.hpp"
#include "files/StartCardDrag.hpp"
#include "framework/HeldRows.hpp"

#include <cstdio>
#include <optional>

#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QPoint>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVector>

#include "files/RecentDesigns.hpp"
#include "projects/ProjectBrowserData.hpp"
#include "projects/ProjectsTree.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "start_browser.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

ProjectDesignRow design(const QString& path, int version) {
  ProjectDesignRow row;
  row.path = path;
  row.version = version;
  row.recorded = version > 0;
  row.versionTime = 1700000000;
  return row;
}

// Shop (Local): plate at its top, parts/gear and parts/sub/pin; Team
// (Cloud): bolts/hex-bolt and a gear rack at its top; Old without versions
// (not offered). The projects are at `top`.
QVector<ProjectRow> fixture(const QString& top) {
  ProjectRow shop;
  shop.kind = ProjectRow::Kind::Local;
  shop.root = top + QStringLiteral("/Shop");
  shop.folderName = QStringLiteral("Shop");
  shop.name = QStringLiteral("Shop");
  shop.folders = {QStringLiteral("parts"), QStringLiteral("parts/sub")};
  ProjectDesignRow gear = design(QStringLiteral("parts/gear.mitcad"), 2);
  gear.modified = QDateTime::fromString(QStringLiteral("2026-11-01T10:00:00Z"), Qt::ISODate);
  shop.designs << design(QStringLiteral("plate.mitcad"), 1) << gear << design(QStringLiteral("parts/sub/pin.mitcad"), 1);
  ProjectRow team;
  team.kind = ProjectRow::Kind::Cloud;
  team.root = top + QStringLiteral("/Team");
  team.folderName = QStringLiteral("Team");
  team.name = QStringLiteral("Team");
  team.designs << design(QStringLiteral("bolts/hex-bolt.mitcad"), 1) << design(QStringLiteral("gear-rack.mitcad"), 4);
  ProjectRow old;
  old.kind = ProjectRow::Kind::NoHistory;
  old.root = top + QStringLiteral("/Old");
  old.folderName = QStringLiteral("Old");
  old.name = QStringLiteral("Old");
  return browsableProjects({team, old, shop});
}

QStringList keysOf(const QVector<start::Card>& cards) {
  QStringList keys;
  for (const start::Card& card : cards) {
    keys << card.key;
  }
  return keys;
}

void rowTests(const QString& top) {
  const QVector<ProjectRow> projects = fixture(top);
  // Recent when nothing is remembered.
  CHECK(start::loadRow().kind == start::Row::Kind::Recent);
  start::Row pinned;
  pinned.kind = start::Row::Kind::Pinned;
  start::saveRow(pinned);
  CHECK(start::loadRow() == pinned);
  CHECK(QSettings().value(start::rowKey()).toString() == QStringLiteral("pinned"));
  // A project's folder, remembered with its project.
  start::Row place;
  place.kind = start::Row::Kind::Project;
  place.root = top + QStringLiteral("/Shop");
  place.folder = QStringLiteral("parts/sub");
  start::saveRow(place);
  CHECK(start::loadRow() == place);
  CHECK(QSettings().value(start::folderKey()).toString() == QStringLiteral("parts/sub"));
  CHECK(start::shownRow(place, projects) == place);
  // The root spelt otherwise is the same project.
  start::Row spelt = place;
  spelt.root = top + QStringLiteral("/Shop/");
  CHECK(start::shownRow(spelt, projects).root == top + QStringLiteral("/Shop"));
  // A folder gone: the project's top; a project gone: Recent.
  start::Row gone = place;
  gone.folder = QStringLiteral("nothing");
  CHECK(start::shownRow(gone, projects).folder.isEmpty());
  CHECK(start::shownRow(gone, projects).kind == start::Row::Kind::Project);
  gone.root = top + QStringLiteral("/Old");
  CHECK(start::shownRow(gone, projects).kind == start::Row::Kind::Recent);
  CHECK(start::shownRow(pinned, projects) == pinned);
  // Recent again: the project's keys go.
  start::saveRow(start::Row());
  CHECK(start::loadRow().kind == start::Row::Kind::Recent);
  CHECK(!QSettings().contains(start::rootKey()));
  // Rows of Recent and Pinned do not compare their (unused) folders.
  start::Row recentRow;
  recentRow.folder = QStringLiteral("x");
  CHECK(recentRow == start::Row());
  CHECK(place != pinned);
}

void placeTests(const QString& top) {
  const QVector<ProjectRow> projects = fixture(top);
  const QHash<QString, QString> keys = projectKeys(projects);
  const ProjectRow* shop = findProject(projects, top + QStringLiteral("/Shop"));
  CHECK(shop != nullptr);
  if (shop == nullptr) {
    return;
  }
  const QString shopKey = keys.value(shop->root);
  const QString gearPath = top + QStringLiteral("/Shop/parts/gear.mitcad");
  // The top: its folder, then its design.
  const QVector<BrowserEntry> topEntries = folderContents(*shop, shopKey, QString());
  CHECK(start::placeFolders(topEntries).size() == 1);
  CHECK(start::placeLine(placeKey(shopKey, QString()), topEntries) ==
        QStringLiteral("Start page place: Shop (1 folders, 1 designs)"));
  // parts: a sub-folder and the gear, pinned.
  const QVector<BrowserEntry> parts = folderContents(*shop, shopKey, QStringLiteral("parts"));
  const QVector<BrowserEntry> folders = start::placeFolders(parts);
  CHECK(folders.size() == 1 && folders[0].key() == QStringLiteral("Shop/parts/sub/"));
  const QVector<start::Card> cards = start::placeCards(parts, {gearPath});
  CHECK(keysOf(cards) == QStringList{QStringLiteral("Shop/parts/gear.mitcad")});
  if (cards.size() == 1) {
    const start::Card& gear = cards[0];
    CHECK(gear.path == gearPath);
    CHECK(gear.name == QStringLiteral("gear.mitcad"));
    CHECK(gear.type == QStringLiteral("MITCAD"));
    CHECK(gear.location == QStringLiteral("Shop / parts"));
    CHECK(gear.pinned);
    CHECK(gear.inProject && !gear.missing);
    // When it changed: project_tree's time, before the version's.
    CHECK(gear.when == QDateTime::fromString(QStringLiteral("2026-11-01T10:00:00Z"), Qt::ISODate));
  }
  CHECK(start::placeLine(placeKey(shopKey, QStringLiteral("parts")), parts) ==
        QStringLiteral("Start page place: Shop/parts/ (1 folders, 1 designs)"));
  // The sub-folder: no folders, its design not pinned, the version's time.
  const QVector<start::Card> sub =
      start::placeCards(folderContents(*shop, shopKey, QStringLiteral("parts/sub")), {gearPath});
  CHECK(sub.size() == 1 && !sub[0].pinned && sub[0].location == QStringLiteral("Shop / parts / sub"));
  CHECK(sub.size() == 1 && sub[0].when == QDateTime::fromSecsSinceEpoch(1700000000));
  CHECK(start::projectsLine(projects) == QStringLiteral("Start page projects: Shop (local) | Team (cloud)"));
  CHECK(start::projectsLine({}) == QStringLiteral("Start page projects: none"));
}

void viewTests(const QString& top) {
  // Tree when nothing is remembered (mitcad#7844), also in an upgraded
  // MitCad with other Start page choices; Cards for an unknown word or none.
  QSettings().setValue(QStringLiteral("start/compactList"), true);
  CHECK(start::loadView() == start::View::Tree);
  QSettings().remove(QStringLiteral("start/compactList"));
  for (const char* word : {"columns", ""}) {
    QSettings().setValue(start::viewKey(), QString::fromUtf8(word));
    CHECK(start::loadView() == start::View::Cards);
  }
  // Tree, remembered as its word beside the row's keys.
  start::saveView(start::View::Tree);
  CHECK(start::viewKey() == QStringLiteral("start/browseView"));
  CHECK(QSettings().value(start::viewKey()).toString() == QStringLiteral("tree"));
  CHECK(start::loadView() == start::View::Tree);
  // The view is every project's: choosing another row keeps it.
  start::Row place;
  place.kind = start::Row::Kind::Project;
  place.root = top + QStringLiteral("/Team");
  start::saveRow(place);
  start::saveRow(start::Row());
  CHECK(start::loadView() == start::View::Tree);
  start::saveView(start::View::Cards);
  CHECK(QSettings().value(start::viewKey()).toString() == QStringLiteral("cards"));
  CHECK(start::loadView() == start::View::Cards);
  CHECK(start::viewWord(start::View::Tree) == QStringLiteral("tree"));
  CHECK(start::viewWord(start::View::Cards) == QStringLiteral("cards"));
  QSettings().remove(start::viewKey());
  // The folders unfolded for the folder shown.
  CHECK(start::openFolders(QString()).isEmpty());
  CHECK(start::openFolders(QStringLiteral("parts")) == QStringList{QStringLiteral("parts")});
  CHECK(start::openFolders(QStringLiteral("parts/sub")) ==
        (QStringList{QStringLiteral("parts"), QStringLiteral("parts/sub")}));
  // A project's tree: the project, every folder, the folder shown.
  const QVector<ProjectRow> projects = fixture(top);
  const QHash<QString, QString> keys = projectKeys(projects);
  const ProjectRow* shop = findProject(projects, top + QStringLiteral("/Shop"));
  const ProjectRow* team = findProject(projects, top + QStringLiteral("/Team"));
  CHECK(shop != nullptr && team != nullptr);
  if (shop == nullptr || team == nullptr) {
    return;
  }
  CHECK(start::treeLine(*shop, keys.value(shop->root), QStringLiteral("parts")) ==
        QStringLiteral("Start page tree: Shop | Shop/parts/ | Shop/parts/sub/ (current Shop/parts/)"));
  // A folder only its designs name is in the tree too.
  CHECK(start::treeLine(*team, keys.value(team->root), QString()) ==
        QStringLiteral("Start page tree: Team | Team/bolts/ (current Team)"));
}

RecentDesign recentDesign(const QString& path) {
  RecentDesign design;
  design.path = path;
  design.name = QFileInfo(path).fileName();
  design.type = recent::typeText(path);
  design.folder = recent::folderText(path);
  return design;
}

void searchTests(const QString& top) {
  const QVector<ProjectRow> projects = fixture(top);
  const QHash<QString, QString> keys = projectKeys(projects);
  // The recent list: a design in the work folder, Shop's gear (opened from
  // a card) and a STEP file.
  const QList<RecentDesign> recentList{recentDesign(top + QStringLiteral("/work/hex-key.mitcad")),
                                       recentDesign(top + QStringLiteral("/Shop/parts/gear.mitcad")),
                                       recentDesign(top + QStringLiteral("/work/gearbox.step"))};
  // A design of the other project, with its project and folder.
  const QVector<start::Card> hex = start::searchCards(projects, keys, recentList, QStringLiteral("HEX"), {});
  CHECK(keysOf(hex) ==
        (QStringList{QStringLiteral("Team/bolts/hex-bolt.mitcad"), QStringLiteral("hex-key.mitcad")}));
  CHECK(hex.size() == 2 && hex[0].location == QStringLiteral("Team / bolts") && hex[0].inProject);
  CHECK(hex.size() == 2 && !hex[1].inProject && hex[1].location == QStringLiteral("test / work"));
  // Every project, then the recent list; the gear in Shop once.
  const QVector<start::Card> gear = start::searchCards(projects, keys, recentList, QStringLiteral("gear"), {});
  CHECK(keysOf(gear) == (QStringList{QStringLiteral("Shop/parts/gear.mitcad"), QStringLiteral("Team/gear-rack.mitcad"),
                                     QStringLiteral("gearbox.step")}));
  // A name without its suffix; only spaces find nothing.
  CHECK(start::searchCards(projects, keys, recentList, QStringLiteral("mitcad"), {}).isEmpty());
  CHECK(start::searchCards(projects, keys, recentList, QStringLiteral("step"), {}).isEmpty());
  CHECK(start::searchCards(projects, keys, recentList, QStringLiteral("   "), {}).isEmpty());
  CHECK(start::searchCards(projects, keys, recentList, QStringLiteral("nothing"), {}).isEmpty());
  // The lines.
  CHECK(start::searchLine(hex) ==
        QStringLiteral("Start page search results: 2 (Team/bolts/hex-bolt.mitcad | hex-key.mitcad)"));
  CHECK(start::searchLine({}) == QStringLiteral("Start page search results: 0"));
  // Two designs of the same name told apart by their second line.
  ProjectRow other = projects[0];
  other.root = top + QStringLiteral("/Shop2");
  other.folderName = QStringLiteral("Shop2");
  other.name = QStringLiteral("Shop 2");
  QVector<ProjectRow> both = projects;
  both << other;
  both = browsableProjects(both);
  const QVector<start::Card> plates =
      start::searchCards(both, projectKeys(both), {}, QStringLiteral("plate"), {});
  CHECK(plates.size() == 2 && plates[0].name == plates[1].name && plates[0].location != plates[1].location);
}

void previewTests(const QDir& folder) {
  qputenv("MITCAD_THUMBNAIL_DIR", folder.filePath(QStringLiteral("thumbnails")).toUtf8());
  const QString path = folder.filePath(QStringLiteral("Shop/plate.mitcad"));
  CHECK(QDir().mkpath(QFileInfo(path).absolutePath()));
  QFile file(path);
  CHECK(file.open(QIODevice::WriteOnly));
  file.write("{}");
  file.close();
  start::Card card;
  card.path = QFileInfo(path).absoluteFilePath();
  card.inProject = true;
  // No preview yet: none found; the file's own time.
  start::findLocally(&card);
  CHECK(card.preview.isEmpty());
  CHECK(card.when.isValid());
  // A save's preview is found.
  const QString preview = recent::designPreviewPath(card.path);
  CHECK(QDir().mkpath(QFileInfo(preview).absolutePath()));
  QFile png(preview);
  CHECK(png.open(QIODevice::WriteOnly));
  png.write("png");
  png.close();
  start::findLocally(&card);
  CHECK(card.preview == preview);
  qunsetenv("MITCAD_THUMBNAIL_DIR");
}

// A project design card's Rename… and Delete (mitcad#5673): offered for a
// Local or git project's design only; the name asked starts without
// .mitcad; the new path stays in the design's folder, and a name that
// cannot be a design's gives none.
void designEditTests(const QString& top) {
  const QVector<ProjectRow> projects = fixture(top);
  const QHash<QString, QString> keys = projectKeys(projects);
  const ProjectRow* shop = findProject(projects, top + QStringLiteral("/Shop"));
  const ProjectRow* team = findProject(projects, top + QStringLiteral("/Team"));
  CHECK(shop != nullptr && team != nullptr);
  if (shop == nullptr || team == nullptr) {
    return;
  }
  const QStringList none;
  const QVector<start::Card> partsCards =
      start::placeCards(folderContents(*shop, keys.value(shop->root), QStringLiteral("parts")), none);
  CHECK(partsCards.size() == 1);
  if (partsCards.size() != 1) {
    return;
  }
  const start::Card gear = partsCards.first();
  CHECK(gear.projectRoot == top + QStringLiteral("/Shop"));
  CHECK(gear.projectPath == QStringLiteral("parts/gear.mitcad"));
  // Local (Shop) and git (Team) projects' designs.
  CHECK(start::designEditable(gear, projects));
  const QVector<start::Card> teamCards =
      start::placeCards(folderContents(*team, keys.value(team->root), QStringLiteral("bolts")), none);
  CHECK(!teamCards.isEmpty());
  for (const start::Card& card : teamCards) {
    CHECK(start::designEditable(card, projects));
  }
  // Not a recent design outside the projects, nor a MitCad Cloud working
  // copy's design, nor a design of a project no longer listed.
  RecentDesign lone;
  lone.path = top + QStringLiteral("/elsewhere/lone.mitcad");
  lone.name = QStringLiteral("lone.mitcad");
  CHECK(!start::designEditable(start::recentCard(lone), projects));
  QVector<ProjectRow> cloudCopy = projects;
  for (ProjectRow& row : cloudCopy) {
    if (row.folderName == QLatin1String("Shop")) {
      row.kind = ProjectRow::Kind::MitCadCloud;
    }
  }
  CHECK(!start::designEditable(gear, cloudCopy));
  CHECK(!start::designEditable(gear, {}));
  // The name asked, and the new paths.
  CHECK(start::designBaseName(gear) == QStringLiteral("gear"));
  CHECK(start::renamedDesignPath(gear, QStringLiteral("spur gear")) == QStringLiteral("parts/spur gear.mitcad"));
  CHECK(start::renamedDesignPath(gear, QStringLiteral(" rack.mitcad ")) == QStringLiteral("parts/rack.mitcad"));
  CHECK(start::renamedDesignPath(gear, QStringLiteral("gear")) == gear.projectPath);
  for (const char* bad : {"", "  ", ".mitcad", ".hidden", "gear.", "a/b", "a\\b", "a:b", "a*b", "a?b", "a|b", "a\"b",
                          "a<b", "a>b"}) {
    CHECK(start::renamedDesignPath(gear, QString::fromUtf8(bad)).isEmpty());
  }
  const QVector<start::Card> shopTop = start::placeCards(folderContents(*shop, keys.value(shop->root), QString()), none);
  CHECK(shopTop.size() == 1);
  if (shopTop.size() == 1) {
    CHECK(start::renamedDesignPath(shopTop.first(), QStringLiteral("base")) == QStringLiteral("base.mitcad"));
  }
  // A recent design's card has no project path to rename in.
  CHECK(start::renamedDesignPath(start::recentCard(lone), QStringLiteral("other")).isEmpty());

  // A card dropped on a folder (mitcad#7379): deeper, and back to the top,
  // the file's name kept.
  const QString sub = QStringLiteral("parts/sub");
  CHECK(start::movedPath(gear, shop->root, sub, projects) == QStringLiteral("parts/sub/gear.mitcad"));
  CHECK(start::movedPath(gear, shop->root, QString(), projects) == QStringLiteral("gear.mitcad"));
  // Not the folder it is in, another project's, a folder that is not there,
  // nor a design whose project is not edited here.
  CHECK(start::movedPath(gear, shop->root, QStringLiteral("parts"), projects).isEmpty());
  CHECK(start::movedPath(gear, team->root, QStringLiteral("bolts"), projects).isEmpty());
  CHECK(start::movedPath(gear, shop->root, QStringLiteral("gone"), projects).isEmpty());
  CHECK(start::movedPath(gear, shop->root, sub, cloudCopy).isEmpty());
  // The projects read again while the card is dragged: the drop goes by what
  // they list then, the design and the folder both.
  HeldRows rows(nullptr, [] {}); // none waits here (tests/held_rows.cpp)
  start::CardDrag drag(rows);
  drag.press(gear, QPoint(100, 100));
  CHECK(!drag.move(QPoint(103, 102), 10) && !drag.taken());
  CHECK(drag.move(QPoint(120, 100), 10) && drag.taken());
  QVector<ProjectRow> readAgain = projects;
  for (ProjectRow& row : readAgain) {
    row.folders.removeAll(sub);
    row.designs.removeIf([&sub](const ProjectDesignRow& each) { return each.path.startsWith(sub); });
  }
  const std::optional<start::Card> dropped = drag.release();
  CHECK(dropped && start::movedPath(*dropped, shop->root, sub, readAgain).isEmpty());
  CHECK(dropped && start::movedPath(*dropped, shop->root, QString(), readAgain) == QStringLiteral("gear.mitcad"));
  for (ProjectRow& row : readAgain) {
    row.designs.removeIf([&gear](const ProjectDesignRow& each) { return each.path == gear.projectPath; });
  }
  CHECK(dropped && start::movedPath(*dropped, shop->root, QString(), readAgain).isEmpty());
  // One drop for a drag, none for a click.
  CHECK(!drag.release());
  drag.press(gear, QPoint(100, 100));
  CHECK(!drag.release());
  // Canceled: the button's events stay the drag's until it goes up (no
  // click), and nothing is dropped.
  drag.press(gear, QPoint(100, 100));
  CHECK(drag.move(QPoint(100, 140), 10));
  drag.cancel();
  CHECK(!drag.move(QPoint(100, 180), 10) && drag.taken());
  CHECK(!drag.release() && !drag.taken());
}

// The project view's New Folder… (mitcad#5961): where it is offered, and
// the new folder's path for the name typed.
void newFolderTests(const QString& top) {
  const QVector<ProjectRow> projects = fixture(top);
  const QString shop = top + QStringLiteral("/Shop");
  const QString team = top + QStringLiteral("/Team");
  // Local (Shop) and git (Team) projects.
  CHECK(start::foldersEditable(shop, projects));
  CHECK(start::foldersEditable(team, projects));
  // Not a MitCad Cloud working copy, a project without versions, one that
  // is gone or not listed.
  for (const ProjectRow::Kind kind : {ProjectRow::Kind::MitCadCloud, ProjectRow::Kind::NoHistory,
                                      ProjectRow::Kind::Missing, ProjectRow::Kind::Unreadable}) {
    QVector<ProjectRow> other = projects;
    for (ProjectRow& row : other) {
      if (row.folderName == QLatin1String("Shop")) {
        row.kind = kind;
      }
    }
    CHECK(!start::foldersEditable(shop, other));
  }
  CHECK(!start::foldersEditable(shop, {}));
  CHECK(!start::foldersEditable(QString(), projects));
  CHECK(!start::foldersEditable(top + QStringLiteral("/Elsewhere"), projects));
  // At the top, in a folder, in a folder's folder; the name trimmed.
  CHECK(start::newFolderPath(QString(), QStringLiteral("drawings")) == QStringLiteral("drawings"));
  CHECK(start::newFolderPath(QStringLiteral("parts"), QStringLiteral(" New Folder 2 ")) ==
        QStringLiteral("parts/New Folder 2"));
  CHECK(start::newFolderPath(QStringLiteral("parts/sub"), QStringLiteral("x")) == QStringLiteral("parts/sub/x"));
  for (const char* bad : {"", "  ", ".hidden", "name.", "a/b", "a\\b", "a:b", "a*b", "a?b", "a|b", "a\"b", "a<b",
                          "a>b", "a\tb"}) {
    CHECK(start::newFolderPath(QStringLiteral("parts"), QString::fromUtf8(bad)).isEmpty());
  }
}

// A design card's Show in Folder (mitcad#5998): the folder that holds the
// file, for a project's design and a recent design alike; none (the entry
// off) when the file is not on this computer. Runs after previewTests,
// which writes Shop/plate.mitcad.
void showInFolderTests(const QString& top) {
  const QVector<ProjectRow> projects = fixture(top);
  const QHash<QString, QString> keys = projectKeys(projects);
  const ProjectRow* shop = findProject(projects, top + QStringLiteral("/Shop"));
  CHECK(shop != nullptr);
  if (shop == nullptr) {
    return;
  }
  const QStringList none;
  const QVector<start::Card> shopTop = start::placeCards(folderContents(*shop, keys.value(shop->root), QString()), none);
  CHECK(shopTop.size() == 1);
  if (shopTop.size() == 1) {
    CHECK(QFileInfo(shopTop.first().path).isFile());
    CHECK(start::designFolder(shopTop.first()) == top + QStringLiteral("/Shop"));
  }
  // A project's design whose file is not here (as a MitCad Cloud design
  // not yet on disk): off.
  const QVector<start::Card> partsCards =
      start::placeCards(folderContents(*shop, keys.value(shop->root), QStringLiteral("parts")), none);
  CHECK(partsCards.size() == 1);
  if (partsCards.size() == 1) {
    CHECK(!QFileInfo::exists(partsCards.first().path));
    CHECK(start::designFolder(partsCards.first()).isEmpty());
  }
  // A recent design: its folder while its file is there, none once gone.
  RecentDesign present;
  present.path = top + QStringLiteral("/Shop/plate.mitcad");
  present.name = QStringLiteral("plate.mitcad");
  CHECK(start::designFolder(start::recentCard(present)) == top + QStringLiteral("/Shop"));
  RecentDesign gone = present;
  gone.path = top + QStringLiteral("/elsewhere/gone.mitcad");
  gone.name = QStringLiteral("gone.mitcad");
  gone.missing = true;
  CHECK(start::designFolder(start::recentCard(gone)).isEmpty());
  // Marked missing although a file is there (the list read before it came
  // back): off until the list is read again.
  RecentDesign stale = present;
  stale.missing = true;
  CHECK(start::designFolder(start::recentCard(stale)).isEmpty());
  // No path, or a relative one: off.
  CHECK(start::designFolder(start::Card()).isEmpty());
  start::Card relative;
  relative.path = QStringLiteral("plate.mitcad");
  CHECK(start::designFolder(relative).isEmpty());
}

} // namespace

int startBrowserTests() {
  // The settings of the test's own, as recent_designs.cpp has them.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadStartBrowserTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadStartBrowserTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  QSettings().clear();
  const QString top = QDir::fromNativeSeparators(QDir(directory.path()).filePath(QStringLiteral("test")));

  rowTests(top);
  placeTests(top);
  viewTests(top);
  searchTests(top);
  previewTests(QDir(top));
  designEditTests(top);
  newFolderTests(top);
  showInFolderTests(top);

  QSettings().clear();
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(startBrowserTests);
