// SPDX-License-Identifier: MIT
// The search past the narrow faces shared by the dressups of one body
// (overflow_search.hpp, mitcad#6804).
#include "overflow_search.hpp"

#include <cstddef>
#include <cstdio>
#include <memory>
#include <string>
#include <utility>

#include "history.hpp"
#include "mitcad/geometry/guard.hpp"
#include "shared_work.hpp"

namespace mitcad::geometry::detail {
namespace {

using Searches = SharedWork<Shape, OverflowSearch>;

// (The weight is the bodies' faces.)
Searches& searches() {
  static Searches kept(256, 20000);
  return kept;
}

} // namespace

OverflowSearch shared_overflow(const Shape& body, const std::vector<int>& owner, double contact, double steepness,
                               bool walls_too, bool at_corners, const OverflowReach* reach, bool sectors,
                               bool short_ends, bool past_known_empty, OverflowParts& parts) {
  const auto search = [&](const std::vector<int>& sets) {
    OverflowSearch made;
    made.body = working_copy(body);
    made.cleared = fill_overflow(*made.body, sets, contact, steepness, walls_too, at_corners, reach, sectors,
                                 short_ends, past_known_empty, &made.found, &parts);
    return made;
  };
  if (reach != nullptr) {
    return search(owner);
  }
  // Each selected edge as a set of its own number, so that what is found
  // tells which of the body's edges each edge of the body filled is; the
  // caller's sets are put in their place below.
  std::vector<int> themselves(owner.size(), -1);
  std::string told_by;
  told_by.reserve(owner.size() + 160);
  for (std::size_t e = 0; e < owner.size(); ++e) {
    const bool selected = owner[e] >= 0;
    themselves[e] = selected ? static_cast<int>(e) : -1;
    told_by += selected ? '1' : '0';
  }
  char numbers[160];
  std::snprintf(numbers, sizeof numbers, "|%.17g|%.17g|%d%d%d%d%d|%d|%d|%d", contact, steepness, walls_too ? 1 : 0,
                at_corners ? 1 : 0, sectors ? 1 : 0, short_ends ? 1 : 0, past_known_empty ? 1 : 0, body.vertex_count(),
                body.edge_count(), body.face_count());
  told_by += numbers;
  Searches::Ticket ticket = searches().begin(
      told_by, static_cast<std::size_t>(body.face_count()),
      [&](const Shape& other) { return same_in_order(other, body); },
      [&] { return std::make_shared<const Shape>(body); });
  OverflowSearch result;
  if (ticket.known()) {
    result = *ticket.known();
    result.taken = true;
    result.found.seconds_regions = 0.0;
    result.found.seconds_regions_cut = 0.0;
    result.found.seconds_walls_continued = 0.0;
    result.found.seconds_sides_told = 0.0;
    result.found.seconds_near = 0.0;
    result.found.seconds_booleans = 0.0;
    result.found.seconds_joined = 0.0;
    result.found.seconds_checked = 0.0;
  } else {
    const std::size_t allocations_before = failed_allocations_in_thread();
    result = search(themselves);
    if (result.found.searched && failed_allocations_in_thread() == allocations_before) {
      ticket.done(result);
    }
  }
  if (result.cleared) {
    for (int& set : result.cleared->owner) {
      set = set >= 0 ? owner[static_cast<std::size_t>(set)] : -1;
    }
  }
  return result;
}

} // namespace mitcad::geometry::detail
