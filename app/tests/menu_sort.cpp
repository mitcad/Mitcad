// SPDX-License-Identifier: MIT
// Sort menus (mitcad#3260, GitHub mitcad/Mitcad#1001): off without a saved
// choice, the choice saved and told once per change; the labels entries
// sort by (no mnemonic, no shortcut); each section between separators and
// pinned entries sorted from A to Z, case-insensitive, equal labels in their
// order, nothing crossing a fixed entry; a menu sorted where it is keeps
// its actions (what they run, checked, enabled, shortcuts) and its
// separators and pinned entries in place; a menu watched sorts as it is
// about to show only while the setting is on, its submenus too; a sorted
// copy has the same actions and leaves the menu and the connections to it
// as they were.
#include "UnitTests.hpp"
#include "framework/MenuSort.hpp"

#include <cstdio>
#include <vector>

#include <QAction>
#include <QCoreApplication>
#include <QKeySequence>
#include <QList>
#include <QLocale>
#include <QMenu>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "menu_sort.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The menu's entries by label, "-" a separator.
QStringList labels(const QMenu& menu) {
  QStringList shown;
  for (const QAction* action : menu.actions()) {
    shown << (action->isSeparator() ? QStringLiteral("-") : mitcad::menuSortLabel(action->text()));
  }
  return shown;
}

void settingsTests() {
  const QString key = mitcad::sortMenusKey();
  CHECK(key == QStringLiteral("menus/sort"));
  QSettings().remove(key);
  CHECK(!mitcad::sortMenus());

  QList<bool> told;
  const auto connection =
      QObject::connect(&mitcad::MenuSortNotifier::instance(), &mitcad::MenuSortNotifier::sortMenusChanged,
                       [&told](bool on) { told.append(on); });
  // Off is the default: nothing changes, nothing is told.
  CHECK(!mitcad::saveSortMenus(false));
  CHECK(mitcad::saveSortMenus(true));
  CHECK(mitcad::sortMenus());
  CHECK(QSettings().value(key).toBool());
  CHECK(!mitcad::saveSortMenus(true));
  CHECK(mitcad::saveSortMenus(false));
  CHECK(!mitcad::sortMenus());
  CHECK(!QSettings().contains(key));
  CHECK((told == QList<bool>{true, false}));
  QObject::disconnect(connection);
}

void labelTests() {
  CHECK(mitcad::menuSortLabel(QStringLiteral("&Open\tCtrl+O")) == QStringLiteral("Open"));
  CHECK(mitcad::menuSortLabel(QStringLiteral("Save && Clo&se")) == QStringLiteral("Save & Close"));
  CHECK(mitcad::menuSortLabel(QStringLiteral("Printers…")) == QStringLiteral("Printers…"));
  CHECK(mitcad::menuSortLabel(QStringLiteral("&")).isEmpty());
}

void orderTests() {
  using mitcad::MenuSortEntry;
  const QLocale english(QLocale::English);
  const auto order = [&english](const std::vector<MenuSortEntry>& entries) {
    return mitcad::menuSortOrder(entries, english);
  };
  // Sections sorted on their own, case-insensitive; the separator stays.
  CHECK((order({{QStringLiteral("cherry")},
                {QStringLiteral("Banana")},
                {QStringLiteral("apple")},
                {QString(), true},
                {QStringLiteral("delta")},
                {QStringLiteral("Charlie")}}) == std::vector<int>{2, 1, 0, 3, 5, 4}));
  // Equal labels keep their order.
  CHECK((order({{QStringLiteral("b")}, {QStringLiteral("B")}, {QStringLiteral("a")}}) ==
         std::vector<int>{2, 0, 1}));
  // A pinned entry first stays first; one in the middle is not crossed.
  CHECK((order({{QStringLiteral("Repeat Fillet"), true}, {QStringLiteral("Zebra")}, {QStringLiteral("Alpha")}}) ==
         std::vector<int>{0, 2, 1}));
  CHECK((order({{QStringLiteral("b")},
                {QStringLiteral("a")},
                {QStringLiteral("Pinned"), true},
                {QStringLiteral("d")},
                {QStringLiteral("c")}}) == std::vector<int>{1, 0, 2, 4, 3}));
  CHECK(order({}).empty());
}

void inPlaceTests() {
  QObject receiver;
  QMenu menu;
  QAction* repeat = menu.addAction(QStringLiteral("Repeat Extrude"));
  mitcad::pinMenuEntry(repeat);
  QAction* first = menu.addSeparator();
  QAction* cherry = menu.addAction(QStringLiteral("&Cherry"));
  cherry->setShortcut(QKeySequence(QStringLiteral("Ctrl+K")));
  QAction* banana = menu.addAction(QStringLiteral("Banana"));
  banana->setCheckable(true);
  banana->setChecked(true);
  QAction* apple = menu.addAction(QStringLiteral("apple"));
  apple->setEnabled(false);
  QAction* second = menu.addSeparator();
  auto* more = new QMenu(QStringLiteral("More"), &menu);
  more->addAction(QStringLiteral("Zed"));
  more->addAction(QStringLiteral("Ace"));
  menu.addAction(QStringLiteral("Mid"));
  menu.addMenu(more);
  menu.addAction(QStringLiteral("Last"));
  int bananaRuns = 0;
  QObject::connect(banana, &QAction::triggered, &receiver, [&bananaRuns] { ++bananaRuns; });

  CHECK(mitcad::menuEntryFixed(repeat));
  CHECK(mitcad::menuEntryFixed(first));
  CHECK(!mitcad::menuEntryFixed(banana));
  CHECK(mitcad::sortMenuEntries(&menu));
  CHECK((labels(menu) == QStringList{QStringLiteral("Repeat Extrude"), QStringLiteral("-"), QStringLiteral("apple"),
                                     QStringLiteral("Banana"), QStringLiteral("Cherry"), QStringLiteral("-"),
                                     QStringLiteral("Last"), QStringLiteral("Mid"), QStringLiteral("More")}));
  // The same separators at their places, the same actions as they were.
  CHECK(menu.actions().at(0) == repeat);
  CHECK(menu.actions().at(1) == first);
  CHECK(menu.actions().at(5) == second);
  CHECK(menu.actions().at(3) == banana);
  CHECK(banana->isChecked());
  CHECK(!apple->isEnabled());
  CHECK(cherry->shortcut() == QKeySequence(QStringLiteral("Ctrl+K")));
  banana->trigger();
  CHECK(bananaRuns == 1);
  // The submenu's own entries are not sorted by its parent.
  CHECK((labels(*more) == QStringList{QStringLiteral("Zed"), QStringLiteral("Ace")}));
  // Sorted already: nothing changes.
  CHECK(!mitcad::sortMenuEntries(&menu));
}

