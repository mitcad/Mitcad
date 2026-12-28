// SPDX-License-Identifier: MIT
// The quick-access group (mitcad#1090): the group shows the chosen commands
// this build has, in the saved order; its tooltips name the command and its
// key, and why it is disabled, in at most 80 characters. A command's Add to
// Quick Access and Remove from Quick Access save the choice at once and tell
// the groups. The top bar's one left group (mitcad#2129) keeps its ordered
// items in a key of its own, puts a default item back at its place, resets to
// its defaults, migrates the old choice once and leaves out a saved
// Preferences.
#include "UnitTests.hpp"
#include "framework/QuickAccess.hpp"

#include <cstdio>
#include <initializer_list>

#include <QCoreApplication>
#include <QKeySequence>
#include <QMetaType>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVariant>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "quick_access.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::QuickAccessSettings;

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

} // namespace

int quickAccessTests() {
  // The settings of the test's own: the group reads and
  // writes the application's default ones.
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

  shownTests();
  chooseTests();
  topBarTests();

  QSettings().clear();
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(quickAccessTests);
