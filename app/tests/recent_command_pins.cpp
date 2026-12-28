// SPDX-License-Identifier: MIT
// Recent Commands' Pinned and Recent grids (R, mitcad#3803,
// framework/RecentCommandGrid.hpp): the pins pinned, reordered and
// unpinned, saved at once and read back in their order after a restart,
// with an id of no command dropped and no limit on their number; the Recent
// grid as the history without the pinned commands, newest first or Most
// used with the ties in the order of use; the starts counted; the rows a
// grid shows and the popup kept in a small work area.
#include "UnitTests.hpp"
#include "framework/CommandSearchRank.hpp"
#include "framework/RecentCommandGrid.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QDataStream>
#include <QHash>
#include <QIODevice>
#include <QRect>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVariant>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "recent_command_pins.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QString extrude = QStringLiteral("solid.extrude");
const QString fillet = QStringLiteral("solid.fillet");
const QString chamfer = QStringLiteral("solid.chamfer");
const QString shell = QStringLiteral("solid.shell");
const QString measure = QStringLiteral("inspect.measure");

// The commands there are; "solid.old_fillet" an earlier id of Fillet.
QString resolve(const QString& id) {
  if (id == QLatin1String("solid.old_fillet")) {
    return fillet;
  }
  static const QStringList known{extrude, fillet, chamfer, shell, measure};
  return known.contains(id) ? id : QString();
}

void gridTests() {
  using mitcad::search::RecentOrder;
  using mitcad::search::recentGrid;
  const QStringList used{extrude, fillet, chamfer, shell, measure}; // the newest first
  // Pinned commands are left out of Recent; the others keep their order.
  CHECK(recentGrid(used, {fillet, shell}, {}, RecentOrder::Newest) == (QStringList{extrude, chamfer, measure}));
  // Unpinned, a command still among the last 20 is back in its place.
  CHECK(recentGrid(used, {shell}, {}, RecentOrder::Newest) == (QStringList{extrude, fillet, chamfer, measure}));
  // A pin that is no recent command changes nothing; nothing pinned is the
  // history as it is.
  CHECK(recentGrid(used, {QStringLiteral("sketch.line")}, {}, RecentOrder::Newest) == used);
  // Twenty recent commands, none pinned: all twenty.
  QStringList twenty;
  for (int i = 0; i < 20; ++i) {
    twenty.append(QStringLiteral("command.%1").arg(i));
  }
  CHECK(recentGrid(twenty, {}, {}, RecentOrder::Newest).size() == 20);
  CHECK(recentGrid(twenty, {QStringLiteral("command.3")}, {}, RecentOrder::Newest).size() == 19);
  // Most used: the larger count first; equal counts (and none, which is 0)
  // in the order of use, so the same each time.
  const QHash<QString, int> counts{{chamfer, 5}, {extrude, 2}, {measure, 2}, {shell, 7}};
  CHECK(recentGrid(used, {}, counts, RecentOrder::MostUsed) == (QStringList{shell, chamfer, extrude, measure, fillet}));
  CHECK(recentGrid(used, {shell}, counts, RecentOrder::MostUsed) == (QStringList{chamfer, extrude, measure, fillet}));
  // Without counts (nothing counted yet) Most used is the newest first.
  CHECK(recentGrid(used, {}, {}, RecentOrder::MostUsed) == used);
  // The newest first does not read the counts.
  CHECK(recentGrid(used, {}, counts, RecentOrder::Newest) == used);
}

