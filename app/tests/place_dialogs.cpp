// SPDX-License-Identifier: MIT
// One Open and one Save As (mitcad#2628, files/PlaceDialogs.hpp,
// files/RecentEntries.hpp): Open…'s places with and without MitCad Cloud,
// a typed path, the Projects page's projects and designs with Read-only,
// the Git address; Save As…'s places, its typed file and its width for the
// proposed path (mitcad#5899); File › Open
// Recent's entries with their kinds, icons, tooltips and order.
#include "UnitTests.hpp"
#include "files/PlaceDialogs.hpp"
#include "files/RecentEntries.hpp"

#include <cstdio>
#include <optional>

#include <QApplication>
#include <QCheckBox>
#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QFont>
#include <QFontMetrics>
#include <QKeyEvent>
#include <QLineEdit>
#include <QListWidget>
#include <QPushButton>
#include <QRect>
#include <QScreen>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTreeWidget>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "place_dialogs.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QStringList keys(std::initializer_list<const char*> list) {
  QStringList result;
  for (const char* key : list) {
    result << QString::fromLatin1(key);
  }
  return result;
}

void placeTests() {
  CHECK(places::openPlaces(false) == keys({"computer", "projects", "git"}));
  CHECK(places::openPlaces(true) == keys({"computer", "projects", "cloud", "git"}));
  CHECK(places::saveAsPlaces(false) == keys({"computer", "projects"}));
  CHECK(places::saveAsPlaces(true) == keys({"computer", "projects", "cloud"}));
  CHECK(places::placeName(QStringLiteral("computer"), false) == QStringLiteral("This computer"));
  CHECK(places::placeName(QStringLiteral("projects"), false) == QStringLiteral("Projects"));
  CHECK(places::placeName(QStringLiteral("projects"), true) == QStringLiteral("A project"));
  CHECK(places::placeName(QStringLiteral("cloud"), false) == QStringLiteral("MitCad Cloud"));
  CHECK(places::placeName(QStringLiteral("git"), false) == QStringLiteral("Git address"));
  CHECK(places::readOnlyApplies(QStringLiteral("computer")));
  CHECK(places::readOnlyApplies(QStringLiteral("projects")));
  CHECK(!places::readOnlyApplies(QStringLiteral("cloud")));
  CHECK(!places::readOnlyApplies(QStringLiteral("git")));
}

void pathTests() {
  QTemporaryDir dir;
  const QString folder = QDir::cleanPath(dir.path());
  CHECK(places::resolvePath(QString(), folder).isEmpty());
  CHECK(places::resolvePath(QStringLiteral("   "), folder).isEmpty());
  CHECK(places::resolvePath(QStringLiteral("part.step"), folder) == folder + QStringLiteral("/part.step"));
  CHECK(places::resolvePath(QStringLiteral("sub/part"), folder, QStringLiteral("mitcad")) ==
        folder + QStringLiteral("/sub/part.mitcad"));
  CHECK(places::resolvePath(QStringLiteral("part.mitcad"), folder, QStringLiteral("mitcad")) ==
        folder + QStringLiteral("/part.mitcad"));
  // Absolute, native separators and quotes as file managers copy paths.
  const QString other = folder + QStringLiteral("/other/a.mitcad");
  CHECK(places::resolvePath(QDir::toNativeSeparators(other), QStringLiteral("unused")) == other);
  CHECK(places::resolvePath(QStringLiteral("\"%1\"").arg(other), QString()) == other);
}

