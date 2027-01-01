// SPDX-License-Identifier: MIT
#pragma once

// The numbers of the 3D view's frame rate line (mitcad#7962,
// view/FrameRateLine.hpp): "58 fps · 17.2 ms · MitCad 6.4 ms", the frame
// rate, the average time from one frame's beginning to the next one's, and
// the average time MitCad itself spent drawing a frame.
//
// While the view moves they cover about the last second and change at most
// four times a second. A motion that ended leaves the averages of the whole
// of it, whose frame rate is its NavigationTiming's: the one of the log's
// "View navigation timing:" line, from the same frames.
//
// A motion's first frame counts neither as a frame nor as MitCad's time: what
// came before it was a rest. The last second begins anew after a wait of more
// than a second that MitCad did not draw for (a button held still).
//
// Pure; read by the unit test navigationTimingTests.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <deque>
#include <optional>
#include <vector>

#include <QPointF>
#include <QRectF>
#include <QSizeF>

#include "NavigationTiming.hpp"

namespace mitcad {

struct FrameRate {
  double framesPerSecond = 0.0;
  double frameMs = 0.0; // from a frame's beginning to the next one's
  double drawMs = 0.0;  // MitCad's own part of it
};

class FrameRateMeter {
public:
  static constexpr double kWindowMs = 1000.0;
  static constexpr double kChangeMs = 250.0;

  // A motion began. The numbers of the one before stay until it has its own.
  void start() {
    m_recent.clear();
    m_first = true;
    m_drawMs = 0.0;
    m_draws = 0;
  }

  // A frame of the motion began at `beganMs` and took `drawMs` to draw.
  void frame(double beganMs, double drawMs) {
    if (!std::isfinite(beganMs) || !std::isfinite(drawMs)) {
      return;
    }
    if (m_first) {
      m_first = false;
      m_changedMs = beganMs; // the first numbers cover a change's time
    } else {
      m_drawMs += drawMs;
      ++m_draws;
    }
    if (!m_recent.empty()) {
      const Frame& last = m_recent.back();
      const double waited = beganMs - last.beganMs;
      if (waited < 0.0 || (waited > kWindowMs && last.drawMs < 0.5 * waited)) {
        m_recent.clear();
      }
    }
    m_recent.push_back({beganMs, drawMs});
    // About a second, and two frames of a view that draws none in a second.
    while (m_recent.size() > 2 && beganMs - m_recent[1].beganMs >= kWindowMs) {
      m_recent.pop_front();
    }
  }

  // The last second's numbers; none before its second frame.
  std::optional<FrameRate> lastSecond() const {
    if (m_recent.size() < 2) {
      return std::nullopt;
    }
    const double lasted = m_recent.back().beganMs - m_recent.front().beganMs;
    if (lasted <= 0.0) {
      return std::nullopt;
    }
    const double count = static_cast<double>(m_recent.size() - 1);
    double draw = 0.0;
    for (std::size_t i = 1; i < m_recent.size(); ++i) {
      draw += m_recent[i].drawMs;
    }
    return FrameRate{count * 1000.0 / lasted, lasted / count, draw / count};
  }

  // Before a frame of the motion is drawn: the last second's numbers become
  // the shown ones, unless they changed less than kChangeMs ago.
  void follow(double nowMs) {
    if (m_first || nowMs - m_changedMs < kChangeMs) {
      return;
    }
    if (const std::optional<FrameRate> now = lastSecond()) {
      m_shown = now;
      m_changedMs = nowMs;
    }
  }

  // The motion ended, its frames timed by `timing`: the averages of the whole
  // of it. A single frame has none, and the numbers before it stay.
  void end(const NavigationTiming& timing) {
    if (const double rate = timing.framesPerSecond(); rate > 0.0 && m_draws > 0) {
      m_shown = FrameRate{rate, 1000.0 / rate, m_drawMs / m_draws};
    }
    m_recent.clear();
    m_first = true;
  }

  // What the line shows; nothing before the first motion.
  const std::optional<FrameRate>& shown() const { return m_shown; }

private:
  struct Frame {
    double beganMs = 0.0;
    double drawMs = 0.0;
  };
  std::deque<Frame> m_recent;
  bool m_first = true;
  double m_drawMs = 0.0; // of every frame of the motion after its first
  int m_draws = 0;
  double m_changedMs = 0.0;
  std::optional<FrameRate> m_shown;
};

// The top left corner of the line, `size` large, in the upper left corner of
// `free`, `margin` from its edges and `gap` from the boxes `keepOff`: right of
// one in its way, and where the row has no room left, below it. Nothing where
// it fits nowhere.
inline std::optional<QPointF> frameRatePlace(const QSizeF& size, const QRectF& free,
                                             const std::vector<QRectF>& keepOff, double margin, double gap) {
  const QRectF room = free.adjusted(margin, margin, -margin, -margin);
  QRectF box(room.topLeft(), size);
  double below = room.bottom();
  // Each step passes a box to its right or begins a lower row.
  for (std::size_t step = 0; step <= 4 * (keepOff.size() + 1); ++step) {
    if (box.right() > room.right() || box.bottom() > room.bottom()) {
      if (box.bottom() > room.bottom() || below >= room.bottom()) {
        return std::nullopt;
      }
      box.moveTopLeft(QPointF(room.left(), below));
      below = room.bottom();
      continue;
    }
    const QRectF around = box.adjusted(-gap, -gap, gap, gap);
    const auto hit = std::find_if(keepOff.begin(), keepOff.end(),
                                  [&around](const QRectF& other) { return other.intersects(around); });
    if (hit == keepOff.end()) {
      return box.topLeft();
    }
    below = std::min(below, hit->bottom() + gap + 1.0);
    box.moveLeft(hit->right() + gap + 1.0);
  }
  return std::nullopt;
}

} // namespace mitcad
