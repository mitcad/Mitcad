// SPDX-License-Identifier: MIT
#include "mitcad/geometry/cancel.hpp"

#include <atomic>
#include <chrono>

#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>

#include "util.hpp"

namespace mitcad::geometry {
namespace {

// What tells this thread's operations to stop, if anything does.
thread_local const CancelSource* t_source = nullptr;

// A progress indicator that shows nothing: OCCT's algorithms ask its user
// break as they go (from their own worker threads too) and stop when the
// source says so; their progress, each ten-thousandth of it, goes to the
// source (CancelSource::progressed).
// With a watch (detail::BreakWatch, mitcad#5376), each question and the
// progress then are noted there.
class Breaker final : public Message_ProgressIndicator {
public:
  explicit Breaker(const CancelSource& source, detail::BreakWatch* watch = nullptr)
      : m_source(source), m_watch(watch) {}

protected:
  bool UserBreak() override {
    const bool broken = m_source.cancel_requested();
    if (m_watch != nullptr) {
      m_watch->asked(broken, m_position.load());
    }
    return broken;
  }
  void Show(const Message_ProgressScope&, const bool) override {
    // (Called under the indicator's lock, never at once.)
    const double position = GetPosition();
    m_position.store(position);
    if (position >= m_shown + kStep) {
      m_shown = position;
      m_source.progressed();
    }
  }

private:
  static constexpr double kStep = 1e-4;
  const CancelSource& m_source;
  detail::BreakWatch* m_watch;
  double m_shown = 0.0;
  // (The last position shown, for the watch: UserBreak is asked from other
  // threads too.)
  std::atomic<double> m_position{0.0};
};

} // namespace

CancelScope::CancelScope(const CancelSource& source) noexcept : m_previous(t_source) {
  t_source = &source;
}

CancelScope::~CancelScope() { t_source = m_previous; }

bool cancel_requested() noexcept { return t_source != nullptr && t_source->cancel_requested(); }

const CancelSource* cancel_source() noexcept { return t_source; }

void throw_if_cancelled() {
  if (cancel_requested()) {
    throw Cancelled();
  }
}

// The indicator of a CancelRange made under a CancelScope.
struct CancelRange::State {
  occ::handle<Message_ProgressIndicator> indicator;
};

CancelRange::CancelRange() {
  if (t_source != nullptr) {
    m_state = std::make_unique<State>();
    m_state->indicator = new Breaker(*t_source);
  }
}

CancelRange::~CancelRange() = default;

Message_ProgressRange CancelRange::range() {
  return m_state == nullptr ? Message_ProgressRange() : m_state->indicator->Start();
}

namespace detail {

void BreakWatch::asked(bool broken, double position) noexcept {
  const double now = elapsed();
  if (broken) {
    double none = -1.0;
    if (m_first_broken.compare_exchange_strong(none, now)) {
      m_broken_position.store(position);
    }
    return;
  }
  // (The latest of the questions answered no, whichever thread asked it.)
  double seen = m_last_unbroken.load();
  while (now > seen && !m_last_unbroken.compare_exchange_weak(seen, now)) {
  }
  m_last_position.store(position);
}

double BreakWatch::elapsed() const noexcept {
  return std::chrono::duration<double>(std::chrono::steady_clock::now() - m_start).count();
}

Interrupt::Interrupt(BreakWatch* watch) {
  if (t_source != nullptr) {
    m_indicator = new Breaker(*t_source, watch);
  }
}

Message_ProgressRange Interrupt::range() {
  return m_indicator.IsNull() ? Message_ProgressRange() : m_indicator->Start();
}

} // namespace detail
} // namespace mitcad::geometry