QVector<ProjectRow> fixtureRows(const QString& base) {
  ProjectRow shop;
  shop.kind = ProjectRow::Kind::Local;
  shop.root = base + QStringLiteral("/Shop");
  shop.name = QStringLiteral("Shop");
  shop.folderName = QStringLiteral("Shop");
  ProjectDesignRow plate;
  plate.path = QStringLiteral("plate.mitcad");
  ProjectDesignRow gear;
  gear.path = QStringLiteral("parts/gear.mitcad");
  shop.designs = {plate, gear};
  ProjectRow garden;
  garden.kind = ProjectRow::Kind::Cloud;
  garden.root = base + QStringLiteral("/Garden");
  garden.name = QStringLiteral("example.com/team/garden");
  garden.folderName = QStringLiteral("Garden");
  ProjectDesignRow bed;
  bed.path = QStringLiteral("bed.mitcad");
  garden.designs = {bed};
  ProjectRow gone;
  gone.kind = ProjectRow::Kind::Missing;
  gone.root = base + QStringLiteral("/Gone");
  gone.name = QStringLiteral("Gone");
  gone.folderName = QStringLiteral("Gone");
  ProjectRow hosted;
  hosted.kind = ProjectRow::Kind::MitCadCloud;
  hosted.root = base + QStringLiteral("/Hook");
  hosted.name = QStringLiteral("Hook");
  hosted.folderName = QStringLiteral("Hook");
  return {shop, garden, gone, hosted};
}

void projectKindTests() {
  const QVector<ProjectRow> rows = fixtureRows(QStringLiteral("/base"));
  CHECK(places::projectKind(rows.at(0)) == QStringLiteral("local"));
  CHECK(places::projectKind(rows.at(1)) == QStringLiteral("git"));
  CHECK(places::projectKind(rows.at(2)).isEmpty());
  CHECK(places::projectKind(rows.at(3)) == QStringLiteral("mitcad-cloud"));
  ProjectRow noRemote = rows.at(0);
  noRemote.noRemoteChosen = true;
  CHECK(places::projectKind(noRemote) == QStringLiteral("git"));
}

