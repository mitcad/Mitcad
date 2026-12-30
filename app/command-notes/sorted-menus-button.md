<!-- SPDX-License-Identifier: MIT -->
# The sorted ☰ menu (mitcad#7914)

GitHub mitcad/Mitcad#2087: with **Sort menus alphabetically** on
([Sorted menus](../COMMANDS-3.md#sorted-menus-mitcad3260)), the ☰ button of
the title bar row (accessible name *Menus*) lists File, Edit, View, Tools,
Window and Help from A to Z, and so does each of them its commands, its
submenus and their commands, in the Floating and the Docked layout. The
title row's **File** and **?** open the same menus, so they show the same
order. The menu bar itself, which Windows and Linux never show, keeps its
order; Alt+V and the other keys find their menu by it as before.

- **The headings** (`MenuBarButton::fillMenu`): the menu is filled each time
  it opens, with the menu bar's own actions, in the bar's order or
  `sortedMenuActions` of it. Alt alone makes the first one shown active.
- **The menus** (`orderMenuWhenShown`, `framework/MenuSort`): set up as
  `MainWindow::buildMenuBar` and `fillLayoutMenu` make a menu or submenu,
  before it is filled and before its log is connected. As it is about to
  show, its entries are moved into the sorted or the configured order; the
  preference is read then, so every window follows at the next opening.
- **The configured order** (`ConfiguredMenuOrder`): the order the entries
  would have had the menu never been sorted. It follows the menu's
  `ActionAdded` and `ActionRemoved` events except those of the sort's own
  moves, so a panel put before another (`addPanelEntry`), a menu filled
  again after a layout change and File › Project filled for another project
  come out right when the preference is turned off, also when that happened
  while the menu was sorted. A menu changed while it is open is put in order
  again from the main loop.
- **Reading these menus**: code that reads a menu of the menu bar for
  something other than showing it uses `configuredMenuActions(menu)`, not
  `menu->actions()`: the layout's refill, the quick-access group's list of
  commands and its ⋮ menu, the `View Show menu:` log line.
- **Lists that keep their order**: File › Open Recent is not set up for
  sorting (newest first). The Window menu is filled as it opens and sorted
  after that (`WindowManager::installWindowMenu`); its open designs are
  marked with `listMenuEntry` and stay in their order below its commands,
  under one separator.
- **macOS**: no ☰ button there, and the system menu bar keeps its order
  (`MenuBarSettings::offered`); View › Visual Style sorts as before
  (mitcad#3635). The preference's tooltip names that menu there and the ☰
  menus elsewhere.
- **Logs**: `Context menu: …` and `Context menu View: …` (as the ☰ menu and
  one of its menus open), `File menu: …`, `Tools menu: …` and `Libraries
  menu: …` give the order shown, without the separators the sort hides. No
  `Menu sorted …` line for these menus: their entries can name projects and
  designs.
- **Tests**: `app/tests/menu_bar.cpp` (`sortedSubmenuTests`: off, on and off
  in one window, the order the popups draw, the headings, View and its nested
  Panels, File and Help opened directly, a moved command),
  `app/tests/menu_sort.cpp` (`refilledMenuTests`: an entry inserted while
  sorted, a menu filled again while open, the Window menu's designs), and
  `tools/ui-sort-menus-test.sh` with its Docked pass (Alt alone, Alt+V, Alt+F,
  a nested style chosen from the ☰ menu, Finnish, a layout change, off
  again).
