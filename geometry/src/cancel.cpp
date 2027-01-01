// SPDX-License-Identifier: MIT
#include "mitcad/geometry/cancel.hpp"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <Standard_Failure.hxx>

#include "mitcad/geometry/guard.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// What tells this thread's operations to stop, if anything does.
thread_local const CancelSource* t_source = nullptr;

// Whether a failure of this thread's operation is told and not taken back
// (note_failure).
thread_local bool t_failure_told = false;

// A progress indicator that shows nothing: OCCT's algorithms ask its user
// break as they go (from their own worker threads too) and stop when the
// source says so; their progress, each ten-thousandth of it, goes to the
// source (CancelSource::progressed).
// With a watch (detail::BreakWatch, mitcad#5376), each question and the
// progress then are noted there.
// With a step watch (detail::StepWatch, mitcad#5517), each progress report
// goes there too.
class Breaker final : public Message_ProgressIndicator {
public:
  explicit Breaker(const CancelSource& source, detail::BreakWatch* watch = nullptr,
                   detail::StepWatch* steps = nullptr)
      : m_source(source), m_watch(watch), m_steps(steps) {}

protected:
  bool UserBreak() override {
    const bool broken = m_source.cancel_requested();
    if (m_watch != nullptr) {
      m_watch->asked(broken, m_position.load());
    }
    return broken;
  }
  void Show(const Message_ProgressScope& scope, const bool) override {
    // (Called under the indicator's lock, never at once.)
    const double position = GetPosition();
    m_position.store(position);
    if (m_steps != nullptr) {
      m_steps->shown(scope, position);
    }
    if (position >= m_shown + kStep) {
      m_shown = position;
      m_source.progressed();
    }
  }

private:
  static constexpr double kStep = 1e-4;
  const CancelSource& m_source;
  detail::BreakWatch* m_watch;
  detail::StepWatch* m_steps;
  double m_shown = 0.0;
  // (The last position shown, for the watch: UserBreak is asked from other
  // threads too.)
  std::atomic<double> m_position{0.0};
};

} // namespace

CancelScope::CancelScope(const CancelSource& source) noexcept
    : m_source(source), m_previous(t_source), m_failed(failed_allocations_in_thread()) {
  t_source = &source;
}

CancelScope::~CancelScope() {
  if (failed_allocations_in_thread() != m_failed) {
    m_source.allocation_failed();
  }
  t_source = m_previous;
}

bool cancel_requested() noexcept { return t_source != nullptr && t_source->cancel_requested(); }

const CancelSource* cancel_source() noexcept { return t_source; }

void throw_if_cancelled() {
  if (cancel_requested()) {
    throw Cancelled();
  }
}

void note_failure(const std::string& failure) noexcept {
  t_failure_told = t_source != nullptr && !failure.empty();
  if (t_source != nullptr) {
    t_source->failed_so_far(failure);
  }
}

