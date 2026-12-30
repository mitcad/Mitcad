<!-- SPDX-License-Identifier: MIT -->
# Mount Component: a copy from the edit of a mount (mitcad#7314)

**Shift + click on Mount** in the edit of a mount leaves the mount as it is
and turns the panel into a new mount of the same component, with the
settings the panel shows. The next Place On is the copy's. Enter and a
plain Mount edit in place as before, and Shift + click on a side applies
that pick as before.

- **`CommandDef::editCopy`** (for an `apply` panel with `okAgain`,
  `okAgainKeepsPanel` and `editInPlace`): `offered` (whether this edit
  offers it), `begin` (takes what binds the inputs to the edited feature
  out of them; changes nothing in the design) and `tooltip` (OK's in the
  edit). Without `begin` an edit's Shift + click is a plain OK, as in every
  other command. Mount Component offers it for a mount on a profile, not
  for a shaft in a hole.
- **The session** (`CommandSession::copyEdited`, from `commitAgain`)
  changes no model state: an edit in place rolled nothing back. It drops
  the edited feature, a name typed for it and what the preview left out of
  the view, calls `begin` and starts the next one as after a Shift + OK
  (`startNext`). `CommandPresenter::editBecameNew` gives OK the new mount's
  tooltip; the signal `CommandSession::editBecameNew` lets the main window
  end the edited feature's annotations. A model that is still computing is
  waited for, as OK does.
- **Kept and dropped** (`copyMount`): the record it edits (`kEdit`), with
  the saved target and side frame, Place On and what a mount on a flat face
  is measured from (`clearFacePlace`) go. The component with
  its setup, Offset, Across, Rotate, Flip, Angle, Count, Spacing, the holes
  and the screws stay. From, Hole and a flat face's distances follow the
  click, as for any new mount.
- **Mount** then runs the new mount's commands (`build_mount` with `copy`,
  then `build_mount_edit` with `repeat` and `hardware`), so a set is copied
  whole, as a set of its own. The mounted component stays drawn while the
  ghost is the copy. A copy with screws or a Count is two undo steps, as a
  new mount is.
- **Never picked through a face in front**: a profile's end is a flat face
  like any other ([mount-on-a-face.md](mount-on-a-face.md), mitcad#6892),
  so a click there is on the end, not on a side out of sight behind it. A
  round face is refused with `Click a flat face.`, and the hover marks
  nothing there (`InputDef::refusedFaceHides`): Shift + click would mount
  at once on what lies behind.
- **The record's library screw** is found again in a fresh process:
  `loadMount` reads the screws with `refreshScrews`, as a new mount does.
  The panel sends it by its source in the design (`screw_part`
  `{"source": "S2"}`), and the model takes such a source also when its
  library gives it no `build` block (`fastener_source` in
  core/model-build): before, the edit and any further mount with a screw
  the design held already were refused.
- **Logged:** `Mount Component: Shift+click on OK in the edit, a copy after
  it`, `Mount Component: a copy of <uid> next, <n> along the side`, `Mount
  Component: the edit of <feature> left as it was, a copy of it next`.

Code: `app/commands/BuildMountCommand.cpp` (`copyMount`, `loadMount`),
`app/framework/Command.hpp` (`EditCopy`), `app/framework/CommandSession.cpp`,
`app/framework/CommandPanel.cpp` (`okToolTip`).

Tests: `tools/ui-scripts/build-mount-copy.mitcad-ui`, run Docked and then
Floating (`tools/ui-build-mount-copy-test.sh`): the
mount opened by its hole, its joint, its component and its Timeline cell; a
missing side, an end face too small for the holes and Esc change nothing;
one bracket copied twice
and a set of three with its screws; the copy edited and undone, the source
unchanged. The model's part:
`a_repeated_set_is_copied_to_another_profile_and_the_source_stays`,
`a_mount_takes_the_screw_the_design_holds_by_its_source` and
`shift_mount_mounts_a_new_copy_on_each_next_side`
(core/model-tests/build-frames).
