// SPDX-License-Identifier: MIT
// The quick-access group (mitcad#1090): the File menu's Open, Close, Save,
// Save As, Revert and Exit are registry commands with their keys, tooltips
// and search words, in every mode and during commands, Save and Revert
// disabled while they have nothing to do and saying why; the group's
// chosen commands are read from the settings (the default set without a
// key, none for an empty value, unknown ids kept), written at once and
// reset; the group shows the
// chosen commands this build has, in the saved order; its tooltips name
// the command and its key, and why it is disabled, in at most 80
// characters. Whether the group shows at all (mitcad#1189) is a setting of
// its own, shown by default, told to the group when it changes, and leaves
// the choice of commands as it is. A command's Add to Quick Access and
// Remove from Quick Access save the choice at once and tell the groups. The
// top bar's one left group (mitcad#2129) keeps its ordered items in a key
// of its own, puts a default item back at its place, resets to its
// defaults, migrates the old choice once and leaves out a saved
// Preferences. An item's Move Button Left and Move Button Right
// (mitcad#6694) take it past its neighbour in sight, save the order and
// tell the groups.
#include "UnitTests.hpp"
#include "files/FileCommands.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/QuickAccess.hpp"
#include "framework/ShortcutBindings.hpp"

#include <cstdio>
#include <initializer_list>

#include <QAction>
#include <QCoreApplication>
#include <QKeySequence>
#include <QList>
#include <QMetaType>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVariant>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "quick_access.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandDef;
using mitcad::QuickAccessSettings;

// The registry's File commands and their keys.
void fileCommandTests() {
  int opened = 0;
  bool modified = false;
  mitcad::FileCommandRuns runs;
  runs.open = [&opened] { ++opened; };
  runs.close = [] {};
  runs.save = [] {};
  runs.saveAs = [] {};
  runs.exit = [] {};
  runs.saveEnabled = [&modified] { return modified; };
  int reverted = 0;
  mitcad::RevertState revertState;
  runs.revert = [&reverted] { ++reverted; };
  runs.revertState = [&revertState] { return revertState; };
  const std::vector<CommandDef> commands = mitcad::fileDocumentCommands(runs);
  CHECK(commands.size() == 6);
  mitcad::CommandRegistry registry;
  for (const CommandDef& def : commands) {
    registry.add(def);
  }
  QWidget owner;
  registry.createActions(&owner, [&registry](const QString& id) {
    const CommandDef* def = registry.find(id);
    if (def != nullptr && def->run) def->run();
  });
  struct Expected {
    const char* id;
    const char* name;
    QKeySequence key;
  };
  const Expected expected[] = {
      {"file.open", "Open…", QKeySequence(QKeySequence::Open)},
      {"file.close", "Close", QKeySequence(Qt::CTRL | Qt::Key_W)},
      {"file.save", "Save", QKeySequence(QKeySequence::Save)},
      {"file.save_as", "Save As…", QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_S)},
      {"file.revert", "Revert", QKeySequence()},
      {"file.exit", "Exit", QKeySequence(QKeySequence::Quit)},
  };
  for (const Expected& entry : expected) {
    const QString id = QString::fromLatin1(entry.id);
    const CommandDef* def = registry.find(id);
    CHECK(def != nullptr);
    if (def == nullptr) continue;
    CHECK(def->name == QString::fromUtf8(entry.name));
    CHECK(def->kind == CommandDef::Kind::Action);
    CHECK(def->mode == CommandDef::Mode::Any && def->duringCommands);
    CHECK(!def->tooltip.isEmpty() && def->tooltip.size() <= 80 && !def->tooltip.endsWith(QLatin1Char('.')));
    CHECK(!def->icon.isEmpty() && !def->keywords.isEmpty());
    CHECK(def->shortcut == entry.key);
    CHECK(registry.defaultShortcut(id) == entry.key);
    QAction* action = registry.action(id);
    CHECK(action != nullptr && action->objectName() == QStringLiteral("command_") + id);
    // The key on the action, Ctrl+S on Save (the platform's Quit may be none).
    if (action != nullptr && !entry.key.isEmpty()) {
      CHECK(action->shortcut() == entry.key);
      CHECK(action->toolTip().contains(entry.key.toString(QKeySequence::NativeText)));
    }
  }
  CHECK(registry.action(QStringLiteral("file.save"))->shortcut().toString(QKeySequence::PortableText) ==
        QStringLiteral("Ctrl+S"));
  // A dialog command's tooltip names it without its ellipsis: "Save As: …".
  CHECK(registry.action(QStringLiteral("file.save_as"))->toolTip().startsWith(QStringLiteral("Save As: ")));
  // The commands run what they are given.
  registry.action(QStringLiteral("file.open"))->trigger();
  CHECK(opened == 1);
  // Save has something to do only after a change, and says why not.
  const CommandDef* save = registry.find(QStringLiteral("file.save"));
  CHECK(save != nullptr && save->enabled && !save->enabled());
  modified = true;
  CHECK(save != nullptr && save->enabled && save->enabled());
  CHECK(save != nullptr && save->disabledReason && save->disabledReason() == QStringLiteral("no unsaved changes"));
  // Revert (mitcad#6256): only a saved design with unsaved changes has
  // something to revert; off, its tooltip says why, on, what it does.
  const CommandDef* revert = registry.find(QStringLiteral("file.revert"));
  QAction* revertAction = registry.action(QStringLiteral("file.revert"));
  CHECK(revert != nullptr && revertAction != nullptr);
  if (revert != nullptr && revertAction != nullptr) {
    const QString plain = revertAction->toolTip();
    const auto shows = [&](bool enabled, const char* reason) {
      registry.updateEnabled(*revert, revert->enabled());
      const QString tip = enabled ? plain : QStringLiteral("Revert: ") + QString::fromLatin1(reason);
      return revertAction->isEnabled() == enabled && revertAction->toolTip() == tip;
    };
    CHECK(shows(false, "the design has not been saved yet"));
    revertState.modified = true;
    CHECK(shows(false, "the design has not been saved yet"));
    revertState.hasFile = true;
    CHECK(shows(true, ""));
    revertAction->trigger();
    CHECK(reverted == 1);
    revertState.modified = false;
    CHECK(shows(false, "no unsaved changes"));
    revertState.modified = true;
    revertState.readOnly = true;
    CHECK(shows(false, "the design is open read-only"));
    revertState.inPlace = true;
    CHECK(shows(false, "finish Edit in Place first"));
    revertAction->trigger();
    CHECK(reverted == 1);
  }
  // No longer reserved keys: no conflict with the reserved ones or among
  // themselves, and no reserved binding left under their ids.
  CHECK(registry.defaultShortcutConflicts().isEmpty());
  for (const mitcad::ShortcutBinding& binding : mitcad::fixedShortcutBindings()) {
    CHECK(!binding.id.startsWith(QLatin1String("file.")));
  }
}

