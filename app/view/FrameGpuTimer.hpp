// SPDX-License-Identifier: MIT
#pragma once

// How long the graphics card works on a frame's redraw (mitcad#8168, GitHub
// mitcad/Mitcad#2176). The redraw's own time is what handing the frame to the
// driver took, and what follows it holds the card's work, Qt's composition
// and the wait for the screen together: a timer query round the redraw tells
// the card's part.
//
// Its result comes frames later. It is asked for without waiting, before the
// next frame and as the navigation ends (OcctViewer::readGpuTimes), and goes
// to NavigationTiming by the look of the frame it was measured on.
//
// The query names go with their context: a view attached to a new one takes a
// new timer (OcctViewer::attachGl). The functions come by name, so that the
// view's own EGL context, which Qt knows nothing of, works as Qt's does, and
// so that the unit test (tests/navigation_timing.cpp) gives its own.

#include <cstddef>
#include <cstdint>
#include <deque>
#include <optional>
#include <type_traits>
#include <vector>

#include <QLatin1String>
#include <QString>

#include "NavigationTiming.hpp"

namespace mitcad {

class FrameGpuTimer {
public:
  using Function = void (*)();

  // Measures nothing: a context without timer queries.
  FrameGpuTimer() = default;

  // The timer of the context that is current, which has OpenGL 3.3 or later.
  // `resolve` gives a function of OpenGL by its name, or null.
  template <typename Resolve> static FrameGpuTimer of(const Resolve& resolve) {
    FrameGpuTimer timer;
    const auto take = [&resolve, &timer](auto& function, const char* name) {
      function = reinterpret_cast<std::decay_t<decltype(function)>>(static_cast<Function>(resolve(name)));
      if (function == nullptr) {
        timer.m_unknown = QStringLiteral("the driver has no %1").arg(QLatin1String(name));
      }
      return function != nullptr;
    };
    if (take(timer.m_genQueries, "glGenQueries") && take(timer.m_beginQuery, "glBeginQuery") &&
        take(timer.m_endQuery, "glEndQuery") && take(timer.m_getQuery, "glGetQueryiv") &&
        take(timer.m_getAvailable, "glGetQueryObjectiv") && take(timer.m_getResult, "glGetQueryObjectui64v")) {
      // A driver may have the functions and no clock behind them: 0 bits.
      int bits = 0;
      timer.m_getQuery(kTimeElapsed, kCounterBits, &bits);
      timer.m_available = bits > 0;
      timer.m_unknown = timer.m_available ? QStringLiteral("no time ready when the navigation ended")
                                          : QStringLiteral("the driver's timer query has no clock");
    }
    return timer;
  }

  // Round a redraw, with the context current.
  void begin() {
    m_ended = false;
    if (!m_available || m_open != 0 || m_pending.size() >= kMostPending) {
      return;
    }
    if (m_free.empty()) {
      m_genQueries(1, &m_open);
    } else {
      m_open = m_free.back();
      m_free.pop_back();
    }
    if (m_open != 0) {
      m_beginQuery(kTimeElapsed, m_open);
    }
  }
  void end() {
    m_ended = false;
    if (m_open == 0) {
      return;
    }
    m_endQuery(kTimeElapsed);
    m_pending.push_back(Pending{m_open, std::nullopt});
    m_open = 0;
    m_ended = true;
  }
  // The redraw that just ended drew the whole scene with `look`; the time of
  // one that did not is left out.
  void drew(MotionLook look) {
    if (m_ended) {
      m_pending.back().look = look;
      m_ended = false;
    }
  }

  // Another navigation began: the frames before it are none of its.
  void forget() {
    for (Pending& pending : m_pending) {
      pending.look.reset();
    }
  }

  // Why a navigation's frames have no time, for its cost line (W-760): a log
  // from a computer that nobody else can reach must tell it by itself.
  const QString& unknown() const { return m_unknown; }

  bool waiting() const { return !m_pending.empty(); }
  // Gives `timing` the times that the card has ready, with the context
  // current; waits for none.
  void read(NavigationTiming& timing) {
    while (!m_pending.empty()) {
      const Pending& first = m_pending.front();
      int available = 0;
      m_getAvailable(first.query, kResultAvailable, &available);
      if (available == 0) {
        return; // nor are the later ones
      }
      std::uint64_t ns = 0;
      m_getResult(first.query, kResult, &ns);
      if (first.look) {
        timing.gpu(*first.look, static_cast<double>(ns) / 1.0e6);
      }
      m_free.push_back(first.query);
      m_pending.pop_front();
    }
  }

private:
  // OpenGL's names; its headers on Windows end at 1.1.
  static constexpr unsigned kTimeElapsed = 0x88BF;     // GL_TIME_ELAPSED
  static constexpr unsigned kCounterBits = 0x8864;     // GL_QUERY_COUNTER_BITS
  static constexpr unsigned kResult = 0x8866;          // GL_QUERY_RESULT
  static constexpr unsigned kResultAvailable = 0x8867; // GL_QUERY_RESULT_AVAILABLE
  // More frames than a driver queues; beyond them a frame is not measured.
  static constexpr std::size_t kMostPending = 8;

  struct Pending {
    unsigned query = 0;
    std::optional<MotionLook> look; // none: not to be counted
  };

  // 64-bit Windows has one calling convention, so APIENTRY is not needed.
  void (*m_genQueries)(int, unsigned*) = nullptr;
  void (*m_beginQuery)(unsigned, unsigned) = nullptr;
  void (*m_endQuery)(unsigned) = nullptr;
  void (*m_getQuery)(unsigned, unsigned, int*) = nullptr;
  void (*m_getAvailable)(unsigned, unsigned, int*) = nullptr;
  void (*m_getResult)(unsigned, unsigned, std::uint64_t*) = nullptr;
  QString m_unknown = QStringLiteral("the context has no OpenGL 3.3");
  bool m_available = false;
  bool m_ended = false; // the last redraw was measured, its look not told yet
  unsigned m_open = 0;  // the running query
  std::deque<Pending> m_pending; // in the frames' order
  std::vector<unsigned> m_free;
};

} // namespace mitcad
