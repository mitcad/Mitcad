// SPDX-License-Identifier: MIT
#pragma once

// A navigation's frames timed (mitcad#2967, GitHub mitcad/Mitcad#980): an
// orbit, a pan or a zoom of the 3D view, from its start to its end
// (view/ViewNavigation.hpp), logged as it ends next to the "View
// navigation:" line:
//
//   View navigation timing: orbit, 24 frame(s) in 0.70 s, 32.9 fps,
//   longest frame 48.1 ms, slowest draw 12.30 ms, at 2560x1385 with 0
//   sample(s)
//
// Why: a report of a view that is slow to orbit or pan even when it shows
// nothing (an integrated GPU drawing a large window) needs the frame rate
// and where the time goes on the reporter's own hardware, before and after
// a change, from the debug log alone. The frame rate and the longest frame
// are the times between the frames' beginnings, which include what the
// driver and Qt's composition of the window held the next frame back by;
// the slowest draw is the longest time MitCad itself spent drawing one
// frame (its events, the scene and its overlays handed to the driver). A
// long frame with a short draw points at the driver or the composition, a
// long draw at the scene. The view's drawn size and samples say what each
// frame filled.
//
// What its frames of the whole scene cost (mitcad#7385), those drawn in full
// apart from the lighter ones of a slow large view (view/MotionRelief.hpp),
// each kind's average frame:
//
//   View navigation cost: 3 full frame(s), 96.1 ms each (events 1.0, redraw
//   60.1, presenting 35.0), 3560 body draws; 58 lighter frame(s), 28.0 ms
//   each (events 1.0, redraw 17.0, presenting 10.0), 890 body draws, 40
//   without edges
//
// Presenting is what follows the drawing until Qt has presented the frame:
// the driver's queue, Qt's composition and the wait for the screen's
// refresh. A body draw is one pass of one body's faces or edges.
//
// Where the context has a timer query (view/FrameGpuTimer.hpp, mitcad#8168),
// the graphics card's time follows: "presenting 68.1; GPU 61.0". It is the
// card's work on the redraw, OCCT's resolve of the samples included, without
// Qt's composition: the average of the frames whose time was known as the
// navigation ended. The card works while the frame is handed over and while
// it is presented, so that time lies within the others and is not added to
// them. A long presenting with a short GPU time points at the composition or
// the wait for the screen, one with a long GPU time at what the frame draws.
// Without a time the line says why (W-760): "presenting 68.1; GPU unknown: the
// driver's timer query has no clock".
//
// Pure; OcctViewer::paintView feeds it.

#include <algorithm>
#include <array>
#include <cmath>

#include <QSize>
#include <QString>
#include <QStringList>

#include "MotionRelief.hpp"

namespace mitcad {

class NavigationTiming {
public:
  // What moved the camera in a frame; a frame of none of them (a wheel
  // step, a key, a 3D mouse, the last frame after a release) adds no name.
  enum Kind : unsigned {
    None = 0u,
    Orbit = 1u,
    Pan = 2u,
    Zoom = 4u,
    Animation = 8u,
    Turntable = 16u,
  };

  // A navigation began: nothing counted yet.
  void start() { *this = NavigationTiming(); }

  // A frame of the navigation began at `beganMs` (the view's clock, ms),
  // took `drawMs` to draw, and showed the camera moved by `kind`.
  void frame(double beganMs, double drawMs, unsigned kind) {
    if (!std::isfinite(beganMs)) {
      return;
    }
    if (m_frames > 0) {
      const double interval = beganMs - m_lastBeganMs;
      if (interval >= 0.0) {
        m_lastedMs += interval;
        m_longestMs = std::max(m_longestMs, interval);
      }
    }
    m_lastBeganMs = beganMs;
    ++m_frames;
    if (std::isfinite(drawMs)) {
      m_slowestDrawMs = std::max(m_slowestDrawMs, drawMs);
    }
    m_kinds |= kind;
  }

  // The frame drew the whole scene with `look`: the time of its events and
  // of its redraw (ms), and the passes of bodies it drew.
  void cost(MotionLook look, double eventsMs, double redrawMs, int bodyDraws) {
    m_last = look == MotionLook::Full ? 0 : 1;
    Cost& cost = m_costs[static_cast<std::size_t>(m_last)];
    ++cost.frames;
    cost.eventsMs += eventsMs;
    cost.redrawMs += redrawMs;
    cost.bodyDraws += bodyDraws;
    m_withoutEdges += look == MotionLook::NoEdges ? 1 : 0;
  }
  // That frame was presented so long after it was drawn.
  void presented(double ms) {
    if (m_last < 0) {
      return;
    }
    Cost& cost = m_costs[static_cast<std::size_t>(m_last)];
    ++cost.presented;
    cost.presentMs += ms;
    m_last = -1;
  }
  // The graphics card worked `ms` on the redraw of a frame drawn with `look`
  // (view/FrameGpuTimer.hpp): told frames later, or never.
  void gpu(MotionLook look, double ms) {
    Cost& cost = m_costs[look == MotionLook::Full ? 0 : 1];
    ++cost.measured;
    cost.gpuMs += ms;
  }
  int lighterFrames() const { return m_costs[1].frames; }

