// SPDX-License-Identifier: MIT
// The commands pinned to the toolbar (mitcad#1001): pin, reorder and unpin
// update the preference (the command layout's user layer, mitcad#1951) at
// once, per tab; the pins are
// read back as saved; an unknown command id in the preference is dropped
// with a log line, an alias becomes its command and a repeated id is kept
// once, and the layer is saved again without them. Each pin is in its
// own group (mitcad#1084): a Modify command pinned on the Solid tab is one
// of the MODIFY group's pins, not CREATE's; a group's pins reorder among
// themselves; an old per-tab pin list is read into the groups, a command
// kept under another tab than its own going to its own; unpinned, it is
// gone from its group. A command in several groups has a pin per group
// (mitcad#2996, GitHub #1004): Also Show in Group copies the pin to the
// new group whether that comes before or after the old one, Move to Group
// moves it, Remove from This Group takes it away, each pin is pinned,
// unpinned and dragged on its own, and the pins read back as kept.
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"
#include "framework/ToolbarPins.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QMetaType>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVariant>
#include <QtLogging>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "toolbar_pins.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QString kSolid = QStringLiteral("SOLID");
const QString kBuild = QStringLiteral("BUILD");
const QString kMake = QStringLiteral("MAKE");
const QString kCreate = QStringLiteral("CREATE");
const QString kModify = QStringLiteral("MODIFY");
const QString kSweep = QStringLiteral("solid.sweep");
const QString kLoft = QStringLiteral("solid.loft");
const QString kExtrude = QStringLiteral("solid.extrude");
const QString kDraft = QStringLiteral("solid.draft");
const QString kShell = QStringLiteral("solid.shell");
// A command of the BUILD tab.
const QString kProfile = QStringLiteral("build.profile");
// A command whose group is on another tab than the one it was kept under
// (as commands that moved to MAKE, mitcad#1049).
const QString kMaterial = QStringLiteral("make.material");

// The commands that exist, with their tab and group: the ones above, a
// BUILD command and an old id of Loft's.
mitcad::ToolbarPins::Command resolve(const QString& id) {
  using Command = mitcad::ToolbarPins::Command;
  if (id == kSweep || id == kLoft || id == kExtrude) {
    return Command{id, kSolid, kCreate, {}};
  }
  if (id == kDraft || id == kShell) {
    return Command{id, kSolid, kModify, {}};
  }
  if (id == kMaterial) {
    return Command{id, kMake, QStringLiteral("MATERIALS"), {}};
  }
  if (id == kProfile) {
    return Command{id, kBuild, QStringLiteral("PROFILE"), {}};
  }
  if (id == QStringLiteral("solid.old_loft")) {
    return Command{kLoft, kSolid, kCreate, {}};
  }
  return {};
}

// The user layer the pins are kept in (mitcad#1951), made once the
// settings are the test's.
mitcad::CommandLayoutStore* store = nullptr;

// The saved pins of a tab, as text ("" none).
QString saved(const QString& tab) { return store->pins(tab).join(QLatin1Char(',')); }

bool hasKey(const QString& tab) { return store->pinTabs().contains(tab); }

// An earlier version's setting of a tab's pins; read into the layer when
// the layout is read again (the start).
QString oldKey(const QString& tab) { return QStringLiteral("toolbarPins/") + tab; }

// No pins left.
void clearPins() { store->setUserLayer(mitcad::LayoutUserLayer()); }

// The log lines while the pins are read (the dropped ids).
QStringList logged;
void collect(QtMsgType, const QMessageLogContext&, const QString& message) { logged.append(message); }

