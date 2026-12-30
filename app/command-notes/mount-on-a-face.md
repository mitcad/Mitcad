<!-- SPDX-License-Identifier: MIT -->
# Mount Component on a flat face (mitcad#6892)

Mount Component (`build.mount`, [COMMANDS.md](../COMMANDS.md)) puts its
component on any flat face of a solid body, besides a profile's side. The
model plans it ([Mount Component on a flat
face](../../core/model-api/src/reference/linked-designs.md#mount-component-on-a-flat-face));
the panel asks `build_mount_preview` for everything it shows.

## The panel

- **Place On** (`side`, once Profile Side) takes any flat face. The panel
  asks the model at the click (`placeOnPick`): an answer with `on_face` is a
  face, one with `side` a profile's side, with its rows as before. The
  state's `face_place` (no input) keeps what the place is measured from,
  its two edges or its existing holes, and the other places that fit.
- The rows on a face, in place of From, Offset, Across, Rotate and Flip:

| Input | Id | What it does |
|---|---|---|
| Position | `match` | Only where the mount holes fit holes that are there: each place (*Position 1, at 90°*), the nearest to the click first, and *Off the Holes*, which measures the component from the edges where it is. |
| Reference 1, Distance 1 | `reference1`, `distance1` | A straight edge of the face and how far from it the middle of the mount holes lies. The row says *Middle*, *Center* or *Existing hole* where it is measured from that. |
| Reference 2, Distance 2 | `reference2`, `distance2` | The other edge. The distances are hidden on existing holes. |
| Angle | `angle` | 0 along the face's longest straight edge; hidden where two existing holes give it. |
| Holes In | `holes_in` | *This Occurrence Only* or *All Occurrences*, only where the preview's `holes_in` is not null: a component placed more than once that is not linked. |

- **The click** snaps to holes that are there and to the face's middle (the
  model's `at.snap`), else to the face's vertices, circle centers and the
  middles of its edges, as Place On of the other commands
  (`cmd::snapOnFace`). Distances that no snap gives are rounded by the
  zoom's step (`cmd::clickStep`).
- **Another reference:** a click on a straight edge of the same body
  replaces the reference it runs with most nearly, a pick in a Reference row
  that one (`measureFromEdge`). The component stays where it is. The model
  measures its distances anew and says which reference the edge is
  (`build_mount_preview`'s `measure_from`, mitcad#7709).
- **Handles:** each distance a dimension with its value box, the angle a
  ring, placed by the shown preview's report (`withPreviewManipulator`,
  `on_face`'s `at`, `ways`, `distances` and `frame`).
- **Slot nut** is not offered on a face.

## The preview

- Before Place On is clicked the pointer only highlights the face that a click
  would take; the component goes to it by the click.
- The mount's holes are numbered; holes of the face that the component fits
  are marked with their diameters.
- Each hole in words, for one that is there *Hole 1: existing hole, M5
  thread*, then whose the holes are (`holes_note`), then the warnings. A size
  has a nonbreaking space before its unit (`unitsJoined`): *existing hole,
  Ø5.5 mm*.
- **A mount hole off the face** (`blocked`) is the inspection's error, so OK
  is off, and its notice names the holes as places. The component stays
  drawn. `CommandSession::acceptInspection` takes the places of an error's
  notices too, so that the pointer over the message shows them.
- Logged `Mount Component: on a flat face, measured from <what>: <distance
  1>, <distance 2>; <n> place(s) on holes` at a click and `Inspect Mount
  Component: mount <name> on a face of <target>, edges 30 40, angle 0: drill
  M5, …` for each preview, with `; machined in the assembly` for holes made
  there. The line of a profile's side is as it was.

## Around it

- A double-click on the component, its joint, a hole, a point or the
  assembly's construction plane of the mount opens it (`editsMade`).
- The mount's list in the Timeline names that plane *Plane: …*.
- Edit Joint keeps the joint's `place` while origin B's face stays.

Code: `app/commands/BuildMountCommand.cpp`, `app/commands/PlaceInputs.cpp`
(`snapOnFace`, `clickStep`, `referenceColor`),
`app/commands/JointCommands.cpp`, `app/framework/CommandSession.cpp`. Tests:
`tools/ui-build-mount-face-test.sh` (Linux), `app.ui-windows-build-mount-face`
and `app.ui-macos-build-mount-face`, with one script,
`tools/ui-scripts/build-mount-face.mitcad-ui`; its pictures in both layouts
and themes: `tools/ui-build-mount-face-look.sh`.
