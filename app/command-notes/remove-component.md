<!-- SPDX-License-Identifier: MIT -->
# Remove Component (mitcad#8216)

**Remove Component** (the delete icon, as a Remove Body step has it) is in
the menu of a placed component's Browser row, right after Delete, in every
window layout. GitHub #2201; the model's
[`remove_component`](../../core/model-api/src/reference/assemblies.md#remove-component-remove_component).
It has no key and asks nothing: Undo, or the step in the timeline, brings
the component back.

- **What it takes**: the row's placement, and those of the component rows
  selected with it (`BrowserController::removeComponents`). A row inside
  another selected one goes with that one. One undo step: `Remove Plate:1`,
  or `Remove 2 Components`.
- **The step** `RemoveComponent1` is in the timeline and the History list
  with the menu of any step: Suppress Features, Delete, the marker before
  it. It has no panel.
- **Refused** (a pattern's copy, a part of a linked design): the reason is
  shown in the status line, as Release from Pattern shows its own.
- **In the view**: a component without an occurrence left has nothing in it:
  no sketch, profile, construction plane, axis or point, or curve, and no
  highlight from the timeline (`DocumentSnapshot::isPlaced`). A timeline step
  of it still lights the faces that it made on a body moved elsewhere.
- **Beside Delete**: Delete asks and deletes the component with what depends
  on it, as before. Remove Component keeps all of it.
- **Logs:** `Remove Component of <name>: done`, `Remove Component of <name>
  refused: <reason>`; `<name>` is `2 components` for several.
- **Tests:** the model's in
  `core/model-tests/assembly/src/remove_component_tests.rs`;
  `tools/ui-context-menu-fits-test.sh` has the menu's length,
  `tools/ui-curve-feature-selection-test.sh` a removed component's plane and
  sketch.