void note_failed_allocation() noexcept {
  if (t_source != nullptr) {
    t_source->allocation_failed();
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

FailureSoFar::FailureSoFar(const std::exception_ptr& failure) {
  try {
    if (failure != nullptr) {
      std::rethrow_exception(failure);
    }
  } catch (const Standard_Failure&) {
    // (The kernel's own text, no words for a person.)
  } catch (const std::exception& error) {
    tell(error.what());
  } catch (...) {
  }
}

FailureSoFar::FailureSoFar(const std::string& failure) { tell(failure); }

FailureSoFar::~FailureSoFar() {
  if (m_told) {
    note_failure(std::string());
  }
}

void FailureSoFar::tell(const std::string& failure) {
  if (t_source == nullptr || t_failure_told || failure.empty()) {
    return;
  }
  note_failure(failure);
  m_told = true;
}

Interrupt::Interrupt(BreakWatch* watch, StepWatch* steps) {
  if (t_source != nullptr) {
    m_indicator = new Breaker(*t_source, watch, steps);
  } else if (steps != nullptr) {
    // (A source that never asks to stop, for the steps' reports alone.)
    static CancelFlag never;
    m_indicator = new Breaker(never, watch, steps);
  }
}

StepWatch::StepWatch(std::function<void(const std::string&)> line, double slow_piece, std::size_t max_lines)
    : m_line(std::move(line)), m_slow_piece(slow_piece), m_max_lines(max_lines),
      m_start(std::chrono::steady_clock::now()) {}

double StepWatch::elapsed() const noexcept {
  return std::chrono::duration<double>(std::chrono::steady_clock::now() - m_start).count();
}

void StepWatch::write(const std::string& text) noexcept {
  try {
    if (m_line) {
      m_line(text);
    }
  } catch (...) {
    // (A trace line that could not be written is left out.)
  }
}

void StepWatch::shown(const Message_ProgressScope& scope, double position) noexcept {
  try {
    const double now = elapsed();
    const double piece = now - m_last_shown;
    m_last_shown = now;
    // The step: its scopes outermost first, by identity and in words.
    std::string key;
    std::string step;
    for (const Message_ProgressScope* s = &scope; s != nullptr; s = s->Parent()) {
      char identity[64];
      std::snprintf(identity, sizeof identity, "%p/%g;", static_cast<const void*>(s), s->MaxValue());
      key.insert(0, identity);
      const char* name = s->Name();
      step.insert(0, std::string(name != nullptr && *name != '\0' ? name : "-") + (s == &scope ? "" : " > "));
    }
    char item[64];
    std::snprintf(item, sizeof item, "item %g of %g", scope.Value(), scope.MaxValue());
    const auto at = std::find_if(m_totals.begin(), m_totals.end(),
                                 [&step](const auto& total) { return total.first == step; });
    if (at == m_totals.end()) {
      m_totals.emplace_back(step, piece);
    } else {
      at->second += piece;
    }
    // A step entered (not one the reports return to, enclosing the last).
    const bool entered = key != m_key && m_key.compare(0, key.size(), key) != 0;
    m_key = key;
    m_step = step;
    m_last_item = item;
    if ((!entered && piece < m_slow_piece) || m_lines > m_max_lines) {
      return;
    }
    ++m_lines;
    if (m_lines > m_max_lines) {
      write("further progress left out (" + std::to_string(m_max_lines) + " lines written)");
      return;
    }
    char text[160];
    std::snprintf(text, sizeof text, "at %.3f s (%.1f %% of its range): ", now, 100.0 * position);
    char took[80];
    std::snprintf(took, sizeof took, ", %.3f s since the progress before", piece);
    write(std::string(text) + step + ", " + item + took);
  } catch (...) {
    // (The watch never stops the algorithm.)
  }
}

void StepWatch::finish(const std::string& outcome) noexcept {
  try {
    char text[120];
    std::snprintf(text, sizeof text, " after %.3f s", elapsed());
    std::vector<std::pair<std::string, double>> longest = m_totals;
    std::stable_sort(longest.begin(), longest.end(),
                     [](const auto& a, const auto& b) { return a.second > b.second; });
    std::string steps;
    for (std::size_t i = 0; i < longest.size() && i < 6; ++i) {
      char seconds[40];
      std::snprintf(seconds, sizeof seconds, " %.3f s", longest[i].second);
      steps += (steps.empty() ? "" : "; ") + longest[i].first + seconds;
    }
    char last[80];
    std::snprintf(last, sizeof last, " at %.3f s", m_last_shown);
    write(outcome + text + "; its steps by time (to their progress): " + (steps.empty() ? "none reported" : steps) +
          "; the last progress" + (m_step.empty() ? std::string(": none") : last + (": " + m_step + ", " + m_last_item)));
  } catch (...) {
    // (A trace line that could not be written is left out.)
  }
}

Message_ProgressRange Interrupt::range() {
  return m_indicator.IsNull() ? Message_ProgressRange() : m_indicator->Start();
}

} // namespace detail
} // namespace mitcad::geometry
