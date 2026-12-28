// SPDX-License-Identifier: MIT
#pragma once

#include <chrono>
#include <cstddef>
#include <iterator>
#include <utility>
#include <vector>

namespace mitcad {

// What the view no longer shows, freed in slices between events instead of
// all at once (mitcad#6402): a dense sketch's 56 338 entities, each with its
// drawer, its picks and its strings, held up the end of a command that hides
// the sketch for a good quarter of a second before the frame without them.
// They are out of the view and of its picks already; only their memory is
// left. Freed on the thread that gives them, as the view's objects are to be.
//
// What one change took off waits, never more: a change that comes before it
// is freed (each step of a sketch's drag gives the whole list before it)
// frees it at once.
template <class Held>
class LateRelease {
public:
  // Fewer are freed at once: they take no time to speak of.
  static constexpr std::size_t kFewest = 128;
  // How many are freed between two looks at the clock.
  static constexpr std::size_t kStep = 16;

  // What a change took off, in one list or two.
  void take(std::vector<Held>&& gone, std::vector<Held>&& others = {}) {
    std::vector<Held> first = std::move(gone);
    std::vector<Held> second = std::move(others);
    if (first.size() + second.size() < kFewest) {
      return;
    }
    if (first.size() < second.size()) {
      first.swap(second); // the fewer are moved
    }
    m_held = std::move(first); // frees what waited
    m_held.insert(m_held.end(), std::make_move_iterator(second.begin()), std::make_move_iterator(second.end()));
  }

  // Frees some of them for about `sliceMs`, kStep at least; whether any are
  // left.
  bool release(int sliceMs) {
    const auto until = std::chrono::steady_clock::now() + std::chrono::milliseconds(sliceMs);
    while (!m_held.empty()) {
      const std::size_t left = m_held.size() > kStep ? m_held.size() - kStep : 0;
      m_held.erase(m_held.begin() + static_cast<std::ptrdiff_t>(left), m_held.end());
      if (std::chrono::steady_clock::now() >= until) {
        break;
      }
    }
    if (m_held.empty()) {
      std::vector<Held>().swap(m_held); // nor the room for them
    }
    return !m_held.empty();
  }

  std::size_t size() const { return m_held.size(); }

private:
  std::vector<Held> m_held;
};

} // namespace mitcad
