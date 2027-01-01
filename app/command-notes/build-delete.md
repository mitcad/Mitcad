<!-- SPDX-License-Identifier: MIT -->
# Build: Delete, by clicks and all at once (mitcad#7845)

`build.delete` **Delete** (`app/commands/BuildDeleteCommand.cpp`), the
`DELETE` group at the end of the Build tab. The group has `"keep": true` in
`app/resources/layout/default.json`, so the button stays in sight in a narrow
window (`RibbonFit`). It is there while the design has a body or a Build part.
For the user: [Delete components and Build
operations](../../docs/user-guide/build-tab.md#delete-components-and-build-operations).

What is an operation, what goes along, what stays and why is the model's
([Deleting Build operations](../../core/model-api/src/reference/build.md#deleting-build-operations)):
`build_operations` lists the operations and finds them at a place,
`delete_set_plan` tells what deleting the set takes, `delete_set` deletes it.
The command only asks and shows. The Delete key, the Browser's Delete and the
context menus send their selection to the same query and command
(`BrowserController::deleteTargets`, `MainWindow::deleteBuildParts`).

| Input | What it is |
|---|---|
| `take` | **Pick**: what the next click takes, Components, Bodies or Build Operations; remembered with OK |
| `components` | occurrences, by their paths: the innermost one at the pointer, the ones that hold it in the hold-button list |
| `bodies` | bodies; a face or an edge stands for its body, and a body is one pick wherever its component is placed |
| `operations` | operations, as `Feature` items with the geometry `operation` and the operation's id as their owner |

- **Whole things** (`InputDef::withWholeThings`,
  `app/framework/CommandSessionWholeThings.cpp`): an input whose picks the
  view has no item for. `at` gives the things at an item, the first one for
  the click and the hover, all of them for the hold-button list
  (`OcctViewer::setPickListThings`); `drawn` gives the items a thing is drawn
  as, `name` its name in the lists and `none` why nothing there can be picked.
  The hover shows the whole thing, and the log has `Hover whole: <item>
  [<name>]`, with ` not drawn` after it when nothing of the thing has a
  shape, and `Hover draws: <item>; ...; not drawn: <item>; ...`. A click
  where there is nothing says why in the status line and the panel, logged
  `Delete <input>: <item> not taken: <why>`.
- **The choice and the inputs** (`InputDef::withTakenWhile`): the input whose
  option is chosen takes the clicks, and a click into another input's list
  sets the choice. Every input keeps its picks. An input's row shows while it
  takes the clicks or has picks.
- **The lists** open with the panel (`InputDef::withPicksListed`), as the
  picks are what the panel is about; elsewhere they start closed
  ([a panel's lists of picks](../COMMANDS-3.md)).
- **The names** in both lists say where a thing is, as the view's own list of
  picks does: a component `<component that holds it> › <component>`, a body
  `<component>: <body>` (mitcad#7935).
- **The holes of an operation** are drawn where their component stands, in
  each of its occurrences, and a mount's holes made in the assembly in the
  occurrence they are drilled in (`occurrences` of each of the operation's
  `features`, mitcad#7941).
- **A mount without holes and hardware** has no faces, and the mounted
  component stays: it is drawn by its joint (`build_operations`' `joints`,
  the item geometry `mount joint`, `MainWindow::mountJointShape`), three lines
  through the mounted component that are long enough to come out of it, on the
  hover and in red.
- **The picture** (mitcad#8152): `Inspection::takesAway` are the items that
  go, picked or along with a pick, logged `Preview takes away: <item>; ...;
  not drawn: <item>; ...`. `inspect` may run off the UI thread, so it names
  items and the session makes the shapes (`shapesLogged`). The view draws them
  with `OcctViewer::setTakenAway`, not as a cut's see-through tool: opaque in
  `PreviewRemove`, lit without shine, so that nothing of the body's color,
  material or texture shows through and its form is still seen. Their edges
  and the outlines of their curved faces are at the highlight's width in that
  red, made darker or lighter until it is at least 3:1 against the color of
  the body they are of (`takenAwayOutline`, by `readableHoverColor`); a
  mount's joint lines take the outline's color against the component they
  lie over. An open surface has its edges and no outline of its curved faces.
  The hover lies over the red, half see-through with its own lines, so a pick
  under the pointer is told from one that is not (`offsetHoverChain`: in front
  of the opaque red, which hid it on a face seen straight on). Logged `View takes away:
  fill <color>; <n> over <body's color> outlined <color>, <ratio>:1, <w>
  px[ lines]; ...`. Cuts and holes keep the see-through red of
  `PreviewStyle::Remove`. Nothing in the design changes before OK.
- **Also Deleted** and **Stays** are result groups of `inspect`: things of one
  name are one row with their count, and pointing at a row marks its places.
  A pick that cannot go is in Stays as *Cannot Be Deleted* with the reason
  (`BrowserController::keptReasons`), and OK leaves it out. OK is off while
  nothing that was picked can go.
- **OK** is one `delete_set` with the undo step `Delete <name>` or `Delete <n>
  Items`. When the model refuses, nothing is deleted and the panel stays with
  the reason. Shift-click keeps the panel (`okAgainKeepsPanel`). Undo with the
  panel open drops the picks that are gone (`modelChanged`).
- **The timeline**: under Build Operations a click on a mount's cell picks the
  mount, on a cell of several mounts all of them (`featureItems`, geometry
  `mount` or `mounts`). The hold-button list in the view has one mount of
  several beside the whole.
- The log: `Inspect Delete: deletes <kind name, ...>; also deleted: ...; stays:
  ...` and `Delete: deleted <kind name, ...>`.

Tests: `ui-build-delete` (`tools/ui-scripts/build-delete.mitcad-ui`: the
button in a wide and a narrow window, two bodies of one name in the lists,
each kind picked, a copper component red while it is picked, a mount drawn by
its joint, the hole of a mount on a moved and turned profile, Cancel, OK,
Undo), the pictures of `ui-build-delete-looks`, `app.unit`'s layout tests (the
last group) and ribbon labels (the caption in every language), and in the model
`delete_set_7845_tests` (`core/model-tests/build-frames`).
