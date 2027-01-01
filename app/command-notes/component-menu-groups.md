<!-- SPDX-License-Identifier: MIT -->
# A component's menu: Order ▸, In the View ▸ (mitcad#7392) and Save As ▸ (W-864)

Show All, Including Nested came to the top level of the menu of a placed
component's Browser row (its behavior is beside Show All / Hide All in
[COMMANDS-2.md](../COMMANDS-2.md)). That menu had already grown to 38 rows,
more than the 36 of
[Context menus](../../docs/ui-reference/menus.md#context-menus). Two groups
took their entries into submenus (`Menu::addGroup` in
`BrowserController::browserMenu`, as Sketches ▸, Pose ▸ and Link ▸):

- **Order ▸**: Move Up, Move Down. One that cannot be chosen is disabled
  with its reason as before (`Menu::GroupEntry::blocked`), logged in
  `Context menu disabled: Move Up | Move Down`.
- **In the View ▸**: Show When…, Transparent, Set All to Transparent (when
  the component has more than one body or a component in it), Individual
  Opacity… ([inactive-opacity.md](inactive-opacity.md)), Selectable, and Hide
  Origins or Show Origins. A checked one is logged in `Context menu
  checked: …` as before.

Remove Component ([remove-component.md](remove-component.md)) brought the menu
to 37 rows. A third group took it to 35:

- **Save As ▸**, right after Create Drawing…: Save Component as Design… (not on
  a linked or library component), Save as Single Body… and Save as Fixture…
  (not while the root is selected with the row). Each writes a design file of
  its own. Save as Fixture… stood beside Export… before; Export… and Save as
  Mesh… stay the last entries before Collapse All. On the root's row Save as
  Single Body… is alone and so stays in the menu itself. Logged `Context menu
  Save As: Save Component as Design… | Save as Single Body… | Save as Fixture…`.

Names, icons, behavior and logs of the entries are as they were. The menus of
the root's row, of a body's row and of the view keep these entries at their
top level, and so does a setup's Move Up and Move Down. Logged `Context menu
Order: Move Up | Move Down` and `Context menu In the View: Show When… |
Transparent | Individual Opacity… | Selectable | Hide Origins` before the menu's own line.

Test: `tools/ui-context-menu-fits-test.sh` (an empty component and a linked
one placed twice and shown by its envelope: at most 36 rows, one column).