void openDialogTests() {
  QTemporaryDir dir;
  const QString base = QDir::cleanPath(dir.path());
  OpenPlacesOptions options;
  options.folder = base;
  options.recent = {base + QStringLiteral("/recent.mitcad")};
  OpenPlacesDialog dialog(options);
  CHECK(dialog.places() == keys({"computer", "projects", "git"}));
  CHECK(dialog.place() == QStringLiteral("computer"));
  CHECK(dialog.windowTitle() == QStringLiteral("Open"));
  CHECK(dialog.readOnlyEnabled());
  // Nothing typed: nothing to open yet.
  CHECK(!dialog.current().has_value());
  auto* path = dialog.findChild<QLineEdit*>(QStringLiteral("openPath"));
  CHECK(path != nullptr);
  if (path != nullptr) {
    path->setText(QStringLiteral("part.step"));
    const std::optional<OpenPlacesChoice> typed = dialog.current();
    CHECK(typed && typed->action == OpenPlacesChoice::Action::File);
    CHECK(typed && typed->path == base + QStringLiteral("/part.step"));
    CHECK(typed && !typed->readOnly);
  }
  // A recent file chosen fills the path.
  auto* recentList = dialog.findChild<QListWidget*>(QStringLiteral("openRecent"));
  CHECK(recentList != nullptr && recentList->count() == 1);
  if (recentList != nullptr && recentList->count() == 1) {
    recentList->setCurrentItem(nullptr);
    recentList->setCurrentRow(0);
    const std::optional<OpenPlacesChoice> chosen = dialog.current();
    CHECK(chosen && chosen->path == base + QStringLiteral("/recent.mitcad"));
  }
  // The Git address: Read-only does not apply; an address is needed.
  dialog.showPlace(QStringLiteral("git"));
  CHECK(dialog.place() == QStringLiteral("git"));
  CHECK(!dialog.readOnlyEnabled());
  CHECK(!dialog.current().has_value());
  if (auto* address = dialog.findChild<QLineEdit*>(QStringLiteral("openGitAddress"))) {
    address->setText(QStringLiteral(" https://example.com/team/bracket.git "));
    const std::optional<OpenPlacesChoice> git = dialog.current();
    CHECK(git && git->action == OpenPlacesChoice::Action::Git);
    CHECK(git && git->url == QStringLiteral("https://example.com/team/bracket.git"));
  } else {
    CHECK(false);
  }
  // MitCad Cloud is not listed while it is off: This computer instead.
  dialog.showPlace(QStringLiteral("cloud"));
  CHECK(dialog.place() == QStringLiteral("computer"));

  // Projects: the listed projects and their designs, a missing one left
  // out; a project opens, a design opens, read-only when checked.
  dialog.showPlace(QStringLiteral("projects"));
  CHECK(dialog.place() == QStringLiteral("projects"));
  CHECK(!dialog.current().has_value());
  dialog.setProjects(fixtureRows(base));
  auto* tree = dialog.findChild<QTreeWidget*>(QStringLiteral("openProjects"));
  CHECK(tree != nullptr && tree->topLevelItemCount() == 3);
  CHECK(!dialog.selectProjectItem(QStringLiteral("Gone")));
  CHECK(dialog.selectProjectItem(QStringLiteral("Shop")));
  const std::optional<OpenPlacesChoice> project = dialog.current();
  CHECK(project && project->action == OpenPlacesChoice::Action::Project);
  CHECK(project && project->root == base + QStringLiteral("/Shop"));
  CHECK(!dialog.readOnlyEnabled()); // a project's row: no read-only
  CHECK(dialog.selectProjectItem(QStringLiteral("Garden/bed.mitcad")));
  CHECK(dialog.readOnlyEnabled());
  CHECK(dialog.selectProjectItem(QStringLiteral("Shop/parts/gear.mitcad")));
  auto* readOnly = dialog.findChild<QCheckBox*>(QStringLiteral("openReadOnly"));
  CHECK(readOnly != nullptr);
  if (readOnly != nullptr) {
    readOnly->setChecked(true);
  }
  dialog.choose();
  const std::optional<OpenPlacesChoice> design = dialog.choice();
  CHECK(design && design->action == OpenPlacesChoice::Action::Design);
  CHECK(design && design->place == QStringLiteral("projects"));
  CHECK(design && design->root == base + QStringLiteral("/Shop"));
  CHECK(design && design->path == base + QStringLiteral("/Shop/parts/gear.mitcad"));
  CHECK(design && design->readOnly);
  CHECK(dialog.result() == QDialog::Accepted);

  // MitCad Cloud on: listed before the Git address; Continue hands over.
  OpenPlacesOptions cloudOptions;
  cloudOptions.cloudOn = true;
  cloudOptions.place = QStringLiteral("cloud");
  OpenPlacesDialog cloud(cloudOptions);
  CHECK(cloud.places() == keys({"computer", "projects", "cloud", "git"}));
  CHECK(cloud.place() == QStringLiteral("cloud"));
  CHECK(!cloud.readOnlyEnabled());
  const std::optional<OpenPlacesChoice> shared = cloud.current();
  CHECK(shared && shared->action == OpenPlacesChoice::Action::Cloud);
  // The places list shows the names.
  if (auto* list = cloud.findChild<QListWidget*>(QStringLiteral("openPlaces"))) {
    CHECK(list->count() == 4);
    CHECK(list->count() == 4 && list->item(2)->text() == QStringLiteral("MitCad Cloud"));
    CHECK(list->count() == 4 && list->item(3)->text() == QStringLiteral("Git address"));
  } else {
    CHECK(false);
  }
}

// A design's path under the root, `folders` nested folders deep.
QString nestedPath(int folders) {
  QString path = QDir::rootPath() + QStringLiteral("designs");
  for (int i = 0; i < folders; ++i) {
    path += QStringLiteral("/folder-%1").arg(i, 2, 10, QLatin1Char('0'));
  }
  return path + QStringLiteral("/bracket.mitcad");
}

// The shallowest nested path whose text in `font` is at least `width`
// pixels wide.
QString nestedPathWider(const QFont& font, int width) {
  const QFontMetrics metrics(font);
  int folders = 0;
  while (metrics.horizontalAdvance(QDir::toNativeSeparators(nestedPath(folders))) < width && folders < 400) {
    ++folders;
  }
  return nestedPath(folders);
}

