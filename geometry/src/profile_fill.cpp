// SPDX-License-Identifier: MIT
#include "profile_fill.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <set>
#include <tuple>
#include <utility>

namespace mitcad::geometry::detail {
namespace {

// A segment by its name and every number of it, for comparing.
struct SegmentKey {
  std::string name;
  int kind = 0;
  bool periodic = false;
  std::vector<double> numbers;

  bool operator<(const SegmentKey& other) const {
    return std::tie(name, kind, periodic, numbers) <
           std::tie(other.name, other.kind, other.periodic, other.numbers);
  }
};

// A loop's segments in an order of their own: a hole and the region that
// fills it run through the same segments from other starts and in opposite
// directions.
using LoopKey = std::vector<SegmentKey>;

SegmentKey key_of(const Segment& segment) {
  SegmentKey key;
  key.name = segment.name;
  key.kind = static_cast<int>(segment.kind);
  key.periodic = segment.periodic;
  key.numbers = {segment.start.X(),    segment.start.Y(),       segment.end.X(),    segment.end.Y(),
                 segment.center.X(),   segment.center.Y(),      segment.radius,     segment.minor_radius,
                 segment.rotation,     segment.start_angle,     segment.end_angle,  static_cast<double>(segment.degree)};
  key.numbers.push_back(static_cast<double>(segment.poles.size()));
  for (const gp_Pnt2d& pole : segment.poles) {
    key.numbers.push_back(pole.X());
    key.numbers.push_back(pole.Y());
  }
  key.numbers.push_back(static_cast<double>(segment.weights.size()));
  key.numbers.insert(key.numbers.end(), segment.weights.begin(), segment.weights.end());
  key.numbers.push_back(static_cast<double>(segment.knots.size()));
  key.numbers.insert(key.numbers.end(), segment.knots.begin(), segment.knots.end());
  for (const int multiplicity : segment.multiplicities) {
    key.numbers.push_back(static_cast<double>(multiplicity));
  }
  return key;
}

// The loop's key; empty for a loop that cannot be compared (no segments, or
// a number that is none: the profile's own checks refuse it in words).
LoopKey key_of(const Loop& loop) {
  LoopKey key;
  key.reserve(loop.segments.size());
  for (const Segment& segment : loop.segments) {
    key.push_back(key_of(segment));
    const std::vector<double>& numbers = key.back().numbers;
    if (!std::all_of(numbers.begin(), numbers.end(), [](double v) { return std::isfinite(v); })) {
      return {};
    }
  }
  std::sort(key.begin(), key.end());
  return key;
}

// What has a loop as its boundary: the regions it is the outer loop of, and
// the holes it is.
struct Uses {
  std::vector<std::size_t> outer;
  std::vector<std::pair<std::size_t, std::size_t>> holes; // region, loop
};

} // namespace

FilledRegions filled_regions(const std::vector<Region>& regions) {
  FilledRegions same{regions, {}};
  if (regions.size() < 2 ||
      std::none_of(regions.begin(), regions.end(), [](const Region& r) { return r.loops.size() > 1; })) {
    return same;
  }
  std::set<std::string> named;
  std::map<LoopKey, Uses> loops;
  for (std::size_t i = 0; i < regions.size(); ++i) {
    // (The names tell the filled regions apart.)
    if (regions[i].loops.empty() || !named.insert(regions[i].name).second) {
      return same;
    }
    for (std::size_t k = 0; k < regions[i].loops.size(); ++k) {
      LoopKey key = key_of(regions[i].loops[k]);
      if (key.empty()) {
        return same;
      }
      Uses& uses = loops[std::move(key)];
      if (k == 0) {
        uses.outer.push_back(i);
      } else {
        uses.holes.emplace_back(i, k);
      }
    }
  }
  // The region whose hole each region fills, itself for one that fills none.
  std::vector<std::size_t> around(regions.size());
  for (std::size_t i = 0; i < around.size(); ++i) {
    around[i] = i;
  }
  std::vector<std::vector<char>> filled(regions.size());
  for (std::size_t i = 0; i < regions.size(); ++i) {
    filled[i].assign(regions[i].loops.size(), 0);
  }
  bool any = false;
  for (const auto& entry : loops) {
    const Uses& uses = entry.second;
    if (uses.outer.size() != 1 || uses.holes.size() != 1 || uses.outer.front() == uses.holes.front().first) {
      continue;
    }
    around[uses.outer.front()] = uses.holes.front().first;
    filled[uses.holes.front().first][uses.holes.front().second] = 1;
    any = true;
  }
  if (!any) {
    return same;
  }
  // The outermost region of each; regions round each other are no areas of
  // one sketch.
  std::vector<std::vector<std::size_t>> members(regions.size());
  for (std::size_t i = 0; i < regions.size(); ++i) {
    std::size_t root = i;
    for (std::size_t steps = 0; around[root] != root; ++steps) {
      if (steps == regions.size()) {
        return same;
      }
      root = around[root];
    }
    members[root].push_back(i);
  }
  FilledRegions result;
  for (std::size_t root = 0; root < regions.size(); ++root) {
    if (members[root].empty()) {
      continue;
    }
    Region region;
    region.name = regions[root].name;
    region.loops.push_back(regions[root].loops.front());
    NameList names;
    for (const std::size_t i : members[root]) {
      names.push_back(regions[i].name);
      for (std::size_t k = 1; k < regions[i].loops.size(); ++k) {
        if (filled[i][k] == 0) {
          region.loops.push_back(regions[i].loops[k]);
        }
      }
    }
    if (names.size() > 1) {
      result.names.emplace(region.name, std::move(names));
    }
    result.regions.push_back(std::move(region));
  }
  return result;
}

} // namespace mitcad::geometry::detail
