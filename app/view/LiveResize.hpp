// SPDX-License-Identifier: MIT
#pragma once

// A window resized live (mitcad#2967, GitHub mitcad/Mitcad#980): the view's
// drawn size changing in steps, as a dragged window edge, a maximize or a
// restore change it, until it rests.
//
// Why: Qt draws the view again inside every size step of the window
// (QOpenGLWidget::resizeEvent paints at once), and OCCT makes its
// multisampled framebuffers again at each new size (four samples: at
// 2560x1385 over 100 MB of graphics memory per step, which an integrated
// GPU takes from the system's memory). A dragged edge gives dozens of steps
// a second. On Windows with Intel UHD Graphics the newly shown part of the
// window was reported to stay black and MitCad to stop answering while it
// was resized or maximized. From 0.81.0 the view drew without multisampling
// there while the size changed; on Intel UHD/HD Graphics alone that left
// the window white, black or showing the Start page after the first resize
// (mitcad#2874), so every platform keeps its samples again
// (OcctViewer's kLiveResizeWithoutSamples); on Windows with Intel's driver
// that is none at all, also when Preferences asks for some (mitcad#7299,
// view/ViewportSamples.hpp). Once the size has rested for
// kLiveResizeRestMs the log says what the resize cost, so that a report's
// log tells a slow or stalled frame from a lost one:
//
//   View resize: 6 size step(s) in 412 ms, 6 frame(s) with 4 sample(s), the
//   slowest 23.40 ms; drawn again at 1384x700 with 4 sample(s) in 9.10 ms,
//   the view's size
//
// Pure: OcctViewer::paintView feeds it the times.

#include <optional>

#include <QSize>
#include <QString>

namespace mitcad {

// How long the drawn size keeps still before a resize counts as over.
constexpr int kLiveResizeRestMs = 200;

// The view's samples while a resize lasts: none when `windows` asks for it
// (mitcad#2967; no platform does since mitcad#2874), else the configured
// ones.
constexpr int liveResizeSamples(int configured, bool windows) {
  return windows ? 0 : configured;
}

class LiveResize {
public:
  struct Summary {
    int steps = 0;          // size steps drawn
    long long lastedMs = 0; // from the first step to the last
    int frames = 0;         // frames drawn while it lasted
    double slowestMs = 0.0; // the slowest of them
  };

  // The drawn size changed at `now` (ms): true when this begins a resize.
  bool step(long long now) {
    const bool began = !m_live;
    if (began) {
      m_summary = Summary();
      m_first = now;
      m_live = true;
    }
    ++m_summary.steps;
    m_summary.lastedMs = now - m_first;
    return began;
  }

  // A frame drawn while the resize lasts, `ms` long.
  void frameDrawn(double ms) {
    if (!m_live) {
      return;
    }
    ++m_summary.frames;
    if (ms > m_summary.slowestMs) {
      m_summary.slowestMs = ms;
    }
  }

  bool live() const { return m_live; }

  // The size rested: the resize is over, with what it cost; nothing when
  // none was under way.
  std::optional<Summary> rest() {
    if (!m_live) {
      return std::nullopt;
    }
    m_live = false;
    return m_summary;
  }

  // The view hidden or gone: no summary.
  void cancel() { m_live = false; }

private:
  bool m_live = false;
  long long m_first = 0;
  Summary m_summary;
};

// The log's line as a resize begins, `from` one size `to` another: with
// which samples the view draws until the size rests. Logged at once, so that
// the log a user sends shows a resize that never ended (a frame that stalled
// in the driver).
inline QString liveResizeBeganLine(QSize from, QSize to, int liveSamples) {
  return QStringLiteral("View resize: began from %1x%2 to %3x%4, drawn with %5 sample(s) until the size rests")
      .arg(from.width())
      .arg(from.height())
      .arg(to.width())
      .arg(to.height())
      .arg(liveSamples);
}

// The log's line once the view was drawn again after a resize: `drawn` the
// size OCCT drew at, `device` the view's size in device pixels.
inline QString liveResizeLine(const LiveResize::Summary& summary, int liveSamples, QSize drawn, int samples,
                              double redrawMs, QSize device) {
  return QStringLiteral("View resize: %1 size step(s) in %2 ms, %3 frame(s) with %4 sample(s), the slowest %5 ms; "
                        "drawn again at %6x%7 with %8 sample(s) in %9 ms, %10")
      .arg(summary.steps)
      .arg(summary.lastedMs)
      .arg(summary.frames)
      .arg(liveSamples)
      .arg(summary.slowestMs, 0, 'f', 2)
      .arg(drawn.width())
      .arg(drawn.height())
      .arg(samples)
      .arg(redrawMs, 0, 'f', 2)
      .arg(drawn == device ? QStringLiteral("the view's size")
                           : QStringLiteral("not the view's size %1x%2").arg(device.width()).arg(device.height()));
}

} // namespace mitcad