// Whether the shown `field` shows its whole text without scrolling it: the
// cursor at the end stands the text's width right of the cursor at the
// start. Painting (grab) scrolls the text to the cursor, as on screen.
bool showsWhole(QLineEdit* field) {
  const QString text = field->text();
  field->setCursorPosition(static_cast<int>(text.size()));
  static_cast<void>(field->grab());
  const QRect end = field->inputMethodQuery(Qt::ImCursorRectangle).toRect();
  field->setCursorPosition(0);
  static_cast<void>(field->grab());
  const QRect start = field->inputMethodQuery(Qt::ImCursorRectangle).toRect();
  return end.x() - start.x() >= QFontMetrics(field->font()).horizontalAdvance(text) - 1;
}

// Whether the shown `field` shows its text and the room after it whole.
bool showsWithRoom(QLineEdit* field) {
  const QString text = field->text();
  field->setText(text + QString(SaveAsPlacesDialog::kPathRoom, QLatin1Char('x')));
  const bool whole = showsWhole(field);
  field->setText(text);
  return whole;
}

SaveAsPlacesOptions widthOptions(const QString& path) {
  SaveAsPlacesOptions options;
  options.path = path;
  options.name = QStringLiteral("bracket.mitcad");
  return options;
}

// Save As's path shown whole with room for ten more characters, the first
// time This computer appears (mitcad#5899): a short path keeps the opening
// size; a long one widens the window once, as needed; a path wider than
// the screen fills the screen's usable width and scrolls; switching places,
// typing and the user's own size are left alone.
void saveAsWidthTests() {
  SaveAsPlacesDialog shortDialog(widthOptions(QDir::rootPath() + QStringLiteral("a/bracket.mitcad")));
  CHECK(shortDialog.size() == QSize(560, 260));
  shortDialog.show();
  CHECK(shortDialog.size() == QSize(560, 260));
  auto* shortPath = shortDialog.findChild<QLineEdit*>(QStringLiteral("saveAsPath"));
  CHECK(shortPath != nullptr);
  if (shortPath == nullptr) {
    return;
  }
  CHECK(showsWithRoom(shortPath));
  const int opening = shortPath->width();
  const QFont font = shortPath->font();
  const QRect area = shortDialog.screen()->availableGeometry();
  shortDialog.hide();

  // A long path that fits the screen: opened on This computer.
  const QString longFile = nestedPathWider(font, opening);
  SaveAsPlacesDialog longDialog(widthOptions(longFile));
  CHECK(longDialog.width() > 560);
  CHECK(longDialog.height() == 260);
  longDialog.show();
  auto* longPath = longDialog.findChild<QLineEdit*>(QStringLiteral("saveAsPath"));
  CHECK(longPath != nullptr);
  if (longPath != nullptr) {
    CHECK(longDialog.frameGeometry().width() < area.width());
    CHECK(longPath->text() == QDir::toNativeSeparators(longFile));
    CHECK(longPath->selectedText() == longPath->text());
    CHECK(showsWithRoom(longPath));
    // As needed: not wider than the path and its room ask for, give or take
    // the clear button.
    CHECK(longPath->width() < QFontMetrics(font).horizontalAdvance(longPath->text()) +
                                  (SaveAsPlacesDialog::kPathRoom + 10) * QFontMetrics(font).averageCharWidth() + 80);
    // Typing and switching places back and forth leave the size alone.
    const QSize fitted = longDialog.size();
    longPath->setText(longPath->text() + QStringLiteral("-with-a-longer-name"));
    longDialog.showPlace(QStringLiteral("projects"));
    longDialog.showPlace(QStringLiteral("computer"));
    CHECK(longDialog.size() == fitted);
    // So does the user's own size.
    longDialog.resize(fitted.width() - 120, fitted.height() + 20);
    longDialog.showPlace(QStringLiteral("projects"));
    longDialog.showPlace(QStringLiteral("computer"));
    CHECK(longDialog.size() == QSize(fitted.width() - 120, fitted.height() + 20));
    // The typed name, a name only and the suffix work as before.
    longPath->setText(QStringLiteral("plate"));
    const std::optional<SaveAsPlacesChoice> named = longDialog.current();
    CHECK(named && named->path == QFileInfo(longFile).absolutePath() + QStringLiteral("/plate.mitcad"));
  }
  longDialog.hide();

  // The same path, opened on A project (a project's design) and switched
  // to This computer while shown: widened then, once.
  SaveAsPlacesOptions projectOptions = widthOptions(longFile);
  projectOptions.place = QStringLiteral("projects");
  SaveAsPlacesDialog switched(projectOptions);
  CHECK(switched.size() == QSize(560, 260));
  switched.show();
  CHECK(switched.size() == QSize(560, 260));
  switched.showPlace(QStringLiteral("computer"));
  CHECK(switched.width() > 560);
  CHECK(switched.height() == 260);
  CHECK(switched.frameGeometry().width() <= area.width());
  CHECK(area.contains(switched.frameGeometry().topLeft()));
  if (auto* path = switched.findChild<QLineEdit*>(QStringLiteral("saveAsPath"))) {
    CHECK(showsWithRoom(path));
    const QSize fitted = switched.size();
    path->setText(path->text() + QStringLiteral("-with-a-longer-name"));
    switched.showPlace(QStringLiteral("projects"));
    switched.showPlace(QStringLiteral("computer"));
    CHECK(switched.size() == fitted);
  } else {
    CHECK(false);
  }
  switched.hide();

  // Larger text: measured in the field's font.
  const QFont normal = QApplication::font();
  QFont large = normal;
  if (normal.pointSizeF() > 0) {
    large.setPointSizeF(normal.pointSizeF() * 1.5);
  } else {
    large.setPixelSize(normal.pixelSize() * 3 / 2);
  }
  QApplication::setFont(large);
  {
    // Just wider than the field of a short path's window at this size, so
    // that the widened window still fits the screen.
    int scaledOpening = 0;
    {
      SaveAsPlacesDialog scaledShort(widthOptions(QDir::rootPath() + QStringLiteral("a/bracket.mitcad")));
      scaledShort.show();
      auto* path = scaledShort.findChild<QLineEdit*>(QStringLiteral("saveAsPath"));
      CHECK(path != nullptr);
      scaledOpening = path != nullptr ? path->width() : opening;
      scaledShort.hide();
    }
    const QString scaledFile = nestedPathWider(large, scaledOpening);
    SaveAsPlacesDialog scaled(widthOptions(scaledFile));
    scaled.show();
    auto* path = scaled.findChild<QLineEdit*>(QStringLiteral("saveAsPath"));
    CHECK(path != nullptr);
    CHECK(scaled.frameGeometry().width() < area.width());
    if (path != nullptr) {
      CHECK(showsWithRoom(path));
    }
    scaled.hide();
  }
  QApplication::setFont(normal);

  // Wider than the screen: the window fills its usable width, the field
  // takes the room, and the whole path stays in it to scroll through.
  const QString hugeFile = nestedPathWider(font, area.width() + 200);
  SaveAsPlacesDialog huge(widthOptions(hugeFile));
  CHECK(huge.width() <= area.width());
  huge.show();
  CHECK(huge.frameGeometry().width() <= area.width());
  CHECK(huge.width() > 560);
  if (auto* path = huge.findChild<QLineEdit*>(QStringLiteral("saveAsPath"))) {
    CHECK(path->width() > opening);
    CHECK(path->text() == QDir::toNativeSeparators(hugeFile));
    CHECK(!showsWhole(path));
    const std::optional<SaveAsPlacesChoice> whole = huge.current();
    CHECK(whole && whole->action == SaveAsPlacesChoice::Action::File);
    CHECK(whole && whole->path == QDir::cleanPath(hugeFile));
  } else {
    CHECK(false);
  }
  huge.hide();
}

