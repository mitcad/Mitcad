<!-- SPDX-License-Identifier: MIT -->
# The 3D view's frame rate line (mitcad#7962)

Preferences › Diagnostics › **Show frame rate** (`diagnostics/showFrameRate`,
off by default, exported and synced as the debug log's setting is) shows
`58 fps · 17.2 ms · MitCad 6.4 ms` in every open 3D view: the frame rate, the
average time from one frame to the next, and the average time MitCad itself
spent drawing one. Every view has its own numbers.

- **The numbers** (`app/view/FrameRate.hpp`): while the view moves, those of
  about the last second, changed at most four times a second. After the
  motion, the averages of the whole of it until the next one; the frame rate
  is then the one of the log's `View navigation timing:` line, from the same
  frames. `– fps` before the first motion. A motion's first frame does not
  count, and a single frame leaves the numbers as they are. A frame rate under
  10 has a decimal.
- **What counts as a motion**: a navigation (`ViewNavigation`) that moves the
  camera or the model, not a click; and in a still
  view the frames before which the model moved (`OcctViewer::noteModelMoves`):
  a drag's or a playback's poses, a simulation's animation, Simulate's tool, a
  test flight, a sheet's folding. It ends when the model has not moved for a
  second.
- **A button held still during a navigation**: the last second's numbers begin
  anew after it. The averages of the whole navigation have the wait in them,
  as the log's line does.
- **The line** (`app/view/FrameRateLine.hpp`) is a card of the view's labels
  (`ViewCard`, `drawViewCard`), about 200 x 20 pixels, which OCCT draws with
  the view's own frames. It is painted and uploaded only when its text or its
  look changes. There is no widget over the view and no picture of the view's
  size. It asks for one frame when a motion has ended, and for one when what
  floats over the view moved over its place.
- **Its place**: the upper left corner of the free area
  (`OcctViewer::freeArea`), right of or below the orientation cube, a card or a
  sketch's badge there. Without room it is not drawn.
- **Pictures**: `OcctViewer::snapshot` and `closeUpPicture` leave it out, and
  so does `OcctViewer::grabPicture`, the view's frame for a thumbnail, a
  comment, an assistant or `--screenshot`. A picture of the window has it.

Log lines (debug), while nothing moves:

- `View frame rate line: 58 fps · 17.2 ms · MitCad 6.4 ms at 312,62 214x21`:
  its text, and its corner and size in the view, when they changed.
- `View frame rate line: no room`, `View frame rate line: off`.

Test driver: `save-view-picture <png>` saves `grabPicture()`.

Tests: app.unit `navigationTimingTests`, `tools/ui-frame-rate-test.sh`.
