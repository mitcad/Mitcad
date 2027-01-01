<!-- SPDX-License-Identifier: MIT -->
# Frames that follow the pointer (mitcad#8159, GitHub mitcad/Mitcad#2161)

What the view shows is no older than the pointer moves allow, also where its
frames are slow or the moves come faster than they are shown.

- **The graphics card's queue** (`app/view/FrameQueue.hpp`,
  `OcctViewer::waitForCard`; Linux and macOS). Drawing a frame only hands it
  to the driver, which takes several ahead of a slow card, each with an older
  place of the pointer. The view sets a fence after each frame. Once the card
  is found a whole frame behind as a frame is presented, the view waits for
  each presented frame before it takes the next input, until the card needs
  less time than the window's thread. A card that keeps up is never waited
  for.
- **What a frame cost** (`MotionRelief::cost`): with its redraw and
  presentation, reading it back from the view's own EGL context (Qt on GLX)
  and the wait for the card. The `presenting` part of `View navigation cost:`
  holds them too. A slow view of any size is lighter while its camera moves;
  one of fewer than 100 bodies keeps its edges
  ([lighter frames](lighter-frames-in-motion.md)).
- **A sketch's drag** (`SketchController::applyDrag`): the next step starts
  once a frame has shown the last one (`SketchViewSignals::framePresented`),
  or after 50 ms in a view that shows none. The release applies the last
  place at once.
- **A sketch tool's moves and a drag's snaps**
  (`SketchController::holdsMove`): once the moves since the last frame took
  4 ms, only the newest of those waiting in the queue is worked out. A press,
  a release, a key or the pointer leaving takes a waiting move first. So does
  the window's next paint (`SketchController::beforeFrame`), which also starts
  a drag's step that is due, so that the frame shows both.

`MITCAD_TEST_FRAME_HOLD_MS` holds every presented frame back by so many
milliseconds. The test step `pointer-frames` (`TestDriverPointerFrames.cpp`)
sends 1200 moves in 1.2 seconds, there and half the way back, and compares each
presented frame with the moves sent. It logs the median time between presented
frames. `tools/ui-sketch-frame-rate-test.sh` compares the middle one of three
orbits before, in and after sketch mode (mitcad#8170), and sets
`MITCAD_TEST_FRAME_HOLD_MS` for its last orbits (`set-env`; it is read at each
frame) to show that a slowdown after sketch mode is told.

Tests: app.unit `navigationTimingTests`, `tools/ui-pointer-frames-test.sh`,
`tools/ui-macos-pointer-frames-test.sh`. None of them tells how fast a graphics
card or a compositor is.
