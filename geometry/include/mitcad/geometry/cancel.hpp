// SPDX-License-Identifier: MIT
#pragma once

// Long operations stopped on request (P7e). A thread that computes for
// someone who may cancel names what tells it to stop (CancelScope); its
// operations then stop OCCT's algorithms inside (booleans, fillets and
// chamfers, sweeps, lofts, offsets, splits, sewing: a progress range whose
// user break asks the source) and between their own steps, and throw
// Cancelled. What a cancelled operation would have made is gone. Without
// a scope nothing stops early, and nothing changes.

#include <atomic>
#include <cstddef>
#include <memory>
#include <stdexcept>
#include <string>

#include <Message_ProgressRange.hxx>

namespace mitcad::geometry {

// What tells a thread's operations to stop. It is asked often, also from
// the worker threads of OCCT's parallel algorithms and from any thread that
// asks for the count of failed allocations (guard.hpp) during a join of faces,
// and once it has said yes it must keep saying so.
class CancelSource {
public:
  virtual ~CancelSource() = default;
  virtual bool cancel_requested() const noexcept = 0;
  // The progress of an OCCT algorithm stopped by this source advanced
  // (each ten-thousandth of it; from its worker threads too): the
  // operation is not stuck, for a caller watching for hangs (the .f3d
  // import's watchdog, mitcad#82). Nothing by default.
  virtual void progressed() const noexcept {}
  // The operation has failed one way and goes on with another
  // (note_failure): what it fails with, should it be given up before the
  // other way ends. Empty: it failed no way so far. Nothing by default.
  virtual void failed_so_far(const std::string& failure) const noexcept { static_cast<void>(failure); }
  // An allocation of OCCT's failed in the operation, which fails "out of
  // memory" for it (note_failed_allocation). Nothing by default.
  virtual void allocation_failed() const noexcept {}

protected:
  CancelSource() = default;
  CancelSource(const CancelSource&) = default;
  CancelSource& operator=(const CancelSource&) = default;
};

// A cancel request of its own: a flag another thread sets.
class CancelFlag final : public CancelSource {
public:
  void cancel() noexcept { m_set.store(true); }
  bool cancel_requested() const noexcept override { return m_set.load(); }

private:
  std::atomic<bool> m_set{false};
};

// While it lives, the operations of this thread stop when `source` asks;
// the source before it applies again afterwards. The source must outlive
// it. As it ends it tells the source of an allocation that failed on the
// thread meanwhile (CancelSource::allocation_failed), wherever it was caught:
// a command does not go on in silence. Only a step that stands without it
// takes its failures out of the thread's count and the process's
// (detail::done_without_failed_allocation, the join of faces on one surface;
// W-1030, W-1034).
class CancelScope {
public:
  explicit CancelScope(const CancelSource& source) noexcept;
  ~CancelScope();
  CancelScope(const CancelScope&) = delete;
  CancelScope& operator=(const CancelScope&) = delete;

private:
  const CancelSource& m_source;
  const CancelSource* m_previous;
  std::size_t m_failed; // failed_allocations_in_thread() (guard.hpp) before it
};

// An operation stopped on request.
class Cancelled : public std::runtime_error {
public:
  Cancelled() : std::runtime_error("the operation was canceled") {}
};

// Whether this thread's operations were asked to stop.
bool cancel_requested() noexcept;

// What tells this thread's operations to stop, null when nothing does: work
// spread over other threads (OCCT's thread pool) names it there too, with
// a CancelScope of each task's own (the Section Analysis of many bodies,
// mitcad#438).
const CancelSource* cancel_source() noexcept;

// Throws Cancelled when this thread's operations were asked to stop.
void throw_if_cancelled();

// Tells what stops this thread's operations that the running one has failed
// one way with `failure` (an error's text, with its places,
// user_error.hpp) and goes on with another (CancelSource::failed_so_far,
// mitcad#7098): a caller that gives the operation up at a time limit then
// says that failure instead of the time alone. Empty: no failure so far.
void note_failure(const std::string& failure) noexcept;

// Tells what stops this thread's operations that an allocation of OCCT's
// failed under the running one (guard.hpp's failed_allocations_in_thread
// moved; CancelSource::allocation_failed). A command's memory guard stops
// the command for it at once (mitcad#8181), also after its last look at the
// process's count of failed allocations, for any rise of which it stops the
// command too (W-1034). The operations (util.hpp's run) tell it themselves,
// and a CancelScope as it ends what failed outside them.
void note_failed_allocation() noexcept;

// A progress range for an OCCT call made outside the geometry's own
// operations (the data exchange's reads in the bridge, mitcad#2032): its
// user break is this thread's cancel request and its progress the
// source's (CancelSource::progressed), as inside the operations; without a
// CancelScope an empty range, which stops nothing. One range per
// CancelRange, which must live while the call runs.
class CancelRange {
public:
  CancelRange();
  ~CancelRange();
  CancelRange(const CancelRange&) = delete;
  CancelRange& operator=(const CancelRange&) = delete;

  Message_ProgressRange range();

private:
  struct State;
  std::unique_ptr<State> m_state;
};

} // namespace mitcad::geometry
