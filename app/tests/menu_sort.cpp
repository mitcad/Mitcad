// SPDX-License-Identifier: MIT
// Sort menus (mitcad#3260, GitHub mitcad/Mitcad#1001): off without a saved
// choice, the choice saved and told once per change; the labels entries
// sort by (no mnemonic, no shortcut); one alphabetical list across
// separators, with pinned entries at the top and widget and unlabeled
// entries anchored; a menu sorted where it is keeps its actions (what
// they run, checked, enabled, shortcuts); a menu watched sorts as it is
// about to show only while the setting is on, its submenus too; a sorted
// copy has the same actions and leaves the menu and the connections to it
// as they were. The timeline's and the browser's context menus
// (mitcad#3498): shown as a sorted copy only while the setting is on, the
// copy's submenus filled as their sources fill themselves when they open.
// The two Visual Style menus (mitcad#3635): put in their configured or
// sorted order as they open, so that turning it off brings the order back.
#include "UnitTests.hpp"
#include "framework/MenuSort.hpp"

#include <cstdio>
#include <vector>

#include <QAction>
#include <QActionGroup>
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
#include <QWidgetAction>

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
    if (action->isVisible()) {
      shown << (action->isSeparator() ? QStringLiteral("-") : mitcad::menuSortLabel(action->text()));
    }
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
  // Anchored entries stay in place while their adjoining runs are sorted.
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
  const QLocale finnish(QLocale::Finnish);
  CHECK((mitcad::menuSortOrder({{QStringLiteral("Öljy")}, {QStringLiteral("Zebra")},
                              {QStringLiteral("Ääni")}, {QStringLiteral("År")}}, finnish) ==
         std::vector<int>{1, 3, 2, 0}));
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
  auto* widget = new QWidgetAction(&menu);
  widget->setText(QStringLiteral("a widget"));
  menu.addAction(widget);
  menu.addAction(QStringLiteral("Last"));
  menu.addAction(QStringLiteral(""));
  menu.addAction(QStringLiteral("Aardvark"));
  int bananaRuns = 0;
  QObject::connect(banana, &QAction::triggered, &receiver, [&bananaRuns] { ++bananaRuns; });

  CHECK(mitcad::menuEntryFixed(repeat));
  CHECK(mitcad::menuEntryFixed(first));
  CHECK(!mitcad::menuEntryFixed(banana));
  CHECK(mitcad::sortMenuEntries(&menu));
  CHECK((labels(menu) == QStringList{QStringLiteral("Repeat Extrude"), QStringLiteral("-"), QStringLiteral("apple"),
                                     QStringLiteral("Banana"), QStringLiteral("Cherry"), QStringLiteral("Mid"),
                                     QStringLiteral("More"), QStringLiteral("a widget"), QStringLiteral("Last"),
                                     QStringLiteral(""), QStringLiteral("Aardvark")}));
  // The single header line remains and other separators are hidden.
  CHECK(menu.actions().at(0) == repeat);
  CHECK(menu.actions().at(1) == first);
  CHECK(menu.actions().contains(second));
  CHECK(!second->isVisible());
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
  // Tooltips shown on the entries that have one (mitcad#3603: the view's
  // Isolate and Isolate Component told apart).
  alpha->setToolTip(QStringLiteral("Alpha's tip"));
  menu.setToolTipsVisible(true);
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
    CHECK((labels(*copy) == QStringList{QStringLiteral("Alpha"), QStringLiteral("Solid"), QStringLiteral("Zulu")}));
    CHECK(copy->actions().at(0) == alpha);
    CHECK(copy->actions().at(2) == zulu);
    CHECK(copy->toolTipsVisible());
    CHECK(copy->actions().at(0)->toolTip() == QStringLiteral("Alpha's tip"));
    const QMenu* kindCopy = copy->actions().at(1)->menu();
    CHECK(kindCopy != nullptr && kindCopy != kind);
    if (kindCopy != nullptr) {
      CHECK((labels(*kindCopy) == QStringList{QStringLiteral("Fillet"), QStringLiteral("More"), QStringLiteral("Shell")}));
      const QMenu* moreCopy = kindCopy->actions().at(1)->menu();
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

void contextHeadingTests() {
  QMenu menu;
  QAction* repeat = menu.addAction(QStringLiteral("Repeat Extrude"));
  mitcad::pinMenuEntry(repeat);
  menu.addSeparator();
  QAction* zebra = menu.addAction(QStringLiteral("Zebra"));
  menu.addSeparator();
  QAction* alpha = menu.addAction(QStringLiteral("Alpha"));
  QAction recent(QStringLiteral("Recent Commands"));
  menu.addAction(&recent);
  mitcad::setMenuSortable(&menu, &recent);

  QMenu* copy = mitcad::sortedMenuCopy(&menu);
  CHECK(copy != nullptr);
  if (copy != nullptr) {
    CHECK((labels(*copy) == QStringList{QStringLiteral("Repeat Extrude"), QStringLiteral("Recent Commands"),
                                        QStringLiteral("-"), QStringLiteral("Alpha"), QStringLiteral("Zebra")}));
    CHECK(copy->actions().at(1) == &recent);
    delete copy;
  }
  CHECK(menu.actions().constLast() == &recent);
  CHECK((mitcad::sortedMenuActions({zebra, &recent, alpha}) == QList<QAction*>{alpha, &recent, zebra}));
}

// The timeline's context menu of a feature (mitcad#3498), as the browser
// controller makes it: named, sortable, its entries connected to the menu
// itself. Off: shown as it is; on: a sorted copy with the same actions;
// off again: as it is.
void timelineMenuTests() {
  QMenu menu;
  menu.setObjectName(QStringLiteral("timeline menu"));
  mitcad::setMenuSortable(&menu);
  int rolled = 0;
  for (const char* text : {"Edit Feature", "Rename", "Suppress Features", "Suppress When…", "Delete"}) {
    menu.addAction(QString::fromUtf8(text));
  }
  menu.addSeparator();
  QAction* roll = menu.addAction(QStringLiteral("Roll Timeline Marker Here"));
  QObject::connect(roll, &QAction::triggered, &menu, [&rolled] { ++rolled; });
  menu.addAction(QStringLiteral("Add Comment…"));
  menu.addAction(QStringLiteral("Create Group"));
  menu.addAction(QStringLiteral("Find in Browser"));
  menu.addAction(QStringLiteral("Move to Component…"));
  const QStringList configured = labels(menu);

  mitcad::saveSortMenus(false);
  CHECK(mitcad::sortedMenuToShow(&menu) == nullptr);

  mitcad::saveSortMenus(true);
  QMenu* copy = mitcad::sortedMenuToShow(&menu);
  CHECK(copy != nullptr);
  if (copy != nullptr) {
    CHECK(copy->objectName() == QStringLiteral("timeline menu"));
    CHECK((labels(*copy) == QStringList{QStringLiteral("Add Comment…"), QStringLiteral("Create Group"),
                                        QStringLiteral("Delete"), QStringLiteral("Edit Feature"),
                                        QStringLiteral("Find in Browser"), QStringLiteral("Move to Component…"),
                                        QStringLiteral("Rename"), QStringLiteral("Roll Timeline Marker Here"),
                                        QStringLiteral("Suppress Features"), QStringLiteral("Suppress When…")}));
    CHECK(copy->actions().at(7) == roll);
    // As it shows: the same order again.
    emit copy->aboutToShow();
    CHECK(copy->actions().at(7) == roll);
    copy->actions().at(7)->trigger();
    CHECK(rolled == 1);
    delete copy;
  }
  // The menu and its connections as they were.
  CHECK(labels(menu) == configured);
  roll->trigger();
  CHECK(rolled == 2);
  // Not sortable (the warnings badge's list): never a copy.
  QMenu list;
  list.addAction(QStringLiteral("Zulu"));
  list.addAction(QStringLiteral("Alpha"));
  CHECK(mitcad::sortedMenuToShow(&list) == nullptr);

  mitcad::saveSortMenus(false);
  CHECK(mitcad::sortedMenuToShow(&menu) == nullptr);
  CHECK(labels(menu) == configured);
}

// A body's context menu in the browser (mitcad#3498): its Material submenu
// has More… from the start and gets the materials as it opens, a material
// with appearances as a checked submenu of its own that gets them as it
// opens; the menu's "when it closes" is connected to the menu. The sorted
// copy's submenus show what their sources got, sorted; the checked row
// stays checked; the copy's closing is the menu's.
void browserMenuTests() {
  QMenu menu;
  menu.setObjectName(QStringLiteral("browser menu"));
  mitcad::setMenuSortable(&menu);
  int closed = 0;
  int assigned = 0;
  QObject::connect(&menu, &QMenu::aboutToHide, &menu, [&closed] { ++closed; });
  menu.addAction(QStringLiteral("Hide"));
  menu.addAction(QStringLiteral("Appearance…"));
  auto* material = new QMenu(QStringLiteral("Material"), &menu);
  QAction* more = material->addAction(QStringLiteral("More…"));
  int fills = 0;
  QObject::connect(material, &QMenu::aboutToShow, material, [material, more, &fills, &assigned] {
    if (fills++ > 0) {
      return;
    }
    auto* steel = new QAction(QStringLiteral("Steel"), material);
    QObject::connect(steel, &QAction::triggered, material, [&assigned] { ++assigned; });
    material->insertAction(more, steel);
    auto* pla = new QMenu(QStringLiteral("PLA Basic"), material);
    pla->menuAction()->setCheckable(true);
    pla->menuAction()->setChecked(true);
    QObject::connect(pla, &QMenu::aboutToShow, pla, [pla] {
      if (pla->actions().isEmpty()) {
        pla->addAction(QStringLiteral("Translucent Blue"));
        pla->addAction(QStringLiteral("Bright Green"));
      }
    });
    material->insertMenu(more, pla);
    material->insertAction(more, new QAction(QStringLiteral("Aluminum"), material));
    material->insertSeparator(more);
  });
  menu.addMenu(material);
  menu.addSeparator();
  menu.addAction(QStringLiteral("Isolate"));
  menu.addAction(QStringLiteral("Find in Timeline"));

  mitcad::saveSortMenus(false);
  CHECK(mitcad::sortedMenuToShow(&menu) == nullptr);

  mitcad::saveSortMenus(true);
  QMenu* copy = mitcad::sortedMenuToShow(&menu);
  CHECK(copy != nullptr);
  if (copy != nullptr) {
    CHECK((labels(*copy) == QStringList{QStringLiteral("Appearance…"), QStringLiteral("Find in Timeline"),
                                        QStringLiteral("Hide"), QStringLiteral("Isolate"), QStringLiteral("Material")}));
    QMenu* materialCopy = copy->actions().at(4)->menu();
    CHECK(materialCopy != nullptr && materialCopy != material);
    if (materialCopy != nullptr) {
      // Before it opens only More…; as it opens, the source's materials.
      CHECK((labels(*materialCopy) == QStringList{QStringLiteral("More…")}));
      emit materialCopy->aboutToShow();
      CHECK(fills == 1);
      CHECK((labels(*materialCopy) == QStringList{QStringLiteral("Aluminum"), QStringLiteral("More…"),
                                                  QStringLiteral("PLA Basic"), QStringLiteral("Steel")}));
      QAction* plaRow = materialCopy->actions().at(2);
      CHECK(plaRow->isCheckable() && plaRow->isChecked());
      QMenu* plaCopy = plaRow->menu();
      CHECK(plaCopy != nullptr);
      if (plaCopy != nullptr) {
        emit plaCopy->aboutToShow();
        CHECK((labels(*plaCopy) == QStringList{QStringLiteral("Bright Green"), QStringLiteral("Translucent Blue")}));
      }
      // Opened again: filled from the source once more, the same order.
      emit materialCopy->aboutToShow();
      CHECK((labels(*materialCopy) == QStringList{QStringLiteral("Aluminum"), QStringLiteral("More…"),
                                                  QStringLiteral("PLA Basic"), QStringLiteral("Steel")}));
      // A moved entry runs its own call.
      materialCopy->actions().at(3)->trigger();
      CHECK(assigned == 1);
    }
    // Closing the copy is closing the menu.
    emit copy->aboutToHide();
    CHECK(closed == 1);
    delete copy;
  }
  // The source's submenu in its own order.
  CHECK((labels(*material) == QStringList{QStringLiteral("Steel"), QStringLiteral("PLA Basic"),
                                          QStringLiteral("Aluminum"), QStringLiteral("-"), QStringLiteral("More…")}));
  // A sorted menu with a submenu: a copy all the same, since the submenu
  // may fill itself as it opens.
  QMenu sorted;
  sorted.addAction(QStringLiteral("Alpha"));
  sorted.addMenu(new QMenu(QStringLiteral("Beta"), &sorted));
  QMenu* sortedCopy = mitcad::sortedMenuCopy(&sorted);
  CHECK(sortedCopy != nullptr);
  delete sortedCopy;

  mitcad::saveSortMenus(false);
  CHECK(mitcad::sortedMenuToShow(&menu) == nullptr);
}

// The navigation bar's Visual Style and View › Visual Style (mitcad#3635,
// GitHub mitcad/Mitcad#1233): menus that are not made again. Off: their
// configured order as they open; on: one alphabetical list with the
// rendering separator hidden, the same actions (checked,
// running what they ran); off again: the configured order on the next
// opening; an entry added later after the configured ones.
void styleMenuTests() {
  QObject receiver;
  QActionGroup group(&receiver);
  QMenu menu;
  QList<QAction*> styles;
  for (const char* text : {"Shaded", "Shaded with Visible Edges Only", "Shaded with Hidden Edges", "Translucent",
                           "Wireframe", "Wireframe with Hidden Edges", "Wireframe with Visible Edges Only"}) {
    QAction* style = menu.addAction(QString::fromLatin1(text));
    style->setCheckable(true);
    group.addAction(style);
    styles << style;
  }
  QAction* line = menu.addSeparator();
  QAction* rendered = menu.addAction(QStringLiteral("Rendered"));
  rendered->setCheckable(true);
  group.addAction(rendered);
  QAction* environment = menu.addAction(QStringLiteral("Render Environment…"));
  QAction* image = menu.addAction(QStringLiteral("Render Image…"));
  styles.at(1)->setChecked(true);
  QString chosen;
  QObject::connect(&group, &QActionGroup::triggered, &receiver,
                   [&chosen](QAction* style) { chosen = mitcad::menuSortLabel(style->text()); });
  const QList<QAction*> configuredActions = menu.actions();
  const QStringList configured = labels(menu);
  mitcad::orderMenuWhenShown(&menu, QStringLiteral("test styles"));
  mitcad::orderMenuWhenShown(&menu, QStringLiteral("test styles")); // once per menu

  // Off: as configured.
  mitcad::saveSortMenus(false);
  emit menu.aboutToShow();
  CHECK(menu.actions() == configuredActions);

  // On: one list from A to Z, including render choices.
  mitcad::saveSortMenus(true);
  emit menu.aboutToShow();
  CHECK((labels(menu) == QStringList{QStringLiteral("Render Environment…"), QStringLiteral("Render Image…"),
                                     QStringLiteral("Rendered"), QStringLiteral("Shaded"), QStringLiteral("Shaded with Hidden Edges"),
                                     QStringLiteral("Shaded with Visible Edges Only"), QStringLiteral("Translucent"),
                                     QStringLiteral("Wireframe"), QStringLiteral("Wireframe with Hidden Edges"),
                                     QStringLiteral("Wireframe with Visible Edges Only")}));
  CHECK(!line->isVisible());
  CHECK(menu.actions().at(0) == environment);
  CHECK(menu.actions().at(1) == image);
  CHECK(menu.actions().at(2) == rendered);
  // The same actions: the check stays, a moved entry runs as before.
  CHECK(styles.at(1)->isChecked());
  styles.at(2)->trigger();
  CHECK(chosen == QStringLiteral("Shaded with Hidden Edges"));
  CHECK(styles.at(2)->isChecked() && !styles.at(1)->isChecked());
  // Opened again: the same order.
  emit menu.aboutToShow();
  CHECK(menu.actions().at(1) == image);

  // Off again: the configured order on the next opening, the check kept.
  mitcad::saveSortMenus(false);
  CHECK(menu.actions().at(1) == image); // until it opens
  emit menu.aboutToShow();
  CHECK(menu.actions() == configuredActions);
  CHECK(line->isVisible());
  CHECK(labels(menu) == configured);
  CHECK(styles.at(2)->isChecked());

  // Entries added later remain in their order when sorting goes off again.
  QAction* added = menu.addAction(QStringLiteral("Ambient Occlusion"));
  emit menu.aboutToShow();
  CHECK(menu.actions().constLast() == added);
  mitcad::saveSortMenus(true);
  QAction* secondAdded = menu.addAction(QStringLiteral("Antialiasing"));
  QAction* thirdAdded = menu.addAction(QStringLiteral("Adaptive quality"));
  emit menu.aboutToShow();
  CHECK(menu.actions().at(0) == thirdAdded);
  CHECK(menu.actions().at(1) == added);
  CHECK(menu.actions().at(2) == secondAdded);
  CHECK(!line->isVisible());
  mitcad::saveSortMenus(false);
  emit menu.aboutToShow();
  CHECK(menu.actions().sliced(configuredActions.size()) == (QList<QAction*>{added, secondAdded, thirdAdded}));

  // A menu without a rendering section (a build without rendering): the
  // styles sorted all the same.
  QMenu plain;
  for (const char* text : {"Shaded", "Shaded with Visible Edges Only", "Shaded with Hidden Edges"}) {
    plain.addAction(QString::fromLatin1(text));
  }
  mitcad::orderMenuWhenShown(&plain, QStringLiteral("test plain"));
  mitcad::saveSortMenus(true);
  emit plain.aboutToShow();
  CHECK((labels(plain) == QStringList{QStringLiteral("Shaded"), QStringLiteral("Shaded with Hidden Edges"),
                                      QStringLiteral("Shaded with Visible Edges Only")}));
  mitcad::saveSortMenus(false);
  emit plain.aboutToShow();
  CHECK((labels(plain) == QStringList{QStringLiteral("Shaded"), QStringLiteral("Shaded with Visible Edges Only"),
                                      QStringLiteral("Shaded with Hidden Edges")}));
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
  contextHeadingTests();
  timelineMenuTests();
  browserMenuTests();
  styleMenuTests();

  QSettings().clear();
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(menuSortTests);
