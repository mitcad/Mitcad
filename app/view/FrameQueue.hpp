// SPDX-License-Identifier: MIT
#pragma once

// How far the graphics card may lag behind the pointer (mitcad#8159, GitHub
// mitcad/Mitcad#2161). Drawing a frame only hands its commands to the driver,
// which takes several frames ahead of a card that is slower than the window's
// thread: each of them shows the pointer where it was when it was handed over,
// so an orbit on a slow card went on through old directions after the pointer
// had turned back or let go.
//
// The view sets a fence after each frame and asks here once Qt has presented
// it. While the card keeps up nothing waits, and drawing and card overlap as
// before. Once it was found a whole frame behind, the view waits for each
// frame it presented before it takes the input of the next one, until the
// card is no longer the slower of the two.
//
// Pure, so that the unit test (tests/navigation_timing.cpp) checks it from
// given times; OcctViewer::waitForCard asks it.

namespace mitcad {

class FrameQueue {
public:
  // A frame was presented. `earlierDone`: the card had finished the frame
  // before it by then. Whether to wait for the presented one too.
  bool waits(bool earlierDone) {
    if (!earlierDone) {
      m_behind = true;
    }
    return m_behind;
  }
  // That wait took `waitedMs`, and the window's thread `drawMs` to draw the
  // frame: a card that needs less than that follows without waits.
  void waited(double waitedMs, double drawMs) {
    if (waitedMs < drawMs) {
      m_behind = false;
    }
  }
  // Whether the card is the slower one.
  bool behind() const { return m_behind; }

private:
  bool m_behind = false;
};

} // namespace mitcad