void saveAsDialogTests() {
  QTemporaryDir dir;
  const QString base = QDir::cleanPath(dir.path());
  SaveAsPlacesOptions options;
  options.path = base + QStringLiteral("/bracket.mitcad");
  options.name = QStringLiteral("bracket.mitcad");
  SaveAsPlacesDialog dialog(options);
  CHECK(dialog.windowTitle() == QStringLiteral("Save As"));
  CHECK(dialog.places() == keys({"computer", "projects"}));
  CHECK(dialog.place() == QStringLiteral("computer"));
  const std::optional<SaveAsPlacesChoice> proposed = dialog.current();
  CHECK(proposed && proposed->action == SaveAsPlacesChoice::Action::File);
  CHECK(proposed && proposed->path == base + QStringLiteral("/bracket.mitcad"));
  // A name typed: in the proposed file's folder, with the suffix.
  if (auto* path = dialog.findChild<QLineEdit*>(QStringLiteral("saveAsPath"))) {
    path->setText(QStringLiteral("plate"));
    const std::optional<SaveAsPlacesChoice> typed = dialog.current();
    CHECK(typed && typed->path == base + QStringLiteral("/plate.mitcad"));
    path->clear();
    CHECK(!dialog.current().has_value());
  } else {
    CHECK(false);
  }
  dialog.showPlace(QStringLiteral("projects"));
  const std::optional<SaveAsPlacesChoice> project = dialog.current();
  CHECK(project && project->action == SaveAsPlacesChoice::Action::Project);
  // Not listed while MitCad Cloud is off.
  dialog.showPlace(QStringLiteral("cloud"));
  CHECK(dialog.place() == QStringLiteral("computer"));

  SaveAsPlacesOptions cloudOptions = options;
  cloudOptions.cloudOn = true;
  cloudOptions.place = QStringLiteral("projects");
  SaveAsPlacesDialog cloud(cloudOptions);
  CHECK(cloud.places() == keys({"computer", "projects", "cloud"}));
  CHECK(cloud.place() == QStringLiteral("projects"));
  cloud.showPlace(QStringLiteral("cloud"));
  cloud.choose();
  const std::optional<SaveAsPlacesChoice> chosen = cloud.choice();
  CHECK(chosen && chosen->action == SaveAsPlacesChoice::Action::Cloud);
  CHECK(chosen && chosen->place == QStringLiteral("cloud"));
  CHECK(cloud.result() == QDialog::Accepted);

  saveAsWidthTests();
}