// The group's choice in the settings.
void settingsTests() {
  const QStringList defaults = QuickAccessSettings::defaults();
  CHECK((defaults == QStringList{QStringLiteral("file.new_design"), QStringLiteral("file.open"),
                                 QStringLiteral("file.save"), QStringLiteral("file.design_properties"),
                                 QStringLiteral("file.print"), QStringLiteral("tools.preferences")}));
  const QString key = QuickAccessSettings::settingsKey();
  CHECK(key == QStringLiteral("quickAccess/commands"));
  QSettings().remove(key);
  // The top bar's defaults (mitcad#2129): the left group's items
  // (topBarTests).
  CHECK(!QuickAccessSettings::topBarDefaults());
  QuickAccessSettings::setTopBarDefaults(true);
  CHECK(QuickAccessSettings::topBarDefaults());
  CHECK(QuickAccessSettings::defaults() == QuickAccessSettings::topBarItems());
  QuickAccessSettings::setTopBarDefaults(false);
  CHECK(QuickAccessSettings::defaults() == defaults);
  // No key: the defaults.
  CHECK(QuickAccessSettings::load().chosen == defaults);
  // A choice is written at once and read back.
  QuickAccessSettings settings = QuickAccessSettings::load();
  CHECK(settings.setChosen(QStringLiteral("view.look_at"), true));
  CHECK(!settings.setChosen(QStringLiteral("view.look_at"), true));
  CHECK(settings.setChosen(QStringLiteral("file.open"), false));
  CHECK(!settings.setChosen(QStringLiteral("file.open"), false));
  settings.save();
  {
    // As text, or as the list an INI file's value may read back as.
    const QVariant value = QSettings().value(key);
    const QString stored = value.metaType().id() == QMetaType::QStringList
                               ? value.toStringList().join(QLatin1Char(','))
                               : value.toString();
    CHECK(stored ==
          QStringLiteral("file.new_design,file.save,file.design_properties,file.print,tools.preferences,view.look_at"));
  }
  CHECK(QuickAccessSettings::load().chosen == settings.chosen);
  // A list (an INI file's unquoted value) with spaces and a repeated id.
  QSettings().setValue(key, QStringList{QStringLiteral("file.save"), QStringLiteral(" view.fit "),
                                        QStringLiteral("file.save")});
  CHECK((QuickAccessSettings::load().chosen == QStringList{QStringLiteral("file.save"), QStringLiteral("view.fit")}));
  // None: an empty value, not the defaults.
  QuickAccessSettings none;
  none.save();
  CHECK(QSettings().contains(key));
  CHECK(QuickAccessSettings::load().chosen.isEmpty());
  // Reset to Default: no key, the defaults again.
  QuickAccessSettings::reset();
  CHECK(!QSettings().contains(key));
  CHECK(QuickAccessSettings::load().chosen == defaults);
}