void pinReorderUnpinTests() {
  using namespace mitcad;
  ToolbarPins pins = ToolbarPins::load(resolve, store);
  CHECK(pins.pins(kSolid).isEmpty());
  CHECK(pins.tabs().isEmpty());

  // Pin: at the end, saved at once; once only.
  CHECK(pins.pin(kSolid, kSweep));
  CHECK(saved(kSolid) == kSweep);
  CHECK(pins.pin(kSolid, kLoft));
  CHECK(pins.pin(kSolid, kExtrude));
  CHECK(!pins.pin(kSolid, kLoft));
  CHECK(!pins.pin(kSolid, QString()));
  CHECK(pins.pins(kSolid) == (QStringList{kSweep, kLoft, kExtrude}));
  CHECK(saved(kSolid) == QStringLiteral("solid.sweep,solid.loft,solid.extrude"));
  CHECK(pins.isPinned(kSolid, kLoft));
  // Per tab: a BUILD command pinned on BUILD, not on SOLID's list or key.
  CHECK(pins.pin(kBuild, kProfile));
  CHECK(pins.isPinned(kBuild, kProfile));
  CHECK(!pins.isPinned(kBuild, kLoft));
  CHECK(saved(kBuild) == kProfile);
  CHECK(pins.tabs() == (QStringList{kBuild, kSolid}));

  // Reorder (a drag): Extrude first, then Loft last; clamped to the list;
  // nothing to do at its own place or for a command not pinned.
  CHECK(pins.move(kSolid, kExtrude, 0));
  CHECK(pins.pins(kSolid) == (QStringList{kExtrude, kSweep, kLoft}));
  CHECK(saved(kSolid) == QStringLiteral("solid.extrude,solid.sweep,solid.loft"));
  CHECK(!pins.move(kSolid, kLoft, 99));
  CHECK(pins.move(kSolid, kExtrude, 99));
  CHECK(pins.pins(kSolid) == (QStringList{kSweep, kLoft, kExtrude}));
  CHECK(pins.move(kSolid, kExtrude, -3));
  CHECK(pins.pins(kSolid) == (QStringList{kExtrude, kSweep, kLoft}));
  CHECK(!pins.move(kSolid, QStringLiteral("solid.revolve"), 0));
  CHECK(!pins.move(QStringLiteral("SKETCH"), kSweep, 0));
  CHECK(saved(kSolid) == QStringLiteral("solid.extrude,solid.sweep,solid.loft"));

  // Kept across sessions: read back as saved.
  const ToolbarPins again = ToolbarPins::load(resolve, store);
  CHECK(again.pins(kSolid) == (QStringList{kExtrude, kSweep, kLoft}));
  CHECK(again.pins(kBuild) == QStringList{kProfile});

  // Unpin: removed and saved; the last one takes the tab's key away.
  CHECK(pins.unpin(kSolid, kSweep));
  CHECK(!pins.unpin(kSolid, kSweep));
  CHECK(pins.pins(kSolid) == (QStringList{kExtrude, kLoft}));
  CHECK(saved(kSolid) == QStringLiteral("solid.extrude,solid.loft"));
  CHECK(pins.unpin(kSolid, kExtrude));
  CHECK(pins.unpin(kSolid, kLoft));
  CHECK(pins.pins(kSolid).isEmpty());
  CHECK(!hasKey(kSolid));
  CHECK(pins.tabs() == QStringList{kBuild});
  CHECK(pins.unpin(kBuild, kProfile));
  CHECK(!hasKey(kBuild));
  CHECK(ToolbarPins::load(resolve, store).tabs().isEmpty());
}

void unknownCommandTests() {
  using namespace mitcad;
  // A command that no longer exists, an alias, a repeated id and spaces.
  QSettings().setValue(oldKey(kSolid),
                       QStringLiteral("solid.sweep, solid.gone,solid.old_loft,solid.sweep"));
  // A list, as an INI file's unquoted "a,b" is read; only unknown ids.
  QStringList build;
  build.append(QStringLiteral("build.profile"));
  build.append(QStringLiteral("build.gone"));
  QSettings().setValue(oldKey(kBuild), build);
  QSettings().setValue(oldKey(QStringLiteral("SKETCH")), QStringLiteral("sketch.gone"));
  store->reload();

  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(collect);
  const ToolbarPins pins = ToolbarPins::load(resolve, store);
  qInstallMessageHandler(previous);

  CHECK(pins.pins(kSolid) == (QStringList{kSweep, kLoft}));
  CHECK(pins.pins(kBuild) == QStringList{QStringLiteral("build.profile")});
  CHECK(pins.pins(QStringLiteral("SKETCH")).isEmpty());
  // Dropped with a log line each, and the settings without them.
  CHECK(logged.contains(QStringLiteral("Toolbar pins: dropped solid.gone from SOLID: no such command")));
  CHECK(logged.contains(QStringLiteral("Toolbar pins: dropped build.gone from BUILD: no such command")));
  CHECK(logged.contains(QStringLiteral("Toolbar pins: dropped sketch.gone from SKETCH: no such command")));
  CHECK(saved(kSolid) == QStringLiteral("solid.sweep,solid.loft"));
  CHECK(saved(kBuild) == QStringLiteral("build.profile"));
  CHECK(!hasKey(QStringLiteral("SKETCH")));
  // Read again: nothing more to drop.
  logged.clear();
  const QtMessageHandler before = qInstallMessageHandler(collect);
  const ToolbarPins again = ToolbarPins::load(resolve, store);
  qInstallMessageHandler(before);
  CHECK(logged.isEmpty());
  CHECK(again.pins(kSolid) == (QStringList{kSweep, kLoft}));
  clearPins();
}

