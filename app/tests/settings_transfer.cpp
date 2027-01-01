// SPDX-License-Identifier: MIT
// Preferences › Export Settings and Import Settings (mitcad#1889): the
// groups of keys, a file written and read back (LF line ends, the header,
// only the chosen groups), a file written on Windows (CRLF line ends,
// Windows paths, the registry's values as text: tests/data/
// windows.mitcad-settings) read on any platform, a newer settings version
// and a file that is no settings file refused, and an import's plan: the
// groups replaced, keys of no group never written, missing folders and
// programs skipped and listed. The settings with a control in Preferences
// and the choices remembered elsewhere that a file left out before
// (mitcad#6470).
#include "UnitTests.hpp"
#include "framework/SettingsTransfer.hpp"

#include <cstdio>

#include <QByteArray>
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMap>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVariant>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "settings_transfer.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QString text(const char* value) { return QString::fromUtf8(value); }

bool writeText(const QString& path, const QByteArray& bytes) {
  QFile file(path);
  return file.open(QIODevice::WriteOnly) && file.write(bytes) == bytes.size();
}

QByteArray readBytes(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

void groupTests() {
  using namespace mitcad;
  CHECK(settingsGroupOf(text("view/smallCircles")) == text("preferences"));
  CHECK(settingsGroupOf(text("documents/openInCurrentWindow")) == text("preferences"));
  // Quit MitCad when the last design is closed (mitcad#2142).
  CHECK(settingsGroupOf(text("documents/quitOnLastClose")) == text("preferences"));
  CHECK(settingsGroupOf(text("documents/lockDesigns")) == text("preferences"));
  CHECK(settingsGroupOf(text("documents/newDesignSave")) == text("preferences"));
  // Follow the initial folder (mitcad#7912).
  CHECK(settingsGroupOf(text("documents/followInitialFolder")) == text("preferences"));
  // Idle after (mitcad#6378).
  CHECK(settingsGroupOf(text("documents/idleMinutes")) == text("preferences"));
  // Ground first component (mitcad#6033).
  CHECK(settingsGroupOf(text("documents/groundFirstComponent")) == text("preferences"));
  // Default material (mitcad#6570).
  CHECK(settingsGroupOf(text("documents/newDesignMaterial")) == text("preferences"));
  CHECK(settingsGroupOf(text("autosave/minutes")) == text("preferences"));
  CHECK(settingsGroupOf(text("view/navigationScheme")) == text("navigation"));
  CHECK(settingsGroupOf(text("view/spaceMouseLockHorizon")) == text("navigation"));
  CHECK(settingsGroupOf(text("view/spaceMouseAxesAction")) == text("navigation")); // mitcad#6563
  CHECK(settingsGroupOf(text("view/navigationBar")) == text("preferences"));
  CHECK(settingsGroupOf(text("view/orientationCube")) == text("preferences")); // mitcad#5428
  CHECK(settingsGroupOf(text("shortcuts/view.iso")) == text("shortcuts"));
  CHECK(settingsGroupOf(text("shortcuts.sketch/sketch.line")) == text("shortcuts"));
  CHECK(settingsGroupOf(text("navigationBarPins")) == text("pins"));
  CHECK(settingsGroupOf(text("toolbarPins/SOLID")) == text("pins"));
  CHECK(settingsGroupOf(text("quickAccess/commands")) == text("pins"));
  CHECK(settingsGroupOf(text("quickAccess/items")) == text("pins"));
  CHECK(settingsGroupOf(text("quickAccess/itemsMigrated")) == text("pins"));
  CHECK(settingsGroupOf(text("quickAccess/visible")) == text("preferences"));
  // Recent Commands' pins and its Recent grid's order (mitcad#3803); its
  // history and the starts counted stay on this computer.
  CHECK(settingsGroupOf(text("recentCommandPins")) == text("pins"));
  CHECK(settingsGroupOf(text("recentCommandOrder")) == text("preferences"));
  CHECK(settingsGroupOf(text("recentCommands")).isEmpty());
  CHECK(settingsGroupOf(text("recentCommandCounts/solid.extrude")).isEmpty());
  CHECK(settingsGroupOf(text("floating/leftSplit")) == text("layout"));
  CHECK(settingsGroupOf(text("libraries/sources")) == text("libraries"));
  CHECK(settingsGroupOf(text("recentFiles")) == text("recent"));
  CHECK(settingsGroupOf(text("textures/folders")) == text("folders"));
  CHECK(settingsGroupOf(text("print/slicerProgram")) == text("folders"));
  CHECK(settingsGroupOf(text("print/folderOnly")) == text("preferences"));
  // Never carried: what a chat allowed always, window places, a prefix's
  // own name.
  CHECK(settingsGroupOf(text("chat/always/test-agent")).isEmpty());
  CHECK(settingsGroupOf(text("mainWindow/geometry")).isEmpty());
  CHECK(settingsGroupOf(text("shortcuts")).isEmpty());
  CHECK(settingsGroupOf(text("autosave/")).isEmpty());
  // Recent files and the folders and programs are left out by default.
  const QStringList defaults = defaultSettingsGroups();
  CHECK(defaults.contains(text("preferences")) && defaults.contains(text("shortcuts")) &&
        defaults.contains(text("pins")));
  CHECK(!defaults.contains(text("recent")) && !defaults.contains(text("folders")));
  CHECK(settingsGroup(text("layout")) != nullptr && settingsGroup(text("nothing")) == nullptr);
}

void roundTripTests(const QString& folder) {
  using namespace mitcad;
  QSettings from(folder + text("/from.ini"), QSettings::IniFormat);
  from.setValue(text("view/smallCircles"), text("full"));
  from.setValue(text("autosave/minutes"), 7);
  from.setValue(text("shortcuts/view.iso"), text("Shift+F8"));
  from.setValue(text("navigationBarPins"), text("solid.parameters,inspect.measure"));
  // Recent Commands' pins in their order (mitcad#3803), not its history
  // or its counts.
  from.setValue(text("recentCommandPins"), text("solid.fillet,solid.extrude,solid.chamfer"));
  from.setValue(text("recentCommands"), QStringList{text("solid.extrude"), text("solid.shell")});
  from.setValue(text("recentCommandCounts/solid.extrude"), 3);
  from.setValue(text("textures/folders"), QStringList{text("/a"), text("/b")});
  from.setValue(text("recentFiles"), text("/designs/one.mitcad"));
  from.setValue(text("chat/always/test-agent"), text("edit"));
  from.sync();

  const QString path = folder + text("/out.mitcad-settings");
  QString error;
  int count = 0;
  CHECK(writeSettingsFile(from, {text("preferences"), text("shortcuts"), text("pins")}, path, &error, &count));
  CHECK(error.isEmpty());
  CHECK(count == 5);
  const QByteArray bytes = readBytes(path);
  CHECK(!bytes.contains('\r'));
  CHECK(bytes.contains("[MitCadSettings]"));
  CHECK(!bytes.contains("recentFiles"));
  CHECK(!bytes.contains("always"));
  CHECK(!bytes.contains("textures"));
  CHECK(!bytes.contains("solid.shell"));
  CHECK(!bytes.contains("recentCommandCounts"));

  const SettingsFileContents read = readSettingsFile(path);
  CHECK(read.problem == SettingsFileContents::Problem::None);
  CHECK(read.version == kSettingsFileVersion);
  CHECK(read.platform == settingsPlatform());
  CHECK(read.groups == (QStringList{text("preferences"), text("shortcuts"), text("pins")}));
  CHECK(read.values.value(text("view/smallCircles")).toString() == text("full"));
  CHECK(read.values.value(text("autosave/minutes")).toInt() == 7);
  CHECK(read.values.value(text("shortcuts/view.iso")).toString() == text("Shift+F8"));
  CHECK(read.values.value(text("navigationBarPins")).toString() == text("solid.parameters,inspect.measure"));
  CHECK(read.values.value(text("recentCommandPins")).toString() == text("solid.fillet,solid.extrude,solid.chamfer"));
  CHECK(!read.values.contains(text("recentCommands")));
  CHECK(read.count(text("preferences")) == 2);
  CHECK(read.count(text("pins")) == 2);

  // Written again over the same file: replaced, not merged.
  CHECK(writeSettingsFile(from, {text("shortcuts")}, path, &error, &count));
  CHECK(count == 1);
  const SettingsFileContents again = readSettingsFile(path);
  CHECK(again.groups == QStringList{text("shortcuts")});
  CHECK(again.values.size() == 1);

  // Replacing the groups: the file's settings written, the group's other
  // settings removed, other groups and keys of no group as they were.
  QSettings to(folder + text("/to.ini"), QSettings::IniFormat);
  to.setValue(text("shortcuts/edit.undo"), text("Ctrl+Y"));
  to.setValue(text("view/smallCircles"), text("adaptive"));
  to.setValue(text("chat/always/test-agent"), text("all"));
  const SettingsImportPlan plan = planSettingsImport(again, {text("shortcuts"), text("preferences")}, to);
  CHECK(plan.groups == QStringList{text("shortcuts")});
  CHECK(plan.write.value(text("shortcuts/view.iso")).toString() == text("Shift+F8"));
  CHECK(plan.remove == QStringList{text("shortcuts/edit.undo")});
  applySettingsImport(to, plan);
  CHECK(to.value(text("shortcuts/view.iso")).toString() == text("Shift+F8"));
  CHECK(!to.contains(text("shortcuts/edit.undo")));
  CHECK(to.value(text("view/smallCircles")).toString() == text("adaptive"));
  CHECK(to.value(text("chat/always/test-agent")).toString() == text("all"));
}

void windowsFileTests(const QString& folder) {
  using namespace mitcad;
  // The committed fixture as a file of its own (CRLF line ends kept: the
  // repository does not convert *.mitcad-settings).
  const QByteArray fixture = readBytes(text(":/settings-transfer/windows.mitcad-settings"));
  CHECK(fixture.contains("\r\n"));
  const QString path = folder + text("/windows.mitcad-settings");
  CHECK(writeText(path, fixture));

  const SettingsFileContents read = readSettingsFile(path);
  CHECK(read.problem == SettingsFileContents::Problem::None);
  CHECK(read.version == 1);
  CHECK(read.application == text("0.63.0"));
  CHECK(read.platform == text("windows"));
  CHECK(settingsPlatformName(read.platform) == text("Windows"));
  CHECK(read.written == text("2026-11-15T09:30:00Z"));
  // A group this version does not know ("someday") is passed over.
  CHECK(read.groups == (QStringList{text("preferences"), text("navigation"), text("shortcuts"), text("pins"),
                                    text("libraries"), text("folders")}));
  // The registry's numbers and flags as text, read as the settings read them.
  CHECK(read.values.value(text("autosave/minutes")).toInt() == 5);
  CHECK(read.values.value(text("documents/openInCurrentWindow")).toBool());
  CHECK(read.values.value(text("view/smallCircles")).toString() == text("full"));
  CHECK(read.values.value(text("view/orbitSpeed")).toInt() == 150);
  CHECK(read.values.value(text("shortcuts/view.iso")).toString() == text("Shift+F8"));
  CHECK(read.values.value(text("shortcuts.sketch/sketch.line")).toString() == text("Shift+L"));
  CHECK(read.values.value(text("navigationBarPins")).toString() == text("solid.parameters,inspect.measure"));
  CHECK(read.values.value(text("toolbarPins/SOLID")).toString() == text("solid.sweep,solid.loft"));
  CHECK(read.values.value(text("textures/folders")).toStringList() ==
        (QStringList{text("C:/Shared/Textures"), text("D:/Old/Textures")}));
  // Keys of no group, or of a group the file does not list, are not read.
  CHECK(!read.values.contains(text("chat/always/test-agent")));
  CHECK(!read.values.contains(text("mainWindow/maximized")));
  CHECK(!read.values.contains(text("recentFiles")));
  CHECK(read.values.contains(text("chat/agent")));

  // On this machine only C:/Shared/Textures is there (a stand-in for the
  // file system, the same on every platform).
  const PathExists exists = [](const QString& candidate) { return candidate == QLatin1String("C:/Shared/Textures"); };
  QSettings to(folder + text("/here.ini"), QSettings::IniFormat);
  to.setValue(text("remote/git"), text("/usr/bin/git"));
  to.setValue(text("fonts/folders"), QStringList{text("/home/fonts")});
  to.setValue(text("print/slicerName"), text("Here"));
  to.setValue(text("print/slicerProgram"), text("/usr/bin/slicer"));
  to.setValue(text("mcp/folders"), QStringList{text("/designs")});
  const SettingsImportPlan plan = planSettingsImport(read, read.groups, to, exists);
  QStringList skipped;
  for (const SkippedSettingsPath& entry : plan.skipped) {
    skipped << entry.path;
  }
  skipped.sort();
  CHECK(skipped == (QStringList{text("C:/Program Files/Git/cmd/git.exe"), text("C:/Program Files/Slicer/slicer.exe"),
                                text("D:/Fonts"), text("D:/Libraries/Own"), text("D:/Old/Textures")}));
  // A list keeps the folders that are here; a missing program keeps this
  // machine's, its name with it; a bare program name is no path.
  CHECK(plan.write.value(text("textures/folders")).toStringList() == QStringList{text("C:/Shared/Textures")});
  CHECK(!plan.write.contains(text("remote/git")) && !plan.remove.contains(text("remote/git")));
  CHECK(!plan.write.contains(text("fonts/folders")) && !plan.remove.contains(text("fonts/folders")));
  CHECK(!plan.write.contains(text("print/slicerProgram")) && !plan.write.contains(text("print/slicerName")));
  CHECK(!plan.remove.contains(text("print/slicerName")));
  CHECK(plan.write.value(text("chat/acp/command")).toString() == text("acp-agent"));
  // The folders group is replaced: a setting of it the file does not have
  // goes back to its default.
  CHECK(plan.remove.contains(text("mcp/folders")));
  // A library source that is a folder not here is dropped, an address kept.
  const QJsonArray sources =
      QJsonDocument::fromJson(plan.write.value(text("libraries/sources")).toByteArray()).array();
  CHECK(sources.size() == 1);
  CHECK(sources.at(0).toObject().value(QStringLiteral("url")).toString() == text("https://example.invalid/parts.git"));

  applySettingsImport(to, plan);
  CHECK(to.value(text("remote/git")).toString() == text("/usr/bin/git"));
  CHECK(to.value(text("print/slicerName")).toString() == text("Here"));
  CHECK(to.value(text("fonts/folders")).toStringList() == QStringList{text("/home/fonts")});
  CHECK(!to.contains(text("mcp/folders")));
  CHECK(to.value(text("shortcuts/view.iso")).toString() == text("Shift+F8"));
  CHECK(to.value(text("view/perspective")).toBool());
  CHECK(!to.contains(text("chat/always/test-agent")));
}

// The Docked panels' arrangement and the Projects panel's choice in the
// layout group (mitcad#3258): carried with the toolbar's customization,
// never the kept Qt state or window places; a file with them replaces this
// computer's arrangement as one whole and marks it for the next start; a
// file of an earlier version, without them, leaves this computer's as
// they are.
void dockLayoutTests(const QString& folder) {
  using namespace mitcad;
  CHECK(settingsGroupOf(text("projects/panelTopBar")) == text("layout"));
  CHECK(settingsGroupOf(text("projects/panel")) == text("layout"));
  CHECK(settingsGroupOf(text("dockLayout/browserDock/area")) == text("layout"));
  // View › Panels › Timeline's choice (mitcad#3663).
  CHECK(settingsGroupOf(text("view/timelineHidden")) == text("layout"));
  // The command search's dragged width (mitcad#4112).
  CHECK(settingsGroupOf(text("commandSearch/width")) == text("layout"));
  CHECK(settingsGroupOf(text("dockLayout/")).isEmpty());
  CHECK(settingsGroupOf(text("dockState/state")).isEmpty());
  CHECK(settingsGroupOf(text("dockState/floating/chatDock/screen")).isEmpty());
  CHECK(settingsGroupOf(QLatin1String(kDockLayoutImportedKey)).isEmpty());

  // The source computer: a customized toolbar, the Browser at the right,
  // the Timeline hidden, Projects shown in both layouts; its kept Qt state
  // and window place beside them.
  QSettings from(folder + text("/docked-from.ini"), QSettings::IniFormat);
  from.setValue(text("commandLayout/user"), text("{\"SOLID\":{\"add\":[\"solid.sweep\"]}}"));
  from.setValue(text("projects/panel"), true);
  from.setValue(text("projects/panelTopBar"), true);
  from.setValue(text("commandPanel/dockWidth"), 320);
  from.setValue(text("dockLayout/browserDock/area"), text("right"));
  from.setValue(text("dockLayout/browserDock/position"), 0);
  from.setValue(text("dockLayout/browserDock/shown"), true);
  from.setValue(text("dockLayout/timelineDock/area"), text("bottom"));
  from.setValue(text("dockLayout/timelineDock/position"), 0);
  from.setValue(text("dockLayout/timelineDock/shown"), false);
  from.setValue(text("view/timelineHidden"), true);
  from.setValue(text("dockState/state"), QByteArray("\x00\x00\x00\xff raw", 8));
  from.setValue(text("dockState/floating/chatDock/screen"), text("DISPLAY2"));
  from.setValue(text("mainWindow/geometry"), QByteArray("place"));
  from.sync();
  const QString path = folder + text("/docked.mitcad-settings");
  QString error;
  int count = 0;
  CHECK(writeSettingsFile(from, defaultSettingsGroups(), path, &error, &count));
  CHECK(count == 11);
  const QByteArray bytes = readBytes(path);
  CHECK(bytes.contains("[dockLayout]"));
  CHECK(!bytes.contains("dockState") && !bytes.contains("DISPLAY2") && !bytes.contains("mainWindow"));
  const SettingsFileContents read = readSettingsFile(path);
  CHECK(read.count(text("layout")) == 10);
  CHECK(read.values.value(text("dockLayout/browserDock/area")).toString() == text("right"));
  CHECK(read.values.value(text("projects/panelTopBar")).toBool());

  // The other computer: another arrangement, with a panel the file does not
  // name, Projects hidden, a toolbar of its own.
  QSettings to(folder + text("/docked-to.ini"), QSettings::IniFormat);
  to.setValue(text("commandLayout/user"), text("{}"));
  to.setValue(text("projects/panelTopBar"), false);
  to.setValue(text("dockLayout/browserDock/area"), text("left"));
  to.setValue(text("dockLayout/chatDock/area"), text("left"));
  to.setValue(text("dockLayout/timelineDock/shown"), true); // the file's false goes over it
  to.setValue(text("dockState/state"), QByteArray("here"));
  const SettingsImportPlan plan = planSettingsImport(read, read.groups, to);
  CHECK(settingsImportCarriesDockLayout(plan));
  CHECK(plan.write.value(text("dockLayout/browserDock/area")).toString() == text("right"));
  // The arrangement is one whole: this computer's other panels' entries go.
  CHECK(plan.remove.contains(text("dockLayout/chatDock/area")));
  CHECK(!plan.remove.contains(text("dockState/state")));
  applySettingsImport(to, plan);
  CHECK(to.value(text("commandLayout/user")).toString() == text("{\"SOLID\":{\"add\":[\"solid.sweep\"]}}"));
  CHECK(to.value(text("projects/panelTopBar")).toBool());
  CHECK(to.value(text("projects/panel")).toBool());
  CHECK(to.value(text("dockLayout/browserDock/area")).toString() == text("right"));
  CHECK(!to.value(text("dockLayout/timelineDock/shown")).toBool());
  CHECK(to.value(text("view/timelineHidden")).toBool());
  CHECK(!to.contains(text("dockLayout/chatDock/area")));
  // Taken by the next start's first window; the kept state as it was until
  // then.
  CHECK(to.value(QLatin1String(kDockLayoutImportedKey)).toBool());
  CHECK(to.value(text("dockState/state")).toByteArray() == QByteArray("here"));

  // A file of an earlier version: the layout group without the Docked
  // panels or the top bar's Projects choice.
  const QString older = folder + text("/older.mitcad-settings");
  CHECK(writeText(older, "[MitCadSettings]\nversion=1\napplication=0.70.0\nplatform=linux\n"
                         "groups=pins, layout\n\n[commandLayout]\nuser=\"{\\\"SKETCH\\\":{}}\"\n\n"
                         "[commandPanel]\ndockWidth=280\n\n[projects]\npanel=false\n"));
  const SettingsFileContents fromOlder = readSettingsFile(older);
  CHECK(fromOlder.problem == SettingsFileContents::Problem::None);
  CHECK(fromOlder.groups == (QStringList{text("pins"), text("layout")}));
  QSettings kept(folder + text("/docked-kept.ini"), QSettings::IniFormat);
  kept.setValue(text("commandLayout/user"), text("{}"));
  kept.setValue(text("projects/panelTopBar"), true);
  kept.setValue(text("projects/cardWidth"), 300);
  kept.setValue(text("dockLayout/chatDock/area"), text("left"));
  kept.setValue(text("dockLayout/chatDock/shown"), true);
  kept.setValue(text("view/timelineHidden"), true);
  const SettingsImportPlan olderPlan = planSettingsImport(fromOlder, fromOlder.groups, kept);
  CHECK(!settingsImportCarriesDockLayout(olderPlan));
  CHECK(!olderPlan.remove.contains(text("projects/panelTopBar")));
  CHECK(!olderPlan.remove.contains(text("dockLayout/chatDock/area")));
  CHECK(!olderPlan.remove.contains(text("dockLayout/chatDock/shown")));
  CHECK(!olderPlan.remove.contains(text("view/timelineHidden")));
  // The group's other settings as before: back to their defaults.
  CHECK(olderPlan.remove.contains(text("projects/cardWidth")));
  applySettingsImport(kept, olderPlan);
  CHECK(kept.value(text("commandLayout/user")).toString() == text("{\"SKETCH\":{}}"));
  CHECK(kept.value(text("commandPanel/dockWidth")).toInt() == 280);
  CHECK(!kept.value(text("projects/panel")).toBool());
  CHECK(kept.value(text("projects/panelTopBar")).toBool());
  CHECK(kept.value(text("dockLayout/chatDock/area")).toString() == text("left"));
  CHECK(kept.value(text("view/timelineHidden")).toBool());
  CHECK(!kept.contains(QLatin1String(kDockLayoutImportedKey)));
}

// The settings a file left out (mitcad#6470): ten with a control in
// Preferences and the choices remembered in menus, panels and dialogs. Each
// goes to the file and is taken from it; a file of an earlier version,
// without them, leaves this computer's as they are.
void rememberedChoiceTests(const QString& folder) {
  using namespace mitcad;
  // Each with a value that is not its default.
  const QMap<QString, QVariant> chosen = {
      {text("view/quick_snapshot_format"), text("jpeg")},
      {text("panels/extrudeDropDowns"), true},
      {text("sketch/angleDecimals"), 3},
      {text("sketch/trimAngleZeros"), true},
      {text("sketch/trimLengthZeros"), true},
      {text("drawing/previewViewsWhilePlacing"), false},
      {text("assembly/jointNamesByType"), true},
      {text("assembly/jointNamesFollowType"), true},
      {text("assembly/motionLinkNamesByType"), true},
      {text("assembly/motionLinkNamesFollowType"), true},
      // Outside Preferences.
      {text("view/sketchesThroughBodies"), false},
      {text("view/selectionThroughBodies"), false},
      {text("view/bodyCycleStep"), text("focused")},
      {text("timeline/subcomponents"), false},
      {text("start/compactList"), true},
      {text("start/browseView"), text("tree")},
      {text("measure/show_other_unit"), true},
      {text("measure/show_components"), false},
      {text("curvatureComb/teeth"), 40},
      {text("import/boardBomExcluded"), true},
      {text("import/boardCopper"), true},
      {text("import/boardHoles"), text("mounting")},
      {text("import/boardSilkscreen"), true},
      {text("import/boardStandIns"), false},
      {text("import/designsLinked"), false},
      {text("import/iamPartsHistory"), false},
      {text("insertMesh/convertToSolid"), true},
      {text("insertMesh/moveToOrigin"), true},
      {text("print/advancedSettings"), true},
      {text("print_analysis/walls"), 5},
      {text("hole/user_presets"), text("[{\"name\":\"M4, deep\",\"settings\":{}}]")},
      {text("sketch/showAxes"), false},
      {text("sketch/showConstraints"), false},
      {text("sketch/showDimensions"), false},
      {text("sketch/showOpenEnds"), true},
      {text("sketch/pointAlignment"), false},
      {text("createDrawing/template"), text("iso")},
      {text("view/toolbarPanelHidden"), true},
      // Drag the Timeline out by its edge (mitcad#6989).
      {text("floating/timelineDragOut"), false},
  };
  QSettings from(folder + text("/choices-from.ini"), QSettings::IniFormat);
  for (auto it = chosen.cbegin(); it != chosen.cend(); ++it) {
    const QString group = settingsGroupOf(it.key());
    if (group != (it.key() == text("view/toolbarPanelHidden") ? text("layout") : text("preferences"))) {
      std::fprintf(stderr, "settings_transfer.cpp: %s is in the group '%s'\n", qPrintable(it.key()),
                   qPrintable(group));
      ++failures;
    }
    from.setValue(it.key(), it.value());
  }
  // Beside them, what stays on this computer.
  from.setValue(text("start/browseFolder"), text("/designs"));
  from.setValue(text("timeline/filter"), text("C1"));
  from.setValue(text("view/toolbarPanelHiddenTold"), true);
  from.setValue(text("floating/timelineWindow/detached"), true);
  from.setValue(text("import/boardModelFolders"), text("MODELS=/models"));
  from.sync();
  const QString path = folder + text("/choices.mitcad-settings");
  QString error;
  int count = 0;
  CHECK(writeSettingsFile(from, defaultSettingsGroups(), path, &error, &count));
  CHECK(count == chosen.size());
  const SettingsFileContents read = readSettingsFile(path);
  CHECK(read.values.keys() == chosen.keys());

  // The other computer, with choices of its own.
  QSettings to(folder + text("/choices-to.ini"), QSettings::IniFormat);
  to.setValue(text("sketch/angleDecimals"), 1);
  to.setValue(text("hole/user_presets"), text("[]"));
  to.setValue(text("curvatureComb/size"), 2.0);
  applySettingsImport(to, planSettingsImport(read, read.groups, to));
  for (auto it = chosen.cbegin(); it != chosen.cend(); ++it) {
    if (to.value(it.key()).toString() != it.value().toString()) {
      std::fprintf(stderr, "settings_transfer.cpp: %s was not imported: '%s'\n", qPrintable(it.key()),
                   qPrintable(to.value(it.key()).toString()));
      ++failures;
    }
  }
  // A group of settings is one whole: the file's size is the default one.
  CHECK(!to.contains(text("curvatureComb/size")));

  // A file of an earlier version: the group without any of them.
  const QString older = folder + text("/choices-older.mitcad-settings");
  CHECK(writeText(older, "[MitCadSettings]\nversion=1\napplication=0.70.0\nplatform=linux\n"
                         "groups=preferences, layout\n\n[view]\nsmallCircles=full\n"));
  const SettingsFileContents fromOlder = readSettingsFile(older);
  CHECK(fromOlder.groups == (QStringList{text("preferences"), text("layout")}));
  from.setValue(text("view/grid"), false);
  const SettingsImportPlan plan = planSettingsImport(fromOlder, fromOlder.groups, from);
  // The groups' other settings as before: back to their defaults.
  CHECK(plan.remove == QStringList{text("view/grid")});
  applySettingsImport(from, plan);
  CHECK(from.value(text("view/smallCircles")).toString() == text("full"));
  for (auto it = chosen.cbegin(); it != chosen.cend(); ++it) {
    if (from.value(it.key()).toString() != it.value().toString()) {
      std::fprintf(stderr, "settings_transfer.cpp: an older file changed %s\n", qPrintable(it.key()));
      ++failures;
    }
  }
}

void refusalTests(const QString& folder) {
  using namespace mitcad;
  const QString newer = folder + text("/newer.mitcad-settings");
  CHECK(writeText(newer, "[MitCadSettings]\nversion=99\ngroups=preferences\n\n[view]\nsmallCircles=full\n"));
  const SettingsFileContents fromNewer = readSettingsFile(newer);
  CHECK(fromNewer.problem == SettingsFileContents::Problem::Newer);
  CHECK(fromNewer.version == 99);
  CHECK(fromNewer.values.isEmpty());
  // Said in words, with both versions.
  const QString said = settingsFileProblemText(fromNewer);
  CHECK(said.contains(text("newer MitCad")) && said.contains(text("99")) && said.contains(text("version 1")));

  const QString other = folder + text("/other.mitcad-settings");
  CHECK(writeText(other, "Just some notes, not settings.\n"));
  CHECK(readSettingsFile(other).problem == SettingsFileContents::Problem::NotSettings);
  CHECK(!settingsFileProblemText(readSettingsFile(other)).isEmpty());
  CHECK(readSettingsFile(folder + text("/missing.mitcad-settings")).problem ==
        SettingsFileContents::Problem::Unreadable);
}

// My Library's symbols and thread lists (mitcad#6225): the files of its two
// folders carried as text, written on the other computer beside its own;
// the print profiles, a hidden file and a name that leads out of the folder
// never.
void myLibraryTests(const QString& folder) {
  using namespace mitcad;
  CHECK(settingsGroupOf(text("myLibrary/symbols/s1.json")) == text("my_library"));
  CHECK(settingsGroupOf(text("symbols/recent")).isEmpty()); // stays, as Recent Commands does
  CHECK(defaultSettingsGroups().contains(text("my_library")));
  const QString from = folder + text("/library-from");
  CHECK(QDir().mkpath(from + text("/symbols")) && QDir().mkpath(from + text("/threads")) &&
        QDir().mkpath(from + text("/print")));
  const QByteArray symbol = "{\n  \"name\": \"Valve, \\\"left\\\" \xC3\xB8 5; 1\",\n  \"at\": [1, 2]\n}\n";
  CHECK(writeText(from + text("/symbols/s1.json"), symbol));
  CHECK(writeText(from + text("/symbols/.s2.json"), "{}"));
  CHECK(writeText(from + text("/symbols/notes.txt"), "no"));
  CHECK(writeText(from + text("/threads/mine.json"), "{\"sizes\": []}"));
  CHECK(writeText(from + text("/print/p.json"), "{}"));
  const QMap<QString, QVariant> values = myLibraryValues(from);
  CHECK(values.keys() == (QStringList{text("myLibrary/symbols/s1.json"), text("myLibrary/threads/mine.json")}));
  CHECK(myLibraryValues(QString()).isEmpty() && myLibraryValues(folder + text("/nowhere")).isEmpty());

  QSettings settings(folder + text("/library.ini"), QSettings::IniFormat);
  settings.setValue(text("view/smallCircles"), text("full"));
  const QString path = folder + text("/library.mitcad-settings");
  QString error;
  int count = 0;
  CHECK(writeSettingsFile(settings, {text("preferences"), text("my_library")}, path, &error, &count, values));
  CHECK(count == 3);
  SettingsFileContents read = readSettingsFile(path);
  CHECK(read.groups == (QStringList{text("preferences"), text("my_library")}));
  CHECK(read.count(text("my_library")) == 2);

  // A file changed by hand leads nowhere else.
  read.values.insert(text("myLibrary/symbols/../../out.json"), text("{}"));
  read.values.insert(text("myLibrary/print/p.json"), text("{}"));
  read.values.insert(text("myLibrary/symbols/.hidden.json"), text("{}"));
  const SettingsImportPlan plan = planSettingsImport(read, read.groups, settings);
  CHECK(plan.myLibrary.keys() == (QStringList{text("symbols/s1.json"), text("threads/mine.json")}));
  CHECK(!plan.write.contains(text("myLibrary/symbols/s1.json"))); // no setting
  CHECK(planSettingsImport(read, {text("preferences")}, settings).myLibrary.isEmpty());

  // The other computer's own symbol stays, the same one is replaced.
  const QString to = folder + text("/library-to");
  CHECK(QDir().mkpath(to + text("/symbols")));
  CHECK(writeText(to + text("/symbols/own.json"), "own"));
  CHECK(writeText(to + text("/symbols/s1.json"), "older"));
  int added = 0;
  CHECK(writeMyLibraryFiles(to, plan.myLibrary, &error, &added));
  CHECK(added == 2);
  CHECK(readBytes(to + text("/symbols/s1.json")) == symbol);
  CHECK(readBytes(to + text("/symbols/own.json")) == QByteArray("own"));
  CHECK(readBytes(to + text("/threads/mine.json")) == QByteArray("{\"sizes\": []}"));
  CHECK(!writeMyLibraryFiles(QString(), plan.myLibrary, &error));
  CHECK(!error.isEmpty());

  // Nothing in My Library: the file does not name the group.
  CHECK(writeSettingsFile(settings, {text("preferences"), text("my_library")}, path, &error, &count));
  CHECK(readSettingsFile(path).groups == QStringList{text("preferences")});
}

} // namespace

int settingsTransferTests() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  groupTests();
  roundTripTests(folder.path());
  windowsFileTests(folder.path());
  dockLayoutTests(folder.path());
  rememberedChoiceTests(folder.path());
  refusalTests(folder.path());
  myLibraryTests(folder.path());
  return failures;
}
MITCAD_UNIT_TEST(settingsTransferTests);