// What the group shows and its tooltips.
void shownTests() {
  // The menus' commands in their order (File, Edit, View, Tools); this
  // build without Print and Design Properties.
  const QStringList available{QStringLiteral("file.new_design"), QStringLiteral("file.open"),
                              QStringLiteral("file.close"),      QStringLiteral("file.save"),
                              QStringLiteral("edit.undo"),       QStringLiteral("view.look_at"),
                              QStringLiteral("tools.preferences")};
  CHECK((mitcad::quickAccessItems(QuickAccessSettings::defaults(), available, {}) ==
         QStringList{QStringLiteral("file.new_design"), QStringLiteral("file.open"), QStringLiteral("file.save"),
                     QStringLiteral("tools.preferences")}));
  // Look At added and moved before Open: the saved order, not the menus'
  // (mitcad#6694).
  CHECK((mitcad::quickAccessItems(QStringList{QStringLiteral("file.new_design"), QStringLiteral("view.look_at"),
                                              QStringLiteral("file.open"), QStringLiteral("tools.preferences")},
                                  available, {}) ==
         QStringList{QStringLiteral("file.new_design"), QStringLiteral("view.look_at"), QStringLiteral("file.open"),
                     QStringLiteral("tools.preferences")}));
  CHECK(mitcad::quickAccessItems({}, available, {}).isEmpty());

  CHECK(mitcad::quickAccessLabel(QStringLiteral("Save &As…")) == QStringLiteral("Save As…"));
  CHECK(mitcad::quickAccessLabel(QStringLiteral("Fit && Fill")) == QStringLiteral("Fit & Fill"));
  const QKeySequence save(Qt::CTRL | Qt::Key_S);
  const QString key = save.toString(QKeySequence::NativeText);
  CHECK(mitcad::quickAccessTooltip(QStringLiteral("&Save"), save) == QStringLiteral("Save (%1)").arg(key));
  CHECK(mitcad::quickAccessTooltip(QStringLiteral("Save"), save, QStringLiteral("no unsaved changes")) ==
        QStringLiteral("Save (%1): no unsaved changes").arg(key));
  CHECK(mitcad::quickAccessTooltip(QStringLiteral("Preferences…"), QKeySequence()) == QStringLiteral("Preferences"));
  const QString longTip = mitcad::quickAccessTooltip(QStringLiteral("Save"), save, QString(100, QLatin1Char('x')));
  CHECK(longTip.size() == 80 && longTip.startsWith(QStringLiteral("Save (")));
}

