<!-- SPDX-License-Identifier: MIT -->
# Lighter frames while the camera of a large view moves (mitcad#7385)

An assembly of about 850 parts orbited at 10 frames per second on a small
graphics card (MitCad Cloud report 2616), with 70 to 100 ms spent drawing a
frame. A frame at rest takes four passes over the bodies, two of the faces
and two of the edges, and five copies of the depth buffer
(`app/view/BodyStencil.hpp`); instanced copies take them too.

While the camera of such a view moves, a frame takes less:

- **One pass**: each body's faces and edges are drawn once, without the depth
  copies. An edge just behind a thin plate may show through it then, as it
  does without a stencil buffer.
- **Without edges**: the faces alone, where one pass is still slow. The
  selection keeps its lines. The two paper Wireframe styles keep their edges.

Nothing is meshed, displayed or removed for it, so neither the start nor the
end of a motion rebuilds anything. The samples (Anti-aliasing) stay too: new
ones would make the view's framebuffers anew at both ends.

- **When** (`app/view/MotionRelief.hpp`): two full frames in a row took over
  30 ms each and drew at least 100 bodies. A frame's cost is its redraw and
  what its presentation took beyond one refresh of the screen. Two lighter
  frames over 30 ms leave the edges out. Two fast full frames in a row, or
  fewer than 100 bodies in sight, end it. The next motion starts as the last
  one ended, from its first frame. No setting is changed or saved.
- **Which frames**: those of a navigation (`ViewNavigation::movingAt`) whose
  camera moved since the last whole frame. A drag that selects or edits moves
  no camera and is drawn in full; so are View › Turntable's turn, exports and
  snapshots.
- **The full picture** comes with the first frame after the motion: the
  release, the end of a wheel burst's quiet time, a canceled gesture, the
  view shown again after another tab. A drag that pauses for 250 ms with its
  button held is drawn in full as well.
- **A wheel step whose frame takes longer than the quiet time**: the quiet
  time counts from that frame's end, so the step is a navigation of its own
  and its full picture comes too (mitcad#8048).

Log lines (debug), after a navigation's `View navigation timing:`:

- `View navigation cost: 3 full frame(s), 96.1 ms each (events 1.0, redraw
  60.1, presenting 35.0), 3560 body draws; 58 lighter frame(s), 28.0 ms each
  (events 1.0, redraw 17.0, presenting 10.0), 890 body draws, 40 without
  edges`: the averages of its frames of the whole scene. Presenting is what
  follows the drawing until Qt has presented the frame; a body draw is one
  pass of one body's faces or edges.
- `View drawn in full after its motion: 96.0 ms, 120.3 ms after the last
  lighter frame`.

`MITCAD_VIEWPORT_MOTION` (`full`, `one-pass`, `no-edges`) fixes the look of
the moving frames, to compare them on one machine.

Tests: app.unit `navigationTimingTests` and `viewNavigationTests`,
`tools/ui-motion-relief-test.sh`, and on the reported assembly
`tools/ui-motion-relief-reported-test.sh`.