void groupTests() {
  using namespace mitcad;
  ToolbarPins pins = ToolbarPins::load(resolve, store);
  // A Modify command pinned on the Solid tab: one of MODIFY's pins, the
  // button the Ribbon adds after the group's own; none in CREATE.
  CHECK(pins.pin(kSolid, kDraft));
  CHECK(pins.pins(kSolid, kModify) == QStringList{kDraft});
  CHECK(pins.pins(kSolid, kCreate).isEmpty());
  CHECK(saved(kSolid) == kDraft);
  // More in both groups: each group's in the tab's order.
  CHECK(pins.pin(kSolid, kSweep));
  CHECK(pins.pin(kSolid, kShell));
  CHECK(pins.pin(kSolid, kLoft));
  CHECK(pins.pins(kSolid) == (QStringList{kDraft, kSweep, kShell, kLoft}));
  CHECK(pins.pins(kSolid, kCreate) == (QStringList{kSweep, kLoft}));
  CHECK(pins.pins(kSolid, kModify) == (QStringList{kDraft, kShell}));
  // A group of another tab has none of them.
  CHECK(pins.pins(kBuild, kModify).isEmpty());

  // A drag among the group's pinned buttons: Loft first in CREATE, the
  // MODIFY pins where they were; then last again (clamped); nothing to do
  // at its own place, for a command not pinned or alone in its group.
  CHECK(pins.moveInGroup(kSolid, kLoft, 0));
  CHECK(pins.pins(kSolid, kCreate) == (QStringList{kLoft, kSweep}));
  CHECK(pins.pins(kSolid, kModify) == (QStringList{kDraft, kShell}));
  CHECK(saved(kSolid) == QStringLiteral("solid.draft,solid.loft,solid.sweep,solid.shell"));
  CHECK(pins.moveInGroup(kSolid, kLoft, 9));
  CHECK(pins.pins(kSolid, kCreate) == (QStringList{kSweep, kLoft}));
  CHECK(!pins.moveInGroup(kSolid, kLoft, 1));
  CHECK(!pins.moveInGroup(kSolid, kExtrude, 0));
  CHECK(pins.unpin(kSolid, kShell));
  CHECK(!pins.moveInGroup(kSolid, kDraft, 0));

  // Unpinned: gone from its group, the other group as it was.
  CHECK(pins.unpin(kSolid, kDraft));
  CHECK(pins.pins(kSolid, kModify).isEmpty());
  CHECK(pins.pins(kSolid, kCreate) == (QStringList{kSweep, kLoft}));
  CHECK(saved(kSolid) == QStringLiteral("solid.sweep,solid.loft"));
  CHECK(pins.unpin(kSolid, kSweep));
  CHECK(pins.unpin(kSolid, kLoft));
  CHECK(!hasKey(kSolid));

  // Without the commands' places (not loaded) no group has pins.
  ToolbarPins unplaced;
  CHECK(unplaced.pin(kSolid, kDraft));
  CHECK(unplaced.pins(kSolid, kModify).isEmpty());
  CHECK(unplaced.unpin(kSolid, kDraft));
  clearPins();
}