// Whether the group shows at all (mitcad#1189): shown without a key, saved
// at once and told to the group, the choice of commands kept while hidden.
void visibilityTests() {
  const QString key = QuickAccessSettings::visibleKey();
  CHECK(key == QStringLiteral("quickAccess/visible"));
  QSettings().remove(key);
  QSettings().remove(QuickAccessSettings::settingsKey());
  // No key: shown.
  CHECK(QuickAccessSettings::loadVisible());
  QList<bool> told;
  const QMetaObject::Connection connection =
      QObject::connect(&mitcad::QuickAccessNotifier::instance(), &mitcad::QuickAccessNotifier::visibilityChanged,
                       [&told](bool visible) { told.append(visible); });
  // Shown already: nothing saved, nothing told.
  CHECK(!QuickAccessSettings::saveVisible(true));
  CHECK(!QSettings().contains(key));
  CHECK(told.isEmpty());
  // A choice of commands, then the group hidden: the choice stays.
  QuickAccessSettings chosen = QuickAccessSettings::load();
  CHECK(chosen.setChosen(QStringLiteral("view.look_at"), true));
  chosen.save();
  CHECK(QuickAccessSettings::saveVisible(false));
  CHECK(QSettings().contains(key) && !QSettings().value(key).toBool());
  CHECK(!QuickAccessSettings::loadVisible());
  CHECK((told == QList<bool>{false}));
  CHECK(QuickAccessSettings::load().chosen == chosen.chosen);
  CHECK(QuickAccessSettings::load().chosen.contains(QStringLiteral("view.look_at")));
  // Hidden again: no change, nothing told.
  CHECK(!QuickAccessSettings::saveVisible(false));
  CHECK(told.size() == 1);
  // Reset to Default changes the commands, not whether the group shows.
  QuickAccessSettings::reset();
  CHECK(!QuickAccessSettings::loadVisible());
  // Shown again, with the commands the settings have (the defaults after
  // the reset).
  CHECK(QuickAccessSettings::saveVisible(true));
  CHECK(QuickAccessSettings::loadVisible());
  CHECK((told == QList<bool>{false, true}));
  CHECK(QuickAccessSettings::load().chosen == QuickAccessSettings::defaults());
  QObject::disconnect(connection);
  QSettings().remove(key);
}

// A command's Add to Quick Access and Remove from Quick Access
// (mitcad#1990): saved at once, told to the groups, nothing told when
// nothing changed; in the top bar's left group (mitcad#2129) at its end.
void chooseTests() {
  const QString key = QuickAccessSettings::settingsKey();
  const QString items = QuickAccessSettings::itemsKey();
  QSettings().remove(key);
  QSettings().remove(items);
  int told = 0;
  const QMetaObject::Connection connection =
      QObject::connect(&mitcad::QuickAccessNotifier::instance(), &mitcad::QuickAccessNotifier::commandsChanged,
                       [&told] { ++told; });
  QuickAccessSettings::setTopBarDefaults(true);
  const QStringList defaults = QuickAccessSettings::topBarItems();
  CHECK(!QuickAccessSettings::isChosen(QStringLiteral("inspect.measure")));
  CHECK(QuickAccessSettings::choose(QStringLiteral("inspect.measure"), true));
  CHECK(told == 1);
  CHECK(QuickAccessSettings::isChosen(QStringLiteral("inspect.measure")));
  CHECK(QuickAccessSettings::load().chosen == defaults + QStringList{QStringLiteral("inspect.measure")});
  // In the left group's own list, not in the old choice.
  CHECK(QSettings().contains(items) && !QSettings().contains(key));
  // Added already: nothing saved again, nothing told.
  CHECK(!QuickAccessSettings::choose(QStringLiteral("inspect.measure"), true));
  CHECK(told == 1);
  // Removed: the defaults left.
  CHECK(QuickAccessSettings::choose(QStringLiteral("inspect.measure"), false));
  CHECK(told == 2);
  CHECK(QuickAccessSettings::load().chosen == defaults);
  CHECK(!QuickAccessSettings::choose(QStringLiteral("inspect.measure"), false));
  CHECK(!QuickAccessSettings::choose(QString(), true));
  CHECK(told == 2);
  QSettings().remove(items);
  QSettings().remove(QuickAccessSettings::migratedKey());
  QuickAccessSettings::setTopBarDefaults(false);
  // Elsewhere the defaults are the start: one added keeps them.
  QSettings().remove(key);
  CHECK(QuickAccessSettings::choose(QStringLiteral("view.look_at"), true));
  QStringList expected = QuickAccessSettings::defaults();
  expected.append(QStringLiteral("view.look_at"));
  CHECK(QuickAccessSettings::load().chosen == expected);
  QObject::disconnect(connection);
  QSettings().remove(key);
}

