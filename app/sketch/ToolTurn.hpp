// SPDX-License-Identifier: MIT
#pragma once

#include <deque>
#include <functional>
#include <utility>

#include <QScopedValueRollback>

namespace mitcad::sketch {

// The turns of a sketch tool's handlers (mitcad#6161). A handler that runs a
// model command waits for its job in an event loop, and what the user does
// meanwhile can reach the tool before the handler has returned: Symmetry
// started from the selection ends with its last pick's release, and a
// release inside the pick's own job came before the tool knew that it was
// done, so the tool stayed on. What comes for the tool while a handler runs
// is kept and taken afterwards, once each and in its order.
class ToolTurn {
public:
  enum class Input { Press, Release, Escape };

  // A handler begins; `press`: the left button's press, whose release is
  // still to come. Handlers nest (a confirm that accepts a value editor).
  void begin(bool press) {
    if (m_running++ == 0) {
      m_awaitsRelease = press;
      m_blocked = false;
    }
  }
  // It has returned. True when it was the outermost one and something was
  // kept: the caller then sees to take() once the model is idle.
  bool end() { return --m_running == 0 && !m_kept.empty(); }

  // Whether `call` is kept for later. False: no handler runs and nothing
  // waits before it, the caller goes on.
  bool keep(Input input, std::function<void()> call) {
    if (m_running == 0 && (m_kept.empty() || m_taking)) {
      return false;
    }
    if (input == Input::Release) {
      m_awaitsRelease = false;
    }
    m_kept.push_back(std::move(call));
    return true;
  }
  // Whether something waits.
  bool any() const { return !m_kept.empty(); }

  // A dialog (a long job's progress) blocks the window: no release reaches
  // the view while it is open.
  void blocked() { m_blocked = m_blocked || m_running > 0; }
  // Asked as a press's outermost handler returns, before end(): whether the
  // button was let go behind such a dialog, so that no release will come.
  bool releaseLost(bool buttonHeld) const {
    return m_running == 1 && m_awaitsRelease && m_blocked && !buttonHeld;
  }

  // Takes what was kept, in its order. Nothing while a handler runs (its
  // end asks again) or inside another take(), which goes on with the rest.
  void take() {
    if (m_running > 0 || m_taking) {
      return;
    }
    const QScopedValueRollback<bool> taking(m_taking, true);
    try {
      while (!m_kept.empty()) {
        const std::function<void()> next = std::move(m_kept.front());
        m_kept.pop_front();
        next();
      }
    } catch (...) {
      m_kept.clear(); // nothing would take the rest, and all input would wait
      throw;
    }
  }

private:
  int m_running = 0;
  bool m_taking = false;
  bool m_awaitsRelease = false;
  bool m_blocked = false;
  std::deque<std::function<void()>> m_kept;
};

} // namespace mitcad::sketch
