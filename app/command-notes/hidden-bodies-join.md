<!-- SPDX-License-Identifier: MIT -->
# Hidden bodies stay out of a Join and an Intersect (mitcad#8054)

A new feature with Operation Join or Intersect and nothing picked under
Objects (Local Bodies in Extrude and Revolve) works on the bodies that the
view showed when the panel opened. Before, it took hidden bodies too, because
the model's empty `participants` mean every body.

- **The snapshot** (`app/framework/ShownTargets.hpp`): `CommandSession::start`
  calls `takeShownTargets` for a new feature of a command that has the shared
  rows (`operationInputs`), and `startNext` calls it again for the next one.
  It sorts the active component's bodies, without mesh bodies, into shown and
  hidden by the `instances` query with `shown`: light bulbs, those of the
  components above, the folders, View › Show and Isolate. A body placed
  several times is shown when one of its places is.
- **Taken again** (`CommandSession::takeTargetsAgain`) in two cases while the
  panel is open: another component is activated (the face picked under
  Gear's Place On, `Activate Lid` beside a refusal: `runOutsideRange`), as
  the feature then works on that component's bodies; and every body was
  hidden, so that a light bulb helps. Otherwise a light bulb changes nothing.
- **The definition**: `addOperation` writes the shown bodies as
  `participants` while one is hidden, so the result stays when visibility
  changes later. With nothing hidden it writes none, as before. Thicken
  leaves its surfaces out of the list, and Boundary Fill with Remove Tools
  its tools (`addOperation`'s `used`).
- **All hidden**: the panel asks to show a body or to pick one, and OK waits
  (`CommandSession::buildDefinition`). An empty list would mean every body.
  Before it refuses, it takes the snapshot again, and `visibilityChanged`
  asks for the preview again after each light bulb.
- **The row**: the chip and its list say `All shown bodies` instead of `All
  eligible bodies` while a hidden body is left out.
- **Unchanged**: a Cut and its targets, the automatic operation, picked
  bodies (a hidden one too), the edit of a saved feature, and the empty
  `participants` of the model and the API. Rib, Web and Emboss have target
  rows of their own without an Operation, and still take every body.
- **Logs**: `Extrude: hidden bodies left out of the join: F1.b0` (`… of the
  intersection: …`), `Panel Extrude objects: All shown bodies`.

Tests: the unit test `shown_targets`, `ui-hidden-targets-join` and, for the
activation, `ui-activate-on-pick`.
