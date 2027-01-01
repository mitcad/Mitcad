// SPDX-License-Identifier: MIT
#pragma once

// Lighter frames while the camera of a slow 3D view moves
// (mitcad#7385, MitCad Cloud report 2616): an orbit of an assembly of 850
// parts ran at 10 frames per second, its frames' time spent handing the
// bodies to the graphics driver. A frame at rest draws every body's faces
// and edges twice and copies the depth buffer five times
// (view/BodyStencil.hpp). While the camera moves such a view draws them
// once, and without the bodies' edges where that is still slow; the frame
// after the motion is the full one again. Nothing is meshed, displayed or
// removed for it: the frame only leaves out passes.
//
// Which views: those whose last full frames were slow. A view of few bodies
// keeps its edges: what costs there is the copies of the depth buffer and the
// second pass over the view's pixels, on a small graphics card or a software
// renderer (mitcad#8159, GitHub mitcad/Mitcad#2161).
// It turns itself on and off; no setting is changed or saved.
//
// Pure, so that the unit test (tests/navigation_timing.cpp) checks it from
// given frames; OcctViewer::handleViewRedraw asks it for each frame.

#include <algorithm>
#include <cmath>
#include <optional>

namespace mitcad {

// What a frame of the whole scene draws of the bodies.
enum class MotionLook {
  Full,    // everything, as at rest
  OnePass, // each body's faces and edges once
  NoEdges, // each body's faces once
};

class MotionRelief {
public:
  // The fewest bodies drawn in a frame that make a large view; a smaller one
  // keeps its edges (mitcad#8159).
  static constexpr int kLargeView = 100;
  // A frame that takes longer is slow (ms): under 33 frames per second.
  static constexpr double kSlowMs = 30.0;
  // So many frames in a row decide, not one: a frame that also uploads new
  // bodies or makes a shader program is slow once.
  static constexpr int kFrames = 2;

  // What a frame cost (ms): its redraw, what Qt and the driver took to
  // present it beyond the wait for the screen's next refresh, and `cardMs`,
  // the waits for the graphics card (its frame read back from the view's own
  // context, or finished, view/FrameQueue.hpp), which no refresh is part of.
  static double cost(double redrawMs, double presentMs, double refreshMs, double cardMs = 0.0) {
    const double held = std::isfinite(presentMs) ? std::max(0.0, presentMs - refreshMs) : 0.0;
    return redrawMs + held + (std::isfinite(cardMs) ? std::max(0.0, cardMs) : 0.0);
  }

  // A diagnostic override (MITCAD_VIEWPORT_MOTION): this look for every
  // frame of a motion, whatever the view costs; none: decided here.
  void force(std::optional<MotionLook> look) { m_forced = look; }

  // The look of the frame about to be drawn: a lighter one only while the
  // user or an animation moves the camera (`moving`) and it did move since
  // the last frame (`cameraMoved`; a button held for a selection or an
  // editing drag moves none). `edgesCanGo`: the style shows the bodies
  // without their edges too.
  MotionLook look(bool moving, bool cameraMoved, bool edgesCanGo) const {
    if (!moving || !cameraMoved) {
      return MotionLook::Full;
    }
    const MotionLook wanted = m_forced.value_or(m_look);
    return wanted == MotionLook::NoEdges && !edgesCanGo ? MotionLook::OnePass : wanted;
  }

  // A frame of the whole scene was drawn with `look`: the view shows it
  // until the next one.
  void shown(MotionLook look) { m_owed = look != MotionLook::Full; }
  // Whether the view shows a lighter frame, so that a full one is owed.
  bool owed() const { return m_owed; }
  // Whether this frame has to draw the whole scene for it, though nothing
  // else asks for that.
  bool fullFrameDue(bool moving) const { return m_owed && !moving; }

  // What the frame drew (`bodies`: those in sight) and cost.
  void drawn(MotionLook look, int bodies, double costMs) {
    if (bodies <= 0) {
      m_look = MotionLook::Full; // nothing to draw lighter
      m_slow = 0;
      m_fast = 0;
      m_slowLighter = 0;
      return;
    }
    // Few bodies keep their edges: the passes over them are not the cost.
    const bool edgesCanGo = bodies >= kLargeView;
    if (!edgesCanGo && m_look == MotionLook::NoEdges) {
      m_look = MotionLook::OnePass;
      m_slowLighter = 0;
    }
    const bool slow = costMs > kSlowMs;
    if (look == MotionLook::Full) {
      m_slow = slow ? m_slow + 1 : 0;
      m_fast = slow ? 0 : m_fast + 1;
      if (m_slow >= kFrames && m_look == MotionLook::Full) {
        m_look = MotionLook::OnePass;
        m_slowLighter = 0;
      } else if (m_fast >= kFrames) {
        m_look = MotionLook::Full;
      }
      return;
    }
    m_slowLighter = slow ? m_slowLighter + 1 : 0;
    if (edgesCanGo && m_slowLighter >= kFrames && m_look == MotionLook::OnePass) {
      m_look = MotionLook::NoEdges;
    }
  }

private:
  std::optional<MotionLook> m_forced;
  MotionLook m_look = MotionLook::Full;
  bool m_owed = false;
  int m_slow = 0;        // full frames in a row
  int m_fast = 0;        // full frames in a row
  int m_slowLighter = 0; // lighter frames in a row
};

} // namespace mitcad
