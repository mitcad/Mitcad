// SPDX-License-Identifier: MIT
// The Start page's Resources (mitcad#5576): each row carries its command's
// own name and icon as the definition gives them (the Help menu's Keyboard
// and Mouse Overview, not a name of the page's own), in the page's order,
// Tutorials only where the window shows them, no row for a command the
// window does not have, and each row's dim line the page's. The quick
// actions' tiles carry their commands' icons (mitcad#5860) and names, New
// Design the page's own (mitcad#5913).
#include "UnitTests.hpp"
#include "files/StartResources.hpp"

#include <cstdio>

#include <QHash>
#include <QString>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "start_resources.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// The definitions the window registers for Resources' commands (their names
// and icons as MainWindow, MainWindowLibraries, MainWindowGuide and
// ViewController give them).
QHash<QString, StartCommandLook> windowCommands() {
  return {
      {QStringLiteral("insert.library_component"), {QStringLiteral("Insert from Library"), QStringLiteral("insert-library")}},
      {QStringLiteral("help.user_guide"), {QStringLiteral("User Guide"), QStringLiteral("user-guide")}},
      {QStringLiteral("help.tutorials"), {QStringLiteral("Tutorials…"), QStringLiteral("tutorial")}},
      {QStringLiteral("help.shortcuts"), {QStringLiteral("Keyboard and Mouse Overview"), QStringLiteral("keyboard")}},
      {QStringLiteral("help.connect_assistant"),
       {QStringLiteral("Connect AI Assistant…"), QStringLiteral("assistant-other")}},
      // The quick actions' commands (MainWindowProjectsPanel, FileCommands,
      // MainWindowProjects, MainWindowFiles).
      {QStringLiteral("file.new_design"), {QStringLiteral("Quick New"), QStringLiteral("add")}},
      {QStringLiteral("file.open"), {QStringLiteral("Open…"), QStringLiteral("open")}},
      {QStringLiteral("file.open_project"), {QStringLiteral("Open Project…"), QStringLiteral("folder")}},
      {QStringLiteral("file.new_project"), {QStringLiteral("New Project…"), QStringLiteral("new-project")}},
      {QStringLiteral("file.import"), {QStringLiteral("Import…"), QStringLiteral("import")}},
  };
}

void namesTests() {
  const QHash<QString, StartCommandLook> commands = windowCommands();
  const auto look = [&commands](const QString& id) { return commands.value(id); };
  const QVector<StartResource> rows = startResources(look, true);
  QVector<QString> ids;
  for (const StartResource& row : rows) {
    ids << row.id;
    // The row is its command: the same name and icon as its definition.
    const StartCommandLook def = commands.value(row.id);
    if (row.name != def.name || row.icon != def.icon) {
      std::fprintf(stderr, "%s: shown as '%s' (%s), its command is '%s' (%s)\n", qPrintable(row.id),
                   qPrintable(row.name), qPrintable(row.icon), qPrintable(def.name), qPrintable(def.icon));
      CHECK(false);
    }
    CHECK(!row.line.isEmpty());
    CHECK(row.line != row.name);
  }
  CHECK((ids == QVector<QString>{QStringLiteral("insert.library_component"), QStringLiteral("help.user_guide"),
                                 QStringLiteral("help.tutorials"), QStringLiteral("help.shortcuts"),
                                 QStringLiteral("help.connect_assistant")}));
  CHECK(ids == startResourceIds(true));
  // The reported row: the Help menu's name and icon.
  CHECK(rows.size() == 5);
  if (rows.size() == 5) {
    CHECK(rows.at(3).id == QStringLiteral("help.shortcuts"));
    CHECK(rows.at(3).name == QStringLiteral("Keyboard and Mouse Overview"));
    CHECK(rows.at(3).icon == QStringLiteral("keyboard"));
    CHECK(rows.at(3).line == QStringLiteral("Every key and the mouse"));
  }
  // A renamed command renames its row.
  QHash<QString, StartCommandLook> renamed = commands;
  renamed[QStringLiteral("help.shortcuts")] = {QStringLiteral("Keys and Mouse"), QStringLiteral("keyboard")};
  const QVector<StartResource> after =
      startResources([&renamed](const QString& id) { return renamed.value(id); }, true);
  CHECK(after.size() == 5 && after.at(3).name == QStringLiteral("Keys and Mouse"));
}