  // The costs' line; empty for a navigation that drew no whole scene.
  // `gpuUnknown`: why frames without the card's time have none.
  QString costLine(const QString& gpuUnknown = QString()) const {
    QStringList parts;
    for (std::size_t i = 0; i < m_costs.size(); ++i) {
      const Cost& cost = m_costs[i];
      if (cost.frames == 0) {
        continue;
      }
      const double events = cost.eventsMs / cost.frames;
      const double redraw = cost.redrawMs / cost.frames;
      const double present = cost.presented > 0 ? cost.presentMs / cost.presented : 0.0;
      QString gpu;
      if (cost.measured > 0) {
        gpu = QStringLiteral("; GPU %1").arg(cost.gpuMs / cost.measured, 0, 'f', 1);
      } else if (!gpuUnknown.isEmpty()) {
        gpu = QStringLiteral("; GPU unknown: %1").arg(gpuUnknown);
      }
      QString part = QStringLiteral("%1 %2 frame(s), %3 ms each (events %4, redraw %5, presenting %6%7), %8 body draws")
                         .arg(cost.frames)
                         .arg(i == 0 ? QStringLiteral("full") : QStringLiteral("lighter"))
                         .arg(events + redraw + present, 0, 'f', 1)
                         .arg(events, 0, 'f', 1)
                         .arg(redraw, 0, 'f', 1)
                         .arg(present, 0, 'f', 1)
                         .arg(gpu)
                         .arg(cost.bodyDraws / cost.frames);
      if (i == 1) {
        part += QStringLiteral(", %1 without edges").arg(m_withoutEdges);
      }
      parts << part;
    }
    return parts.isEmpty() ? QString()
                           : QStringLiteral("View navigation cost: ") + parts.join(QStringLiteral("; "));
  }

  int frames() const { return m_frames; }
  // From the first frame's beginning to the last one's (ms).
  double lastedMs() const { return m_lastedMs; }
  // The longest time between two frames' beginnings (ms).
  double longestMs() const { return m_longestMs; }
  double slowestDrawMs() const { return m_slowestDrawMs; }
  unsigned kinds() const { return m_kinds; }
  // Frames per second over the navigation (0 for fewer than two frames).
  double framesPerSecond() const {
    return m_frames > 1 && m_lastedMs > 0.0 ? (m_frames - 1) * 1000.0 / m_lastedMs : 0.0;
  }

  // What moved the camera: "orbit", "orbit and pan", "pan, zoom and
  // animation"; "wheel or other steps" when no frame named one.
  QString kindsText() const {
    QStringList names;
    if ((m_kinds & Orbit) != 0u) names << QStringLiteral("orbit");
    if ((m_kinds & Pan) != 0u) names << QStringLiteral("pan");
    if ((m_kinds & Zoom) != 0u) names << QStringLiteral("zoom");
    if ((m_kinds & Animation) != 0u) names << QStringLiteral("animation");
    if ((m_kinds & Turntable) != 0u) names << QStringLiteral("turntable");
    if (names.isEmpty()) {
      return QStringLiteral("wheel or other steps");
    }
    if (names.size() == 1) {
      return names.front();
    }
    const QString last = names.takeLast();
    return names.join(QStringLiteral(", ")) + QStringLiteral(" and ") + last;
  }

  // The log's line (app/COMMANDS.md, "Logs that UI tests read"), with the
  // view's drawn size and samples; empty for a navigation without frames.
  QString line(QSize drawn, int samples) const {
    if (m_frames == 0) {
      return QString();
    }
    return QStringLiteral("View navigation timing: %1, %2 frame(s) in %3 s, %4 fps, longest frame %5 ms, "
                          "slowest draw %6 ms, at %7x%8 with %9 sample(s)")
        .arg(kindsText())
        .arg(m_frames)
        .arg(m_lastedMs / 1000.0, 0, 'f', 2)
        .arg(framesPerSecond(), 0, 'f', 1)
        .arg(m_longestMs, 0, 'f', 1)
        .arg(m_slowestDrawMs, 0, 'f', 2)
        .arg(drawn.width())
        .arg(drawn.height())
        .arg(samples);
  }

private:
  struct Cost {
    int frames = 0;
    int presented = 0;
    long long bodyDraws = 0;
    double eventsMs = 0.0;
    double redrawMs = 0.0;
    double presentMs = 0.0;
    int measured = 0; // frames whose time on the graphics card is known
    double gpuMs = 0.0;
  };
  std::array<Cost, 2> m_costs{}; // the full frames', the lighter ones'
  int m_last = -1;               // whose presentation is awaited
  int m_withoutEdges = 0;
  int m_frames = 0;
  double m_lastBeganMs = 0.0;
  double m_lastedMs = 0.0;
  double m_longestMs = 0.0;
  double m_slowestDrawMs = 0.0;
  unsigned m_kinds = None;
};

} // namespace mitcad