// Enter pressed in the field that has the keyboard, as a user (and the UI
// tests) press it: the field ignores it and the dialog gets it.
void pressEnter(QWidget* field) {
  QKeyEvent press(QEvent::KeyPress, Qt::Key_Return, Qt::NoModifier);
  QCoreApplication::sendEvent(field, &press);
  QKeyEvent release(QEvent::KeyRelease, Qt::Key_Return, Qt::NoModifier);
  QCoreApplication::sendEvent(field, &release);
}

// A path typed and Enter in the shown dialogs opens or saves that path
// (mitcad#3058): Open and Save are the dialogs' default buttons once they
// are shown, not Cancel.
void enterTests() {
  QTemporaryDir dir;
  const QString base = QDir::cleanPath(dir.path());

  OpenPlacesOptions openOptions;
  openOptions.folder = base;
  OpenPlacesDialog open(openOptions);
  open.show();
  auto* openPath = open.findChild<QLineEdit*>(QStringLiteral("openPath"));
  auto* openAccept = open.findChild<QPushButton*>(QStringLiteral("openAccept"));
  CHECK(openPath != nullptr && openAccept != nullptr);
  if (openPath != nullptr && openAccept != nullptr) {
    CHECK(openAccept->isDefault());
    openPath->setText(base + QStringLiteral("/plate.mitcad"));
    pressEnter(openPath);
    const std::optional<OpenPlacesChoice> opened = open.choice();
    CHECK(opened && opened->action == OpenPlacesChoice::Action::File);
    CHECK(opened && opened->path == base + QStringLiteral("/plate.mitcad"));
    CHECK(open.result() == QDialog::Accepted);
  }
  open.hide();

  SaveAsPlacesOptions saveOptions;
  saveOptions.path = base + QStringLiteral("/bracket.mitcad");
  saveOptions.name = QStringLiteral("bracket.mitcad");
  SaveAsPlacesDialog save(saveOptions);
  save.show();
  auto* savePath = save.findChild<QLineEdit*>(QStringLiteral("saveAsPath"));
  auto* saveAccept = save.findChild<QPushButton*>(QStringLiteral("saveAsAccept"));
  CHECK(savePath != nullptr && saveAccept != nullptr);
  if (savePath != nullptr && saveAccept != nullptr) {
    CHECK(saveAccept->isDefault());
    savePath->setText(base + QStringLiteral("/sub/block.mitcad"));
    pressEnter(savePath);
    const std::optional<SaveAsPlacesChoice> saved = save.choice();
    CHECK(saved && saved->action == SaveAsPlacesChoice::Action::File);
    CHECK(saved && saved->path == base + QStringLiteral("/sub/block.mitcad"));
    CHECK(save.result() == QDialog::Accepted);
  }
  save.hide();
}