void watchedTests() {
  QMenu menu;
  menu.addAction(QStringLiteral("Beta"));
  menu.addAction(QStringLiteral("Alpha"));
  auto* sub = new QMenu(QStringLiteral("Gamma"), &menu);
  sub->addAction(QStringLiteral("Two"));
  sub->addAction(QStringLiteral("One"));
  menu.addMenu(sub);
  mitcad::sortMenuWhenShown(&menu, QStringLiteral("test"));
  mitcad::sortMenuWhenShown(&menu, QStringLiteral("test")); // once per menu

  // Off: the layout's order as it opens.
  mitcad::saveSortMenus(false);
  emit menu.aboutToShow();
  CHECK((labels(menu) == QStringList{QStringLiteral("Beta"), QStringLiteral("Alpha"), QStringLiteral("Gamma")}));
  // On: sorted as it opens, its submenu with it.
  mitcad::saveSortMenus(true);
  emit menu.aboutToShow();
  CHECK((labels(menu) == QStringList{QStringLiteral("Alpha"), QStringLiteral("Beta"), QStringLiteral("Gamma")}));
  CHECK((labels(*sub) == QStringList{QStringLiteral("One"), QStringLiteral("Two")}));
  // The submenu watched too: an entry added later sorted as it opens.
  sub->addAction(QStringLiteral("Six"));
  emit sub->aboutToShow();
  CHECK((labels(*sub) == QStringList{QStringLiteral("One"), QStringLiteral("Six"), QStringLiteral("Two")}));
  mitcad::saveSortMenus(false);
}

void copyTests() {
  QMenu menu;
  CHECK(!mitcad::menuSortable(&menu));
  mitcad::setMenuSortable(&menu);
  CHECK(mitcad::menuSortable(&menu));
  int runs = 0;
  // Connected to the menu itself, as the context menu's own entries are.
  QAction* zulu = menu.addAction(QStringLiteral("Zulu"));
  QObject::connect(zulu, &QAction::triggered, &menu, [&runs] { ++runs; });
  QAction* alpha = menu.addAction(QStringLiteral("Alpha"));
  menu.addSeparator();
  auto* kind = new QMenu(QStringLiteral("Solid"), &menu);
  kind->addAction(QStringLiteral("Shell"));
  kind->addAction(QStringLiteral("Fillet"));
  kind->addSeparator();
  auto* more = new QMenu(QStringLiteral("More"), kind);
  more->addAction(QStringLiteral("Split Body"));
  more->addAction(QStringLiteral("Draft"));
  kind->addMenu(more);
  menu.addMenu(kind);

  QMenu* copy = mitcad::sortedMenuCopy(&menu);
  CHECK(copy != nullptr);
  if (copy != nullptr) {
    CHECK((labels(*copy) == QStringList{QStringLiteral("Alpha"), QStringLiteral("Zulu"), QStringLiteral("-"),
                                        QStringLiteral("Solid")}));
    CHECK(copy->actions().at(0) == alpha);
    CHECK(copy->actions().at(1) == zulu);
    const QMenu* kindCopy = copy->actions().at(3)->menu();
    CHECK(kindCopy != nullptr && kindCopy != kind);
    if (kindCopy != nullptr) {
      CHECK((labels(*kindCopy) == QStringList{QStringLiteral("Fillet"), QStringLiteral("Shell"), QStringLiteral("-"),
                                              QStringLiteral("More")}));
      const QMenu* moreCopy = kindCopy->actions().at(3)->menu();
      CHECK(moreCopy != nullptr);
      if (moreCopy != nullptr) {
        CHECK((labels(*moreCopy) == QStringList{QStringLiteral("Draft"), QStringLiteral("Split Body")}));
      }
    }
    delete copy;
  }
  // The menu and its connections as they were.
  CHECK((labels(menu) == QStringList{QStringLiteral("Zulu"), QStringLiteral("Alpha"), QStringLiteral("-"),
                                     QStringLiteral("Solid")}));
  zulu->trigger();
  CHECK(runs == 1);

  // In order already, with its submenus: no copy.
  QMenu sorted;
  sorted.addAction(QStringLiteral("Alpha"));
  sorted.addAction(QStringLiteral("Beta"));
  CHECK(mitcad::sortedMenuCopy(&sorted) == nullptr);
}

} // namespace

int menuSortTests() {
  failures = 0;
  QTemporaryDir directory;
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadMenuSortTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadMenuSortTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  QSettings().clear();

  settingsTests();
  labelTests();
  orderTests();
  inPlaceTests();
  watchedTests();
  copyTests();

  QSettings().clear();
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(menuSortTests);
