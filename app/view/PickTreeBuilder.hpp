// SPDX-License-Identifier: MIT
#pragma once

// The time that goes into search trees while the view picks (mitcad#5877).
// OCCT keeps the triangles of a face and the segments of an edge in a
// bounding volume tree, and builds it at the first pick that meets the face
// or edge: the first pick place search over a dense assembly took two to
// three times as long as the same search again. TimedTreeBuilder builds the
// same tree with the builder it is given and adds its time to PickTreeClock,
// so that a search's note can give that part apart (PickSearchNotes).

#include <atomic>
#include <chrono>

#include <BVH_Builder.hxx>
#include <Standard_Handle.hxx>

namespace mitcad {

// Search trees built and the nanoseconds they took.
struct PickTreeWork {
  long long trees = 0;
  long long ns = 0;
};

// Every search tree of a pick since the start, in all views (the trees of
// objects drawn by another thread too).
class PickTreeClock {
public:
  static void add(long long ns) {
    trees().fetch_add(1, std::memory_order_relaxed);
    time().fetch_add(ns, std::memory_order_relaxed);
  }
  static PickTreeWork total() {
    PickTreeWork work;
    work.trees = trees().load(std::memory_order_relaxed);
    work.ns = time().load(std::memory_order_relaxed);
    return work;
  }

private:
  static std::atomic<long long>& trees() {
    static std::atomic<long long> count{0};
    return count;
  }
  static std::atomic<long long>& time() {
    static std::atomic<long long> ns{0};
    return ns;
  }
};

// Adds the time from its construction to its destruction as one tree's.
class PickTreeTimer {
public:
  PickTreeTimer() : m_began(std::chrono::steady_clock::now()) {}
  ~PickTreeTimer() {
    PickTreeClock::add(static_cast<long long>(
        std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now() - m_began).count()));
  }
  PickTreeTimer(const PickTreeTimer&) = delete;
  PickTreeTimer& operator=(const PickTreeTimer&) = delete;

private:
  std::chrono::steady_clock::time_point m_began;
};

// Builds what `builder` builds, timed.
class TimedTreeBuilder : public BVH_Builder<double, 3> {
public:
  explicit TimedTreeBuilder(const occ::handle<BVH_Builder<double, 3>>& builder)
      : BVH_Builder<double, 3>(builder->LeafNodeSize(), builder->MaxTreeDepth()), m_builder(builder) {}

  void Build(BVH_Set<double, 3>* set, BVH_Tree<double, 3>* tree, const BVH_Box<double, 3>& box) const override {
    const PickTreeTimer timer;
    m_builder->Build(set, tree, box);
  }

private:
  occ::handle<BVH_Builder<double, 3>> m_builder;
};

} // namespace mitcad