void recentTests() {
  CHECK(recent::kindKey(RecentKind::Design) == QStringLiteral("design"));
  CHECK(recent::kindKey(RecentKind::Local) == QStringLiteral("local"));
  CHECK(recent::kindKey(RecentKind::Git) == QStringLiteral("git"));
  CHECK(recent::kindKey(RecentKind::MitCadCloud) == QStringLiteral("mitcad-cloud"));
  // The icons the Projects panel and the Start page use.
  CHECK(recent::kindIcon(RecentKind::Design) == QStringLiteral("design"));
  CHECK(recent::kindIcon(RecentKind::Local) == QStringLiteral("home"));
  CHECK(recent::kindIcon(RecentKind::Git) == QStringLiteral("remote-open"));
  CHECK(recent::kindIcon(RecentKind::MitCadCloud) == QStringLiteral("cloud"));
  CHECK(recent::kindText(RecentKind::Git) == QStringLiteral("Git project"));
  CHECK(recent::kindText(RecentKind::MitCadCloud) == QStringLiteral("MitCad Cloud project"));

  QTemporaryDir dir;
  const QString base = QDir::cleanPath(dir.path());
  const QString file = base + QStringLiteral("/plate.mitcad");
  const RecentEntry design = recent::designEntry(file, QStringLiteral("plate.mitcad - Shop"));
  CHECK(design.kind == RecentKind::Design);
  CHECK(design.label == QStringLiteral("plate.mitcad - Shop"));
  CHECK(design.tooltip == QStringLiteral("Design: %1").arg(QDir::toNativeSeparators(file)));

  QList<RecentProject> projects;
  for (int i = 0; i < 7; ++i) {
    RecentProject project;
    project.root = base + QStringLiteral("/P%1").arg(i);
    project.name = QStringLiteral("P%1").arg(i);
    project.kind = i == 0 ? RecentKind::Git : (i == 1 ? RecentKind::MitCadCloud : RecentKind::Local);
    projects << project;
    if (i == 0) {
      projects << project; // the same folder again: listed once
    }
  }
  const QList<RecentEntry> list = recent::entries({design}, projects);
  CHECK(list.size() == 1 + recent::kRecentProjectCount);
  CHECK(list.size() > 2 && list.at(0).kind == RecentKind::Design);
  CHECK(list.size() > 2 && list.at(1).kind == RecentKind::Git && list.at(1).label == QStringLiteral("P0"));
  CHECK(list.size() > 2 && list.at(2).kind == RecentKind::MitCadCloud && list.at(2).label == QStringLiteral("P1"));
  CHECK(list.size() > 2 &&
        list.at(1).tooltip == QStringLiteral("Git project: %1").arg(QDir::toNativeSeparators(base + QStringLiteral("/P0"))));
  CHECK(recent::logLine(list) ==
        QStringLiteral("design plate.mitcad - Shop | git P0 | mitcad-cloud P1 | local P2 | local P3 | local P4"));
  CHECK(recent::entries({}, {}).isEmpty());
}

} // namespace

int placeDialogsTests() {
  failures = 0;
  placeTests();
  pathTests();
  projectKindTests();
  openDialogTests();
  saveAsDialogTests();
  enterTests();
  recentTests();
  return failures;
}
MITCAD_UNIT_TEST(placeDialogsTests);
