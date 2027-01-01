// SPDX-License-Identifier: MIT
#pragma once

// The cancel request of this thread for the kernel's computations that take no
// progress range (OCCT port patches 5237 and after).

#include <Message_ProgressScope.hxx>
#include <Message_ThreadUserBreak.hxx>

#include "util.hpp"

namespace mitcad::geometry::detail {

// While it lives, the kernel's computations on this thread that take no
// progress range ask for this thread's cancel request at their steps and end
// early, not done (the distance of two free edges, a face's crossing with
// itself, mitcad#7907; a hidden-line projection, mitcad#8169). What they leave
// is not read: a throw_if_cancelled() follows them.
class BreakOnThisThread {
public:
  BreakOnThisThread() : m_scope(m_interrupt.range(), nullptr, 1), m_sentry(m_scope) {}
  BreakOnThisThread(const BreakOnThisThread&) = delete;
  BreakOnThisThread& operator=(const BreakOnThisThread&) = delete;

private:
  Interrupt m_interrupt;
  Message_ProgressScope m_scope;
  Message_ThreadUserBreak::Sentry m_sentry;
};

} // namespace mitcad::geometry::detail