void oldPinsTests() {
  using namespace mitcad;
  // A per-tab list of an earlier version (the Pinned group's, mitcad#1001):
  // CREATE's, MODIFY's and a command whose group is on the Make tab now.
  QSettings().setValue(oldKey(kSolid),
                       QStringLiteral("solid.sweep,solid.draft,make.material,solid.loft"));
  store->reload();

  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(collect);
  ToolbarPins pins = ToolbarPins::load(resolve, store);
  qInstallMessageHandler(previous);

  // Each in its command's group.
  CHECK(pins.pins(kSolid, kCreate) == (QStringList{kSweep, kLoft}));
  CHECK(pins.pins(kSolid, kModify) == QStringList{kDraft});
  CHECK(pins.pins(kSolid) == (QStringList{kSweep, kDraft, kLoft}));
  CHECK(pins.pins(kMake, QStringLiteral("MATERIALS")) == QStringList{kMaterial});
  CHECK(pins.isPinned(kMake, kMaterial));
  CHECK(!pins.isPinned(kSolid, kMaterial));
  CHECK(logged.contains(QStringLiteral("Toolbar pins: moved make.material from SOLID to MAKE")));
  CHECK(saved(kSolid) == QStringLiteral("solid.sweep,solid.draft,solid.loft"));
  CHECK(saved(kMake) == kMaterial);

  // Read again: nothing more to move.
  logged.clear();
  const QtMessageHandler before = qInstallMessageHandler(collect);
  const ToolbarPins again = ToolbarPins::load(resolve, store);
  qInstallMessageHandler(before);
  CHECK(logged.isEmpty());
  CHECK(again.pins(kSolid, kModify) == QStringList{kDraft});
  CHECK(again.pins(kMake) == QStringList{kMaterial});

  // A moved command its own tab has already is kept there once; one moved
  // to a tab whose own pins were all dropped is that tab's pin; the tab it
  // was kept under loses its key.
  QSettings().setValue(oldKey(kSolid), QStringLiteral("make.material,build.profile"));
  QSettings().setValue(oldKey(kMake), QStringLiteral("make.material"));
  QSettings().setValue(oldKey(kBuild), QStringLiteral("build.gone"));
  clearPins();
  store->reload();
  logged.clear();
  const QtMessageHandler third = qInstallMessageHandler(collect);
  const ToolbarPins moved = ToolbarPins::load(resolve, store);
  qInstallMessageHandler(third);
  CHECK(moved.pins(kMake) == QStringList{kMaterial});
  CHECK(moved.pins(kBuild) == QStringList{QStringLiteral("build.profile")});
  CHECK(moved.pins(kSolid).isEmpty());
  CHECK(!hasKey(kSolid));
  CHECK(saved(kBuild) == QStringLiteral("build.profile"));
  CHECK(logged.contains(QStringLiteral("Toolbar pins: moved build.profile from SOLID to BUILD")));

  // Unpinned: gone from its group and the settings.
  CHECK(pins.unpin(kSolid, kDraft));
  CHECK(pins.pins(kSolid, kModify).isEmpty());
  clearPins();
}

// A Sketch tab whose groups are CREATE, MODIFY, CONSTRAINTS and INSERT, in
// that order (mitcad#2996): Centerline and Trim are in the groups listed
// here, in the tab's order; the first is the command's home.
const QString kSketch = QStringLiteral("SKETCH");
const QString kConstraints = QStringLiteral("CONSTRAINTS");
const QString kInsert = QStringLiteral("INSERT");
const QString kCenterline = QStringLiteral("sketch.centerline");
const QString kTrim = QStringLiteral("sketch.trim");
QStringList centerlinePlaces;
QStringList trimPlaces;

QString sketchPlace(const QString& group) { return kSketch + QLatin1Char('/') + group; }

mitcad::ToolbarPins::Command placed(const QString& id) {
  using Command = mitcad::ToolbarPins::Command;
  const QStringList* places = id == kCenterline ? &centerlinePlaces : id == kTrim ? &trimPlaces : nullptr;
  if (places == nullptr || places->isEmpty()) {
    return {};
  }
  return Command{id, kSketch, places->first().section(QLatin1Char('/'), 1, 1), *places};
}

// The layer with `layer`'s pins set, as the Ribbon sets it after a change
// of the layout, and the pins read again over the groups now listed.
mitcad::ToolbarPins setAndLoad(const mitcad::LayoutUserLayer& layer) {
  store->setUserLayer(layer);
  return mitcad::ToolbarPins::load(placed, store);
}