void rowsTests() {
  const QHash<QString, StartCommandLook> commands = windowCommands();
  const auto look = [&commands](const QString& id) { return commands.value(id); };
  // No tutorials on the page: no Tutorials row.
  const QVector<StartResource> without = startResources(look, false);
  CHECK(without.size() == 4);
  for (const StartResource& row : without) {
    CHECK(row.id != QStringLiteral("help.tutorials"));
  }
  CHECK(!startResourceIds(false).contains(QStringLiteral("help.tutorials")));
  // A command the window does not have: no row, the others stay.
  QHash<QString, StartCommandLook> fewer = commands;
  fewer.remove(QStringLiteral("help.connect_assistant"));
  const QVector<StartResource> rows = startResources([&fewer](const QString& id) { return fewer.value(id); }, true);
  CHECK(rows.size() == 4);
  for (const StartResource& row : rows) {
    CHECK(row.id != QStringLiteral("help.connect_assistant"));
  }
  // No definitions to read: no rows.
  CHECK(startResources({}, true).isEmpty());
}

// The quick actions' tiles (mitcad#5860): each drawn by its command's icon,
// Open Project… by its own command's folder, never New Project…'s folder
// with the plus (an add mark on a command that opens); New Design by the
// design's page with the plus it makes.
void actionIconTests() {
  const QHash<QString, StartCommandLook> commands = windowCommands();
  const auto look = [&commands](const QString& id) { return commands.value(id); };
  CHECK(startActionIcon(QStringLiteral("file.new_design"), look) == QStringLiteral("new-design"));
  CHECK(startActionIcon(QStringLiteral("file.open"), look) == QStringLiteral("open"));
  CHECK(startActionIcon(QStringLiteral("file.import"), look) == QStringLiteral("import"));
  // The reviewed tile: its command's icon, not New Project…'s.
  const QString openProject = startActionIcon(QStringLiteral("file.open_project"), look);
  CHECK(openProject == commands.value(QStringLiteral("file.open_project")).icon);
  CHECK(openProject == QStringLiteral("folder"));
  CHECK(openProject != commands.value(QStringLiteral("file.new_project")).icon);
  // A command given another icon redraws its tile.
  QHash<QString, StartCommandLook> redrawn = commands;
  redrawn[QStringLiteral("file.open_project")] = {QStringLiteral("Open Project…"), QStringLiteral("project")};
  CHECK(startActionIcon(QStringLiteral("file.open_project"),
                        [&redrawn](const QString& id) { return redrawn.value(id); }) == QStringLiteral("project"));
  // A command the window does not have, or no definitions to read: no icon.
  QHash<QString, StartCommandLook> fewer = commands;
  fewer.remove(QStringLiteral("file.import"));
  CHECK(startActionIcon(QStringLiteral("file.import"), [&fewer](const QString& id) { return fewer.value(id); })
            .isEmpty());
  CHECK(startActionIcon(QStringLiteral("file.open"), {}).isEmpty());
}

// The quick actions' names (mitcad#5913): Open and Import read as their
// commands do in the menus (Open…, Import…), not as names of the page's own
// (Open Design…, Import File…); Open Project… as its command; New Design
// keeps the page's name, never its command's (Quick New).
void actionNameTests() {
  const QHash<QString, StartCommandLook> commands = windowCommands();
  const auto look = [&commands](const QString& id) { return commands.value(id); };
  // The reported tiles.
  CHECK(startActionName(QStringLiteral("file.open"), look) == QStringLiteral("Open…"));
  CHECK(startActionName(QStringLiteral("file.import"), look) == QStringLiteral("Import…"));
  CHECK(startActionName(QStringLiteral("file.open"), look) != QStringLiteral("Open Design…"));
  CHECK(startActionName(QStringLiteral("file.import"), look) != QStringLiteral("Import File…"));
  for (const char* id : {"file.open", "file.open_project", "file.import"}) {
    const QString command = QString::fromLatin1(id);
    CHECK(startActionName(command, look) == commands.value(command).name);
  }
  // New Design: the page's own name.
  CHECK(startActionName(QStringLiteral("file.new_design"), look) == QStringLiteral("New Design"));
  CHECK(startActionName(QStringLiteral("file.new_design"), look) !=
        commands.value(QStringLiteral("file.new_design")).name);
  // A renamed command renames its tile.
  QHash<QString, StartCommandLook> renamed = commands;
  renamed[QStringLiteral("file.import")] = {QStringLiteral("Import File…"), QStringLiteral("import")};
  CHECK(startActionName(QStringLiteral("file.import"), [&renamed](const QString& id) { return renamed.value(id); }) ==
        QStringLiteral("Import File…"));
  // A command the window does not have, or no definitions to read: no name.
  QHash<QString, StartCommandLook> fewer = commands;
  fewer.remove(QStringLiteral("file.open"));
  CHECK(startActionName(QStringLiteral("file.open"), [&fewer](const QString& id) { return fewer.value(id); })
            .isEmpty());
  CHECK(startActionName(QStringLiteral("file.import"), {}).isEmpty());
}

} // namespace

int startResourcesTests() {
  failures = 0;
  namesTests();
  rowsTests();
  actionIconTests();
  actionNameTests();
  return failures;
}
MITCAD_UNIT_TEST(startResourcesTests);