// Ids as a list.
QStringList ids(std::initializer_list<const char*> names) {
  QStringList list;
  for (const char* name : names) {
    list.append(QString::fromLatin1(name));
  }
  return list;
}

// A key's ids as stored: text, or the list an INI file's value may read
// back as.
QString storedIds(const QString& key) {
  const QVariant value = QSettings().value(key);
  return value.metaType().id() == QMetaType::QStringList ? value.toStringList().join(QLatin1Char(','))
                                                         : value.toString();
}

// The top bar's one left group (mitcad#2129): its default items in order,
// its ordered list read and written in a key of its own, a default item put
// back at its place and an added command at the end, Reset to Default, the
// old choice migrated after the defaults once, and a saved Preferences left
// out (the bar shows its own).
void topBarTests() {
  QSettings().clear();
  QuickAccessSettings::setTopBarDefaults(true);
  const QStringList defaults = QuickAccessSettings::topBarItems();
  CHECK(defaults == ids({"menu.file", "file.new_design", "file.open", "file.save", "file.design_properties",
                         "file.print", "edit.undo", "edit.redo"}));
  CHECK(QuickAccessSettings::fileMenuId() == QStringLiteral("menu.file"));
  CHECK(QuickAccessSettings::itemsKey() == QStringLiteral("quickAccess/items"));
  CHECK(QuickAccessSettings::migratedKey() == QStringLiteral("quickAccess/itemsMigrated"));
  CHECK(QuickAccessSettings::isTopBarItem(QStringLiteral("edit.redo")));
  CHECK(QuickAccessSettings::isTopBarItem(QStringLiteral("menu.file")));
  CHECK(!QuickAccessSettings::isTopBarItem(QStringLiteral("view.look_at")));
  CHECK(!QuickAccessSettings::isTopBarItem(QStringLiteral("tools.preferences")));

  // No key: the default order, nothing written.
  const QString key = QuickAccessSettings::itemsKey();
  CHECK(QuickAccessSettings::load().chosen == defaults);
  CHECK(!QSettings().contains(key));

  // The File menu and Save removed, two commands added: the list in its
  // order, written to its own key (the old choice untouched).
  QuickAccessSettings settings = QuickAccessSettings::load();
  CHECK(settings.setChosen(QStringLiteral("menu.file"), false));
  CHECK(settings.setChosen(QStringLiteral("view.look_at"), true));
  CHECK(settings.setChosen(QStringLiteral("inspect.measure"), true));
  CHECK(settings.setChosen(QStringLiteral("file.save"), false));
  settings.save();
  CHECK(storedIds(key) == QStringLiteral("file.new_design,file.open,file.design_properties,file.print,edit.undo,"
                                         "edit.redo,view.look_at,inspect.measure"));
  CHECK(!QSettings().contains(QuickAccessSettings::settingsKey()));
  CHECK(QuickAccessSettings::load().chosen == settings.chosen);
  // Added back: each at its default place, before the added commands.
  CHECK(settings.setChosen(QStringLiteral("menu.file"), true));
  CHECK(settings.chosen.first() == QStringLiteral("menu.file"));
  CHECK(settings.setChosen(QStringLiteral("file.save"), true));
  CHECK(settings.chosen == defaults + ids({"view.look_at", "inspect.measure"}));
  CHECK(QuickAccessSettings::withDefaultItem(ids({"view.look_at"}), QStringLiteral("edit.undo")) ==
        ids({"edit.undo", "view.look_at"}));
  CHECK(QuickAccessSettings::withDefaultItem(ids({"file.open", "edit.redo"}), QStringLiteral("file.print")) ==
        ids({"file.open", "file.print", "edit.redo"}));
  CHECK(QuickAccessSettings::withDefaultItem(ids({"file.open"}), QStringLiteral("edit.redo")) ==
        ids({"file.open", "edit.redo"}));
  CHECK(QuickAccessSettings::withDefaultItem(ids({"file.open"}), QStringLiteral("file.open")) == ids({"file.open"}));
  CHECK(QuickAccessSettings::withDefaultItem(ids({"file.open"}), QStringLiteral("view.fit")) ==
        ids({"file.open", "view.fit"}));
  // An item's Remove from Quick Access and the add button's check: saved
  // at once, back at its place.
  settings.save();
  CHECK(QuickAccessSettings::choose(QStringLiteral("edit.undo"), false));
  CHECK(!QuickAccessSettings::load().chosen.contains(QStringLiteral("edit.undo")));
  CHECK(QuickAccessSettings::choose(QStringLiteral("edit.undo"), true));
  CHECK(QuickAccessSettings::load().chosen.indexOf(QStringLiteral("edit.undo")) == 6);
  // Everything removed: an empty list, not the defaults.
  QuickAccessSettings none;
  none.save();
  CHECK(QSettings().contains(key));
  CHECK(QuickAccessSettings::load().chosen.isEmpty());
  // Reset to Default: the key removed, the default order again.
  QuickAccessSettings::reset();
  CHECK(!QSettings().contains(key));
  CHECK(QuickAccessSettings::load().chosen == defaults);

  // The migration: the old choice's commands after the defaults, written
  // at once, the old key kept.
  QSettings().clear();
  QSettings().setValue(QuickAccessSettings::settingsKey(),
                       QStringLiteral("file.open,tools.preferences,view.look_at"));
  const QStringList migrated = QuickAccessSettings::load().chosen;
  CHECK(migrated == defaults + ids({"tools.preferences", "view.look_at"}));
  CHECK(QSettings().contains(key));
  CHECK(QSettings().value(QuickAccessSettings::migratedKey()).toBool());
  CHECK(QSettings().contains(QuickAccessSettings::settingsKey()));
  CHECK(QuickAccessSettings::load().chosen == migrated);
  // Once: a migrated command removed stays removed, and a reset brings the
  // defaults without the old choice.
  CHECK(QuickAccessSettings::choose(QStringLiteral("view.look_at"), false));
  CHECK(!QuickAccessSettings::load().chosen.contains(QStringLiteral("view.look_at")));
  QuickAccessSettings::reset();
  CHECK(QuickAccessSettings::load().chosen == defaults);
  CHECK(!QSettings().contains(key));
  // An empty old choice: nothing to migrate, nothing written.
  QSettings().clear();
  QSettings().setValue(QuickAccessSettings::settingsKey(), QString());
  CHECK(QuickAccessSettings::load().chosen == defaults);
  CHECK(!QSettings().contains(key));
  CHECK(!QSettings().contains(QuickAccessSettings::migratedKey()));
  CHECK(QuickAccessSettings::migratedItems(ids({"a", "b"}), ids({"b", "c", "a", "d"})) == ids({"a", "b", "c", "d"}));

  // What the group shows: the list's order (not the menus'), the commands
  // this build has, the File menu by its id, no repeats; a saved
  // Preferences left out, as the bar shows its own.
  const QStringList available = ids({"menu.file", "file.new_design", "file.open", "file.save", "edit.undo",
                                     "edit.redo", "tools.preferences", "view.look_at"});
  CHECK(mitcad::quickAccessItems(migrated, available, ids({"tools.preferences"})) ==
        ids({"menu.file", "file.new_design", "file.open", "file.save", "edit.undo", "edit.redo", "view.look_at"}));
  CHECK(mitcad::quickAccessItems(ids({"view.look_at", "file.open", "view.look_at"}), available, {}) ==
        ids({"view.look_at", "file.open"}));
  CHECK(mitcad::quickAccessItems(ids({"menu.file", "view.fit"}), ids({"view.fit"}), {}) == ids({"view.fit"}));

  QuickAccessSettings::setTopBarDefaults(false);
  QSettings().clear();
}

