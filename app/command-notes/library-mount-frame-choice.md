<!-- SPDX-License-Identifier: MIT -->
# Place Component: the mount frame that fits (mitcad#7310)

A component with several mount frames goes in by the one that fits the place
while **Mount Frame** is *Automatic*: a threaded end into a thread, a press
end onto a pipe. The model chooses ([The frame that
fits](../../core/model-api/src/reference/linked-designs.md#the-frame-that-fits));
the card asks for it, shows it and says why. `commands/MountCommands.cpp`:

- **Asking.** With *Automatic* the placement has `frame_choice` `fit` and no
  `frame` (`fieldsOf`). `size` is `by_hole` while the size of at least one
  frame follows the hole; the frames whose options a person set go into
  `size_kept` (`mountSizesKept` in `library/MountFrames`).
- **What can be clicked.** Place On takes what any of the component's frames
  takes (`takes`, `framesNow`), and the flat ring at the end of a pipe or a
  collar (`isRing`) for a component with a frame on an axis. A frame chosen
  by hand takes what it alone does, as before.
- **Nothing moves before the click.** Over a round face, a round edge, an
  axis or such a ring only the place is highlighted; the component goes
  there by the end that fits when it is clicked (owner, 28.12.2026;
  [Placing a component](../../docs/ui/view.md#placing-a-component)). Only a
  grid's and a board's cells have a preview under the pointer
  (`hoverPlacement`, mitcad#3997).
- **The card's lines.** `By its frame End B, into a hole: its thread fits
  G 1`, `By its frame End A, onto a shaft: its diameter fits`; without a
  reason when the frame was taken by its kind, is the first, or was chosen
  by hand (`frameText`). `Size by the round end's diameter: 22` (or
  `thread`) for a `hole` frame (`sizeText`). Mount Frame still reads
  *Automatic*.
- **The place shown.** When the component goes to the other side of what was
  clicked (`frame_choice.place`), that is highlighted, the hole's rim, and
  the clicked edge is not (`MountPart::shownElsewhere`,
  `InputDef::withDrawnPicks`).
- **By hand.** A frame chosen in Mount Frame stays for later picks.
  *Automatic* chosen again compares anew. Rotate, Offset and Flip work on
  the frame taken. Place sends the same fields as the preview, so that it
  places what was shown; each Shift + click compares anew.

Logged for UI tests: `Place Component frame: <frame> by thread <thread>`, `by diameter <mm>`, `by
kind` or `by first`, with `, at <item>` when the place is the other side of
the pick; the lines `Inspect
Place Component: …` and `Placed part …` have the frame and the size as
before.

Tests:

- `tools/ui-mount-frame-choice-test.sh` with
  `tools/ui-scripts/mount-frame-choice.mitcad-ui`;
- `tools/ui-mount-frame-choice-looks-test.sh`: the card by the thread and by
  the diameter, light and dark;
- `app/tests/mount_frames.cpp`: the frames whose size is kept.