void placementTests() {
  using namespace mitcad;
  clearPins();
  // Centerline pinned in Modify, its one group: kept as its id alone.
  centerlinePlaces = QStringList{sketchPlace(kModify)};
  trimPlaces = QStringList{sketchPlace(kModify)};
  ToolbarPins pins = ToolbarPins::load(placed, store);
  CHECK(pins.pin(kSketch, kCenterline));
  CHECK(pins.pins(kSketch, kModify) == QStringList{kCenterline});
  CHECK(saved(kSketch) == kCenterline);

  // Also Show in Group › Create, a group before Modify (the command's home
  // becomes Create): pinned in both, Modify's pin kept.
  LayoutUserLayer layer = store->userLayer();
  CHECK(pins.carry(&layer, kSketch, kCenterline, kModify, kCreate, true));
  CHECK(layer.pins.value(kSketch) ==
        (QStringList{QStringLiteral("sketch.centerline@MODIFY"), QStringLiteral("sketch.centerline@CREATE")}));
  centerlinePlaces = QStringList{sketchPlace(kCreate), sketchPlace(kModify)};
  pins = setAndLoad(layer);
  CHECK(pins.pins(kSketch, kModify) == QStringList{kCenterline});
  CHECK(pins.pins(kSketch, kCreate) == QStringList{kCenterline});
  CHECK(pins.pins(kSketch) == QStringList{kCenterline});
  CHECK(saved(kSketch) == QStringLiteral("sketch.centerline@MODIFY,sketch.centerline@CREATE"));

  // Also Show in Group › Constraints, a group after Modify: the same.
  layer = store->userLayer();
  CHECK(pins.carry(&layer, kSketch, kCenterline, kModify, kConstraints, true));
  centerlinePlaces = QStringList{sketchPlace(kCreate), sketchPlace(kModify), sketchPlace(kConstraints)};
  pins = setAndLoad(layer);
  CHECK(pins.isPinned(kSketch, kCreate, kCenterline));
  CHECK(pins.isPinned(kSketch, kModify, kCenterline));
  CHECK(pins.pins(kSketch, kConstraints) == QStringList{kCenterline});

  // Unpinned in Create only; pinned there again; never in a group that does
  // not hold it.
  CHECK(pins.unpin(kSketch, kCreate, kCenterline));
  CHECK(!pins.unpin(kSketch, kCreate, kCenterline));
  CHECK(!pins.isPinned(kSketch, kCreate, kCenterline));
  CHECK(pins.isPinned(kSketch, kModify, kCenterline));
  CHECK(pins.isPinned(kSketch, kConstraints, kCenterline));
  CHECK(saved(kSketch) == QStringLiteral("sketch.centerline@MODIFY,sketch.centerline@CONSTRAINTS"));
  CHECK(pins.pin(kSketch, kCreate, kCenterline));
  CHECK(!pins.pin(kSketch, kCreate, kCenterline));
  CHECK(!pins.pin(kSketch, kInsert, kCenterline));
  CHECK(pins.unpin(kSketch, kCreate, kCenterline));

  // Move to Group › Insert from Constraints: the pin goes with it.
  layer = store->userLayer();
  CHECK(pins.carry(&layer, kSketch, kCenterline, kConstraints, kInsert, false));
  CHECK(layer.pins.value(kSketch) ==
        (QStringList{QStringLiteral("sketch.centerline@MODIFY"), QStringLiteral("sketch.centerline@INSERT")}));
  centerlinePlaces = QStringList{sketchPlace(kCreate), sketchPlace(kModify), sketchPlace(kInsert)};
  pins = setAndLoad(layer);
  CHECK(pins.pins(kSketch, kInsert) == QStringList{kCenterline});
  CHECK(pins.pins(kSketch, kConstraints).isEmpty());
  CHECK(pins.isPinned(kSketch, kModify, kCenterline));
  CHECK(!pins.isPinned(kSketch, kCreate, kCenterline));

  // Remove from This Group in Modify: its pin goes, Insert's stays.
  layer = store->userLayer();
  CHECK(pins.carry(&layer, kSketch, kCenterline, kModify, QString(), false));
  centerlinePlaces = QStringList{sketchPlace(kCreate), sketchPlace(kInsert)};
  pins = setAndLoad(layer);
  CHECK(pins.pins(kSketch, kInsert) == QStringList{kCenterline});
  CHECK(!pins.isPinned(kSketch, kModify, kCenterline));

  // Create's unpinned entry removed: Insert its one group, the pin kept as
  // the id alone again.
  layer = store->userLayer();
  CHECK(!pins.carry(&layer, kSketch, kCenterline, kCreate, QString(), false));
  centerlinePlaces = QStringList{sketchPlace(kInsert)};
  pins = setAndLoad(layer);
  CHECK(pins.pins(kSketch, kInsert) == QStringList{kCenterline});
  CHECK(saved(kSketch) == kCenterline);

  // Copying an unpinned command adds an unpinned entry.
  layer = store->userLayer();
  CHECK(!pins.carry(&layer, kSketch, kTrim, kModify, kCreate, true));
  trimPlaces = QStringList{sketchPlace(kCreate), sketchPlace(kModify)};
  pins = setAndLoad(layer);
  CHECK(!pins.isPinned(kSketch, kTrim));
  CHECK(pins.pins(kSketch) == QStringList{kCenterline});

  // A pin kept as the id alone by an earlier version, of a command now in
  // two groups: its home's, then kept with its group.
  store->setPins(kSketch, QStringList{kCenterline});
  centerlinePlaces = QStringList{sketchPlace(kCreate), sketchPlace(kModify)};
  pins = ToolbarPins::load(placed, store);
  CHECK(pins.pins(kSketch, kCreate) == QStringList{kCenterline});
  CHECK(pins.pins(kSketch, kModify).isEmpty());
  CHECK(saved(kSketch) == QStringLiteral("sketch.centerline@CREATE"));

  // A pin of a group that no longer holds the command: its home's.
  store->setPins(kSketch, QStringList{QStringLiteral("sketch.centerline@CONSTRAINTS")});
  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(collect);
  pins = ToolbarPins::load(placed, store);
  qInstallMessageHandler(previous);
  CHECK(logged.contains(QStringLiteral("Toolbar pins: moved sketch.centerline from SKETCH/CONSTRAINTS to its home group")));
  CHECK(pins.pins(kSketch, kCreate) == QStringList{kCenterline});
  CHECK(saved(kSketch) == QStringLiteral("sketch.centerline@CREATE"));

  // Each group's pins dragged among themselves: Centerline first in
  // Create, Modify's pin where it was; unpinned without a group, every pin
  // of it goes.
  trimPlaces = QStringList{sketchPlace(kCreate)};
  store->setPins(kSketch, QStringList{kTrim, QStringLiteral("sketch.centerline@CREATE"),
                                      QStringLiteral("sketch.centerline@MODIFY")});
  pins = ToolbarPins::load(placed, store);
  CHECK(pins.pins(kSketch, kCreate) == (QStringList{kTrim, kCenterline}));
  CHECK(pins.moveInGroup(kSketch, kCreate, kCenterline, 0));
  CHECK(pins.pins(kSketch, kCreate) == (QStringList{kCenterline, kTrim}));
  CHECK(pins.pins(kSketch, kModify) == QStringList{kCenterline});
  CHECK(!pins.moveInGroup(kSketch, kModify, kCenterline, 0));
  CHECK(saved(kSketch) == QStringLiteral("sketch.centerline@CREATE,sketch.trim,sketch.centerline@MODIFY"));
  CHECK(pins.unpin(kSketch, kCenterline));
  CHECK(!pins.isPinned(kSketch, kCenterline));
  CHECK(saved(kSketch) == kTrim);
  clearPins();
}

} // namespace

int toolbarPinsTests() {
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("toolbar_pins"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  CHECK(QSettings().fileName().startsWith(directory.path()));
  // The layout's store over these settings (no default layout file: the
  // pins need none).
  mitcad::CommandLayoutStore layoutStore(directory.filePath(QStringLiteral("no-layout.json")));
  store = &layoutStore;
  pinReorderUnpinTests();
  unknownCommandTests();
  groupTests();
  oldPinsTests();
  placementTests();
  store = nullptr;
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(toolbarPinsTests);