// Move Button Left and Move Button Right of the group's items (mitcad#6694).
void moveTests() {
  QSettings().clear();
  QuickAccessSettings::setTopBarDefaults(true);
  const QString key = QuickAccessSettings::itemsKey();
  const QStringList defaults = QuickAccessSettings::topBarItems();
  int told = 0;
  const QMetaObject::Connection connection =
      QObject::connect(&mitcad::QuickAccessNotifier::instance(), &mitcad::QuickAccessNotifier::commandsChanged,
                       [&told] { ++told; });
  const auto order = [] { return QuickAccessSettings::load().chosen; };
  // What is in sight: Print has no button while nothing prints.
  const auto inSight = [&order] {
    QStringList shown = order();
    shown.removeAll(QStringLiteral("file.print"));
    return shown;
  };
  // The first item has no move left, the last none right, one not in sight
  // none at all: nothing saved, nothing told.
  CHECK(!QuickAccessSettings::move(QStringLiteral("menu.file"), inSight(), -1));
  CHECK(!QuickAccessSettings::move(QStringLiteral("edit.redo"), inSight(), 1));
  CHECK(!QuickAccessSettings::move(QStringLiteral("file.print"), inSight(), 1));
  CHECK(told == 0 && !QSettings().contains(key));
  // Open one place left, past New Design: saved at once and told once.
  CHECK(QuickAccessSettings::move(QStringLiteral("file.open"), inSight(), -1));
  CHECK(told == 1);
  CHECK(storedIds(key) == QStringLiteral("menu.file,file.open,file.new_design,file.save,file.design_properties,"
                                         "file.print,edit.undo,edit.redo"));
  // File ˅ moves too, and back.
  CHECK(QuickAccessSettings::move(QStringLiteral("menu.file"), inSight(), 1));
  CHECK(order().mid(0, 2) == ids({"file.open", "menu.file"}));
  CHECK(QuickAccessSettings::move(QStringLiteral("menu.file"), inSight(), -1));
  // Undo left passes over the hidden Print, to before Design Properties.
  CHECK(QuickAccessSettings::move(QStringLiteral("edit.undo"), inSight(), -1));
  CHECK(order() == ids({"menu.file", "file.open", "file.new_design", "file.save", "edit.undo",
                        "file.design_properties", "file.print", "edit.redo"}));
  // Items folded into the ⋮ menu are passed over: Undo, the last in sight,
  // has no move right, and the folded ones keep their order.
  const QStringList unfolded = order().mid(0, 5);
  CHECK(!QuickAccessSettings::move(QStringLiteral("edit.undo"), unfolded, 1));
  CHECK(QuickAccessSettings::move(QStringLiteral("edit.undo"), unfolded, -1));
  CHECK(order().mid(5) == ids({"file.design_properties", "file.print", "edit.redo"}));
  // Reset to Default: the default order again.
  QuickAccessSettings::reset();
  CHECK(order() == defaults);

  // An added command moved to the very front: a default item added back
  // still comes among the others, an added command at the end.
  QuickAccessSettings settings;
  settings.chosen = ids({"inspect.measure"}) + defaults;
  settings.save();
  CHECK(QuickAccessSettings::choose(QStringLiteral("edit.redo"), false));
  CHECK(QuickAccessSettings::choose(QStringLiteral("edit.redo"), true));
  CHECK(order() == ids({"inspect.measure"}) + defaults);
  CHECK(QuickAccessSettings::choose(QStringLiteral("file.save"), false));
  CHECK(QuickAccessSettings::choose(QStringLiteral("file.save"), true));
  CHECK(order() == ids({"inspect.measure"}) + defaults);
  CHECK(QuickAccessSettings::choose(QStringLiteral("view.look_at"), true));
  CHECK(order().last() == QStringLiteral("view.look_at"));

  // macOS's native group (quickAccess/commands): the same moves in its own
  // list, a default command back at its default place.
  QuickAccessSettings::setTopBarDefaults(false);
  CHECK(QuickAccessSettings::move(QStringLiteral("file.save"), order(), -1));
  CHECK(storedIds(QuickAccessSettings::settingsKey()) ==
        QStringLiteral("file.new_design,file.save,file.open,file.design_properties,file.print,tools.preferences"));
  CHECK(QuickAccessSettings::choose(QStringLiteral("file.print"), false));
  CHECK(QuickAccessSettings::choose(QStringLiteral("file.print"), true));
  CHECK(order() == ids({"file.new_design", "file.save", "file.open", "file.design_properties", "file.print",
                        "tools.preferences"}));
  QObject::disconnect(connection);
  QSettings().clear();
}

} // namespace

int quickAccessTests() {
  // The settings of the test's own: the registry and the group read and
  // write the application's default ones.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadQuickAccessTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadQuickAccessTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  QSettings().clear();

  fileCommandTests();
  settingsTests();
  shownTests();
  visibilityTests();
  chooseTests();
  topBarTests();
  moveTests();

  QSettings().clear();
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(quickAccessTests);
