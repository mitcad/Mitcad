<!-- SPDX-License-Identifier: MIT -->
# Profile: Include Existing Profiles (mitcad#7751)

Cloud report #2682: uprights placed one after another on a rail that was
there already took no notice of Corners, for a placing joined only the lines
picked together. **Include Existing Profiles** (`lines_existing`, below
Corners, shown with Method *Along sketch lines*, off by default) sends
`existing` in `build_place`'s `lines`, in the preview and in Place alike; the
model's side is *Joining profiles placed earlier* in
`core/model-api/src/reference/build.md`.

- **The panel** (`describeExisting`, `app/commands/BuildCommands.cpp`) counts
  the new profiles as before and lists apart the existing ones that change,
  each with its new length and its length now, or as cut; then how many are
  met and stay as they are, and how many lines of a whole sketch or a chain
  were left out. With no existing profile there it says that no joint with one
  is possible.
- **The reasons** for those not joined (mitcad#7888) are the panel's warning
  message: the preview's `lines.notices` in `Inspection::notices`, each with
  its profiles' occurrences as places, so the pointer over the message
  highlights them in the view. Place's warning in the message band has the
  same places. A reason that several profiles share is one line.
- **The longest length**: a part is never built past its `build.length`
  limits, so an existing profile whose corner would take it there is not
  joined at that end (`Earlier::hold_outside`, `line_join.rs`), in the
  preview and in Place alike. The reported design is such a case: its rail
  has the tube's longest length.
- **The view**: the preview's shape has the existing profiles that change as
  they will be, and `Inspection::hides` leaves them out where they are now;
  markers *Existing: ... mm* and *Runs through* stand on them. Turning the
  option off, Close and Place show them again. The bodies are drawn from
  their component as placed: machining a profile got afterwards is not in the
  preview, and is there again after it.
- **Log lines** (for UI tests): with the option on, `Inspect Profile: along
  sketch lines: ...` ends in `; existing: <n> changed (<was> to <length>
  mm, ...), <n> as they are, <n> line(s) left out` and, for reasons, `; not
  joined: ...`; a joint's member that runs through is `through an existing
  one`; Place's line adds `, joined to <n> existing`. With it off the lines
  are as they were.
- **The sketch** hides with each Place that uses it, as with any feature
  (*Hide a sketch when a feature uses it*): its eye shows it again with the
  panel open, an undo step of its own, or its Browser row is picked whole.
- **Tests**: `ui-build-line-join` and its Docked twin
  (`tools/ui-scripts/build-line-join.mitcad-ui`), the model's in the
  reference.