void rowTests() {
  using mitcad::search::gridRows;
  using mitcad::search::gridRowsShown;
  using mitcad::search::placeInArea;
  CHECK(mitcad::search::kGridColumns == 5);
  // No icons: no rows (the section is left out); up to five one row; more
  // two rows shown, the rest scrolled to.
  CHECK(gridRows(0) == 0 && gridRowsShown(0) == 0);
  CHECK(gridRows(1) == 1 && gridRowsShown(1) == 1);
  CHECK(gridRows(5) == 1 && gridRowsShown(5) == 1);
  CHECK(gridRows(6) == 2 && gridRowsShown(6) == 2);
  CHECK(gridRows(10) == 2 && gridRowsShown(10) == 2);
  CHECK(gridRows(11) == 3 && gridRowsShown(11) == 2);
  CHECK(gridRows(20) == 4 && gridRowsShown(20) == 2);
  // The popup in a small work area: moved into it, no taller than it.
  const QRect area(0, 30, 800, 570);
  CHECK(placeInArea(QRect(100, 100, 520, 300), area) == QRect(100, 100, 520, 300));
  CHECK(placeInArea(QRect(500, 400, 520, 300), area) == QRect(280, 300, 520, 300));
  CHECK(placeInArea(QRect(100, 0, 520, 700), area) == QRect(100, 30, 520, 570));
  CHECK(placeInArea(QRect(-50, 10, 520, 300), area) == QRect(0, 30, 520, 300));
  CHECK(placeInArea(QRect(0, 0, 900, 200), area) == QRect(0, 30, 800, 200));
  // An icon's tooltip: the name and the search's place line; grayed, why.
  using mitcad::search::iconToolTip;
  const QString place = QStringLiteral("Solid › Create");
  CHECK(iconToolTip(QStringLiteral("Extrude"), place) == QStringLiteral("Extrude (Solid › Create)"));
  CHECK(iconToolTip(QStringLiteral("Extrude"), place, QStringLiteral("Cannot run now: finish the sketch first")) ==
        QStringLiteral("Extrude (Solid › Create)\nCannot run now: finish the sketch first"));
  CHECK(iconToolTip(QStringLiteral("Extrude"), QString()) == QStringLiteral("Extrude"));
}

int writes = 0; // of the settings file, by countedWrite

bool countedRead(QIODevice& device, QSettings::SettingsMap& map) {
  QDataStream stream(&device);
  stream >> map;
  return stream.status() == QDataStream::Ok;
}

bool countedWrite(QIODevice& device, const QSettings::SettingsMap& map) {
  ++writes;
  QDataStream stream(&device);
  stream << map;
  return stream.status() == QDataStream::Ok;
}

// A command's start writes the settings file once, whatever it records
// (mitcad#7590): each write waits for the disk before the command opens.
void startWritesOnce(const QString& folder) {
  namespace search = mitcad::search;
  const QSettings::Format before = QSettings::defaultFormat();
  const QSettings::Format counted =
      QSettings::registerFormat(QStringLiteral("counted"), countedRead, countedWrite);
  CHECK(counted != QSettings::InvalidFormat);
  QSettings::setPath(counted, QSettings::UserScope, folder);
  QSettings::setDefaultFormat(counted);
  writes = 0;
  search::rememberStart(extrude, false);
  CHECK(writes == 1);
  CHECK(search::recentCommands() == QStringList{extrude});
  CHECK(search::recentCommandList() == QStringList{extrude});
  CHECK(search::recentCommandCounts().value(extrude) == 1);
  CHECK(search::recentSketchCommandList().isEmpty() && search::recentSketchCommandCounts().isEmpty());
  // In a sketch its own list and count, the model's as they were.
  const QString line = QStringLiteral("sketch.line");
  search::rememberStart(line, true);
  CHECK(writes == 2);
  CHECK(search::recentCommands() == (QStringList{line, extrude}));
  CHECK(search::recentSketchCommandList() == QStringList{line});
  CHECK(search::recentSketchCommandCounts().value(line) == 1);
  CHECK(search::recentCommandList() == QStringList{extrude} && search::recentCommandCounts().size() == 1);
  // The search itself is no command to find again.
  search::rememberStart(QStringLiteral("tools.search"), false);
  CHECK(writes == 2);
  QSettings::setDefaultFormat(before);
}

