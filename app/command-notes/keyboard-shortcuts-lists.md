<!-- SPDX-License-Identifier: MIT -->
# Keyboard Shortcuts: sorted, grouped, filtered, at the context (mitcad#7315)

Tools › Keyboard Shortcuts (`framework/ShortcutDialog`, GitHub
mitcad/Mitcad#2001). Its rows, keys and conflicts are as in
[COMMANDS-2.md](../COMMANDS-2.md) and [COMMANDS-3.md](../COMMANDS-3.md).

- **The Command header sorts**: A to Z, Z to A, then the registry's order
  again (Qt's clearable sort indicator, as Edit Parameters). The other headers
  sort nothing. The names are compared as sorted menus compare theirs
  (`menuSortOrder`). A command's rows per context stay in the contexts' order,
  and the reserved keys' rows stay under their command or after the commands.
- **The same from the keyboard** (`framework/SortHeader`, mitcad#7394): the
  header is a Tab stop, and Space, Return or Enter on it gives the next order
  as a click does. It draws the accent focus ring around the Command column
  and shows the column's tooltip, which names the orders and Space, when Tab
  comes to it. A click leaves the keyboard where it was. The rows' keys do
  nothing on it, and Esc closes the window. Assistive technology reads a
  button, "Sort by Command", with the order as its description. There is no
  second control for the order: a list that sorts by several columns (Edit
  Parameters) can use the same header with Left and Right to choose the column.
- **Group by toolbar** (`shortcutGroupFilter`): `shortcutSections`
  (`framework/ShortcutGroups`) puts each command under its home
  (`CommandLayout::homes`), the tabs, groups and commands in the toolbar's
  order. The captions are `displayName`'s, which the window gets from its
  caller. General, last, has the commands on no tab and the reserved keys.
  Sorted, the headings follow the same order.
- **A heading** (`isHeading`) is a bold row over all columns. It has no key:
  Enter, F2 and Delete do nothing on it, and Clear Shortcut and Reset to
  Default are off. One without a row left by the filters is hidden.
- **Folding**: the current tab's headings are open, the others folded, until
  the user folds or opens one (`m_folds`), which holds while the window is
  open. A search and Only conflicting shortcuts open the headings with a
  match for as long as they last. The selected row's headings stay open
  unless the user folds them.
- **All Commands, With Shortcuts, Without Shortcuts** (`shortcutShowFilter`):
  a command has a shortcut when one of the contexts its row shows has a key,
  or a reserved key is listed under it (Search Timeline); a context's row goes
  by its own key. All filters must match. A key set or cleared updates the
  rows at once.
- **A plain opening** (`MainWindow::editShortcuts`, `ShortcutDialog::openAt`:
  the Tools menu, the command search, a pinned button, the overview's Change
  Shortcuts…) is at the window's context (`CommandRegistry::shortcutContext`,
  or 3D Sketch Tool from `shortcutOverlay`) and its toolbar tab. A key
  recorded there is that context's alone. A UI test that gives a command of
  several contexts one key chooses All Contexts first.
- **`showCommand` and `showConflicts`** start at All Contexts and the
  conflict's context as before. A remembered With or Without Shortcuts would
  hide their rows, so it gives way for that opening and stays saved.
- **Settings**: `keyboardShortcuts/sort` (`ascending`, `descending`, `none`),
  `keyboardShortcuts/groupByToolbar`, `keyboardShortcuts/show` (`all`, `with`,
  `without`). They are this computer's, as Edit Parameters' sort: Export
  Settings does not carry them. The context is not kept.
- **Tab order**: the new controls come after the table with Only conflicting
  shortcuts, the header last, so Shift+Tab from the table still reaches the
  context list and then the search.
- **Accessible names**: the context list is "Context of the shortcuts shown",
  the list All Commands, With Shortcuts, Without Shortcuts is "Commands
  shown, by shortcut".
- **Log**: `Keyboard Shortcuts sorted: ascending (<first rows>)`, `… group by
  toolbar: on (…)`, `… show: With Shortcuts (…)`, `… headings: Solid (Create,
  Modify); General`, `… tab in sight: Solid`, `… heading: Solid` (selected),
  `… collapsed: Solid`, and with the UI tests' places `… header Command at
  x,y`.
- **Tests**: `shortcut_dialog` in app.unit (the window itself: order,
  headings, filters, folding, openings, what is remembered) and
  `tools/ui-shortcut-lists-test.sh` (the real toolbar and header, 3D View and
  Sketch).
