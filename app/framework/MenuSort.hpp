// SPDX-License-Identifier: MIT
#pragma once

// Preferences › General › Sort menus alphabetically (mitcad#3260, GitHub
// mitcad/Mitcad#1001): off by default, the menus keep the order their
// layout gives them. On, the toolbar's group menus and their submenus
// (Ribbon's GroupMenu, also where the » list of the groups that do not fit
// opens them, mitcad#3498) and the view's, the browser's and the
// timeline's context menus (execMenu with setMenuSortable) list their
// entries from A to Z by their shown labels,
// in the interface language's collation, within each section: a
// separator, a pinned entry (pinMenuEntry: the context menu's Repeat) and
// an entry that is a widget stay where they are, and no entry crosses
// them. A submenu is sorted by its title among its section's entries, and
// its own entries by the same rule when it opens. The entries stay the
// same actions: what they run, whether they are enabled or checked, and
// their shortcuts do not change, nor does a split button's own command.
// Kept per user in the application's settings ("menus/sort": true; no key
// is off; the Preferences group of Export Settings); saveSortMenus tells
// MenuSortNotifier, and every window's ribbon makes its menus again from
// the layout (Ribbon::rebuild), so that turning it off brings the layout's
// order back.

#include <vector>

#include <QList>
#include <QLocale>
#include <QObject>
#include <QString>

class QAction;
class QMenu;

namespace mitcad {

// The setting's key.
QString sortMenusKey();
// The user's choice; off without a saved one.
bool sortMenus();
// Saves the choice and tells MenuSortNotifier; false when it was already so.
bool saveSortMenus(bool on);

// Tells every window's ribbon that the choice changed (saveSortMenus, from
// Preferences or its Restore Defaults).
class MenuSortNotifier : public QObject {
  Q_OBJECT

public:
  static MenuSortNotifier& instance();

signals:
  void sortMenusChanged(bool on);
};

// An entry of a menu for menuSortOrder: its shown label, and whether it
// stays at its place (a separator, a pinned entry, a widget, one without a
// label).
struct MenuSortEntry {
  QString label;
  bool fixed = false;
};

// The entries' indices in their sorted order: each run of entries between
// fixed ones sorted by label (case-insensitive, numbers by their value, in
// `locale`'s collation), entries with the same label in their order; the
// fixed ones at their own indices.
std::vector<int> menuSortOrder(const std::vector<MenuSortEntry>& entries, const QLocale& locale);

// The label an entry is sorted by: its text without the mnemonic's "&"
// ("&&" a plain "&") and without a shortcut after a tab.
QString menuSortLabel(const QString& text);

// Marks an entry that stays at its place in a sorted menu (the context
// menu's Repeat above its separator).
void pinMenuEntry(QAction* action);
// Whether an entry stays at its place: a separator, a pinned entry, a
// widget (QWidgetAction) or one without a label.
bool menuEntryFixed(const QAction* action);

// The actions in the order a sorted menu shows them, by the interface
// language's collation (menuSortOrder).
QList<QAction*> sortedMenuActions(const QList<QAction*>& actions);

// Sorts the menu's own entries where they are (not its submenus' entries):
// an entry that changes place is moved with QWidget::insertAction, which
// takes it out and puts it back, so that a connection from the action to
// this menu as its receiver ends; a menu sorted where it is connects its
// actions elsewhere (the ribbon's: the registry's actions, the window's
// extras). False when the order was already so.
bool sortMenuEntries(QMenu* menu);

// While Sort menus is on, the menu's entries and its submenus' sorted where
// they are each time it is about to show, before what its own later
// connections to aboutToShow do (their logs show the sorted order); each
// submenu found then is watched the same way for when it opens on its own
// (a submenu's name "<name> > <title>"). "Menu sorted <name>: <entries>"
// (menuSortLog) logged when an order changed. Connect it before the menu's
// other aboutToShow connections. Once per menu.
void sortMenuWhenShown(QMenu* menu, const QString& name);

// Marks a menu that execMenu shows sorted while Sort menus is on (the
// view's context menu; the browser's and the timeline's, mitcad#3498): it
// shows a sorted copy (sortedMenuToShow), since such a menu's own entries
// are often connected to the menu itself.
void setMenuSortable(QMenu* menu);
bool menuSortable(const QMenu* menu);

// A copy of the menu with the same actions in the sorted order, its
// submenus sorted copies too, with the menu's parent; nullptr when the
// menu is in that order already and has no submenu. The caller owns it.
// Each copy fills itself again as it is about to show, after the source's
// own aboutToShow (emitted for it) has run, so that a submenu that fills
// itself as it opens (the browser's Material and its appearances) shows
// what it got, sorted; a copy's aboutToHide, triggered and hovered are
// also the source's (the browser's menu's "when it closes"). A submenu's
// row keeps the source row's state, checked included.
QMenu* sortedMenuCopy(QMenu* menu);

// What execMenu shows for the menu: its sorted copy (sortedMenuCopy) while
// the menu is sortable (setMenuSortable) and Sort menus is on, else
// nullptr (the menu itself, in its configured order). The caller owns it.
QMenu* sortedMenuToShow(QMenu* menu);

// A menu's entries as the logs name them: "-" a separator, a submenu as
// "Name > [its entries]", hidden entries left out, without "&".
QString menuSortLog(const QMenu* menu);

} // namespace mitcad
