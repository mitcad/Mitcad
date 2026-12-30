// SPDX-License-Identifier: MIT
#pragma once

// Preferences › General › Sort menus alphabetically (mitcad#3260, GitHub
// mitcad/Mitcad#1001): off by default, the menus keep the order their
// layout gives them. On, the toolbar's group menus and their submenus
// (Ribbon's GroupMenu, also where the » list of the groups that do not fit
// opens them, mitcad#3498) and the view's, the browser's and the
// timeline's context menus (execMenu with setMenuSortable) and the
// navigation bar's Visual Style (orderMenuWhenShown, mitcad#3635) and, on
// Windows and Linux, the ☰ menu (MenuBarButton) with the menu bar's own
// menus and their command submenus, also where File and ? open them
// (orderMenuWhenShown, mitcad#7914; on macOS, whose system menu bar has
// them, View › Visual Style alone) list their entries from A to Z by
// their shown labels, in the interface language's collation. Repeat and
// Recent Commands head a context menu above one separator where present.
// Other separators are hidden. A widget or unlabeled entry stays where it
// is, and no entry crosses it. A submenu is sorted by its title, and
// its own entries by the same rule when it opens. The entries stay the
// same actions: what they run, whether they are enabled or checked, and
// their shortcuts do not change, nor does a split button's own command.
// Kept per user in the application's settings ("menus/sort": true; no key
// is off; the Preferences group of Export Settings); saveSortMenus tells
// MenuSortNotifier, and every window's ribbon makes its menus again from
// the layout (Ribbon::rebuild), so that turning it off brings the layout's
// order back; the menus that are not made again put their own order back
// as they open (orderMenuWhenShown).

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
// fixed ones at their own indices. A number is a run of digits ("Item 2"
// before "Item 10") with its fraction after a dot ("0.25 mm" before
// "0.5 mm"); in a longer chain ("1.2.10") each part is a number of its
// own. A minus sign is text, and "02" is the same as "2". The same on every
// platform (mitcad#7322): the labels' numbers are written out for the
// collation, not left to its numeric mode, which not every one has.
std::vector<int> menuSortOrder(const std::vector<MenuSortEntry>& entries, const QLocale& locale);

// The label an entry is sorted by: its text without the mnemonic's "&"
// ("&&" a plain "&") and without a shortcut after a tab.
QString menuSortLabel(const QString& text);

// Marks an entry that heads a sorted menu (the context menu's Repeat
// above its separator).
void pinMenuEntry(QAction* action);
// Marks an entry of a list whose order has a meaning (the Window menu's
// open designs, mitcad#7914): a sorted menu keeps the marked entries in
// their order below its commands, under the separator above them.
void listMenuEntry(QAction* action);
// Whether an entry stays at its place: a separator, a pinned entry, a
// widget (QWidgetAction) or one without a label.
bool menuEntryFixed(const QAction* action);

// The actions in the order a sorted menu shows them. The optional
// headingAction heads this menu without changing the action in other menus.
// A hidden entry without a label (a marker of the code's, View › Panels'
// end) goes last instead of holding a place between the others.
QList<QAction*> sortedMenuActions(const QList<QAction*>& actions, const QAction* headingAction = nullptr);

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

// For a menu that is not made again when the setting changes (the
// navigation bar's Visual Style, mitcad#3635, GitHub mitcad/Mitcad#1233;
// the menu bar's menus and their submenus, mitcad#7914, GitHub
// mitcad/Mitcad#2087): each time it is about to show, its entries are put
// where they are in its configured order while Sort menus is off, and in
// that order sorted (sortedMenuActions) while it is on, so that turning it
// off brings the configured order back on the next opening. The configured
// order is the one the entries would have had the menu never been sorted: it
// follows every entry the code adds, inserts before another or takes out,
// before the menu opens and while it is open (then sorted again from the
// main loop), so the menu may be watched before it is filled and be
// cleared and filled again. The same actions, moved with
// QWidget::insertAction (sortMenuEntries); the omitted separators are
// hidden and restored in their configured places. With a name, "Menu
// sorted <name>: <entries>" logged when it became sorted, "Menu in
// configured order <name>: <entries>" when it went back (menuSortLog);
// without one nothing (the titles of designs and projects). Connect it
// before the menu's other aboutToShow connections, but after one that
// fills it. Once per menu (not with sortMenuWhenShown).
void orderMenuWhenShown(QMenu* menu, const QString& name = QString());
// The menu's entries in their configured order, whether it was sorted or
// not: for code that reads such a menu for something other than showing it
// (orderMenuWhenShown); any other menu's entries as they are.
QList<QAction*> configuredMenuActions(const QMenu* menu);

// Marks a menu that execMenu shows sorted while Sort menus is on (the
// view's context menu; the browser's and the timeline's, mitcad#3498): it
// shows a sorted copy (sortedMenuToShow), since such a menu's own entries
// are often connected to the menu itself. The optional shared headingAction
// is pinned in this menu only (Recent Commands).
void setMenuSortable(QMenu* menu, QAction* headingAction = nullptr);
bool menuSortable(const QMenu* menu);

// A copy of the menu with the same actions in the sorted order, its
// submenus sorted copies too, with the menu's parent; nullptr when the
// menu is in that order already and has no submenu. The caller owns it.
// Each copy fills itself again as it is about to show, after the source's
// own aboutToShow (emitted for it) has run, so that a submenu that fills
// itself as it opens (the browser's Material and its appearances) shows
// what it got, sorted; a copy's aboutToHide, triggered and hovered are
// also the source's (the browser's menu's "when it closes"). A submenu's
// row keeps the source row's state, checked included. A refill keeps the
// copy of each submenu the source still has (never deleting one that is
// open or opening, mitcad#5273), and a shown copy fills again from the
// main loop when its source's entries change after it opened (a submenu
// filled once the model can be read, fillMenuWhenShown).
QMenu* sortedMenuCopy(QMenu* menu);

// What execMenu shows for the menu: its sorted copy (sortedMenuCopy) while
// the menu is sortable (setMenuSortable) and Sort menus is on, else
// nullptr (the menu itself, in its configured order). The caller owns it.
QMenu* sortedMenuToShow(QMenu* menu);

// A menu's entries as the logs name them: "-" a separator, a submenu as
// "Name > [its entries]", hidden entries left out, without "&".
QString menuSortLog(const QMenu* menu);

} // namespace mitcad
