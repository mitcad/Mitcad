<!-- SPDX-License-Identifier: MIT -->
# Property Sets: several rows at once (mitcad#7004)

GitHub mitcad/Mitcad#1971. The Property Sets table (`PropertyTable`) takes
several rows, as Edit Parameters does (mitcad#3177): Ctrl+click (Cmd+click on
macOS) adds or takes out a row, Shift+click and Shift with the arrow keys
select a range. Level, set and Print settings rows may be among them; no
action below reaches them. Ctrl+click, Shift+click and a drag over rows never
open a Print settings value. The selection stays when the window shows the
properties again. Typing a row's name selects that row alone.

Each action is one undo step through `DocumentHost::runModelCommands`, or
nothing: `refusedCommand()` says which command was refused, and the message
line names its row (with its level and set when another row has the same key)
and the reason.

- **Remove** (the button, the row menu's Remove, Delete, on macOS Backspace
  too): every selected property stored on its level, the step named *Remove
  Properties*, no question. Computed, inherited, library and empty standing
  rows stay; the message line says *Not removed: 1 worked out from the
  design, 2 inherited from the component.* The button is enabled when one
  selected row can be removed.
- **A value** (double-click or F2 on one of the selected rows): set on every
  selected row that is not computed, the step *Set Properties*; an inherited
  row gets the occurrence's own value, as alone. Return on the value left as
  it is gives it to the other rows; leaving the editor by a click elsewhere
  does not, and an empty value left empty never empties the others. A choice
  sets its value the same way. A part number another part of the project has
  (mitcad#3538) is refused before anything is set, also when two of the rows
  would get the same one.
- **Decimals…** (row menu): one dialog, *Decimals of 2 Properties*, for the
  selected rows that have decimals of their own; the step *Set Decimals*.
- **Type…** (row menu, `PropertyTypeDialog`: `propertyTypeChoice`,
  `propertyTypeOk`), titled *Type of 2 Properties*: a standard type or one
  of the design's own for the selected stored rows, also for a single one
  (*Type of Mark*, the property's name as written); the step *Set Types*. The
  value is kept as `set_property`'s `value` (`valueForType`: the stored value
  while the base type stays, a number without its label for another kind of
  number, else the text as written or shown). A length does not become a
  plain number: the model refuses its unit.

The menu opened on a selected row is for the selected rows, on another row
for that one, which it selects. Log: `Property sets selected: 3 properties`,
`Editing 2 properties together`, `Properties removed (3): <rows>`,
`Properties set: 7 (2): <rows>`, `Properties decimals: 2 (2): <rows>`,
`Properties type: number (2): <rows>`, `Properties <what> refused, none
changed: <row>: <reason>`, `Properties not removed: <n>` and after it
`Property sets message: Not removed: …`, `Property type dialog opened for
<n> properties`, `Context menu: Decimals… | Type… | Remove`
with `Context menu disabled: <entries>` before it.

Tests: `app.unit` `propertyTableRowsTests`
(`app/tests/property_table_rows.cpp`), the UI tests `ui-property-sets` and
`app.ui-windows-property-sets`. Code: `app/browser/PropertyTable.hpp`;
`rowsWith`, `runTogether`, `setValues`, `rowMenu`, `editType`,
`removeProperties` in `app/browser/PropertySetsDialog.cpp`.