void settingsTests() {
  using mitcad::RecentCommandPins;
  using mitcad::search::RecentOrder;
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadRecentCommandPinsTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadRecentCommandPinsTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  {
    QSettings settings;
    settings.clear();
    settings.sync();
  }
  {
    // Nothing pinned at first; pinned at the end, each once.
    RecentCommandPins pins = RecentCommandPins::load(resolve);
    CHECK(pins.pins().isEmpty());
    CHECK(pins.pin(chamfer));
    CHECK(pins.pin(extrude));
    CHECK(pins.pin(measure));
    CHECK(!pins.pin(extrude));
    CHECK(!pins.pin(QString()));
    CHECK(pins.isPinned(extrude) && !pins.isPinned(fillet));
    CHECK(pins.pins() == (QStringList{chamfer, extrude, measure}));
    CHECK(QSettings().value(RecentCommandPins::settingsKey()).toString() ==
          QStringLiteral("solid.chamfer,solid.extrude,inspect.measure"));
    // Reordered (a drag, Ctrl and an arrow): saved at once.
    CHECK(pins.move(measure, 0));
    CHECK(!pins.move(measure, 0));
    CHECK(pins.move(chamfer, 99)); // clamped to the end
    CHECK(!pins.move(fillet, 1));
    CHECK(pins.pins() == (QStringList{measure, extrude, chamfer}));
    // A restart reads them back in that order.
    CHECK(RecentCommandPins::load(resolve).pins() == (QStringList{measure, extrude, chamfer}));
    // Unpinned.
    CHECK(pins.unpin(extrude));
    CHECK(!pins.unpin(extrude));
    CHECK(RecentCommandPins::load(resolve).pins() == (QStringList{measure, chamfer}));
    CHECK(pins.unpin(measure) && pins.unpin(chamfer));
    CHECK(!QSettings().contains(RecentCommandPins::settingsKey()));
  }
  {
    // No limit: more than two rows of pins are all kept.
    RecentCommandPins pins = RecentCommandPins::load(nullptr);
    for (int i = 0; i < 30; ++i) {
      CHECK(pins.pin(QStringLiteral("command.%1").arg(i)));
    }
    CHECK(RecentCommandPins::load(nullptr).pins().size() == 30);
    for (int i = 0; i < 30; ++i) {
      pins.unpin(QStringLiteral("command.%1").arg(i));
    }
  }
  {
    // An id of a command that is no more is dropped and the settings written
    // again; an earlier id becomes its command's; a repeated id is kept once.
    QSettings().setValue(RecentCommandPins::settingsKey(),
                         QStringLiteral("solid.gone,solid.old_fillet,solid.extrude,solid.fillet"));
    CHECK(RecentCommandPins::load(resolve).pins() == (QStringList{fillet, extrude}));
    CHECK(QSettings().value(RecentCommandPins::settingsKey()).toString() == QStringLiteral("solid.fillet,solid.extrude"));
    // A list as a platform store gives it.
    QSettings().setValue(RecentCommandPins::settingsKey(), QStringList{shell, chamfer});
    CHECK(RecentCommandPins::load(resolve).pins() == (QStringList{shell, chamfer}));
  }
  {
    // The order: the newest first by default; Most used kept.
    CHECK(mitcad::search::recentCommandOrder() == RecentOrder::Newest);
    mitcad::search::setRecentCommandOrder(RecentOrder::MostUsed);
    CHECK(mitcad::search::recentCommandOrder() == RecentOrder::MostUsed);
    CHECK(QSettings().value(mitcad::search::recentCommandOrderKey()).toString() == QStringLiteral("mostUsed"));
    mitcad::search::setRecentCommandOrder(RecentOrder::Newest);
    CHECK(mitcad::search::recentCommandOrder() == RecentOrder::Newest);
    CHECK(!QSettings().contains(mitcad::search::recentCommandOrderKey()));
    // The starts counted, apart from the history and the search's list.
    QSettings settings;
    CHECK(mitcad::search::recentCommandCounts().isEmpty());
    mitcad::search::countRecentStart(extrude, settings);
    mitcad::search::countRecentStart(fillet, settings);
    mitcad::search::countRecentStart(extrude, settings);
    mitcad::search::countRecentStart(QString(), settings);
    const QHash<QString, int> counts = mitcad::search::recentCommandCounts();
    CHECK(counts.size() == 2);
    CHECK(counts.value(extrude) == 2 && counts.value(fillet) == 1);
    // The sketch's starts counted apart (mitcad#4127).
    CHECK(mitcad::search::recentSketchCommandCounts().isEmpty());
    mitcad::search::countRecentSketchStart(QStringLiteral("sketch.rectangle"), settings);
    mitcad::search::countRecentSketchStart(QStringLiteral("sketch.rectangle"), settings);
    mitcad::search::countRecentSketchStart(extrude, settings);
    const QHash<QString, int> sketchCounts = mitcad::search::recentSketchCommandCounts();
    CHECK(sketchCounts.size() == 2);
    CHECK(sketchCounts.value(QStringLiteral("sketch.rectangle")) == 2 && sketchCounts.value(extrude) == 1);
    CHECK(mitcad::search::recentCommandCounts() == counts);
    CHECK(!QSettings().contains(QStringLiteral("recentCommands")));
    CHECK(!QSettings().contains(QStringLiteral("commands/recent")));
  }
  startWritesOnce(directory.path());
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
}

} // namespace

int recentCommandPinsTests() {
  gridTests();
  rowTests();
  settingsTests();
  return failures;
}
MITCAD_UNIT_TEST(recentCommandPinsTests);
