// SPDX-License-Identifier: MIT
#include "bridge/profile_offset.hpp"

#include <utility>
#include <vector>

#include "bridge/profile.hpp"
#include "mitcad/geometry/profile_offset.hpp"
#include "mitcad_bridge/kernel/profile_offset.h"

namespace mitcad::bridge {

rust::Vec<OffsetRegion> offset_profile_regions(const Frame& frame, rust::Slice<const Region> regions,
                                               double distance) {
  const std::vector<geometry::Region> offset =
      geometry::offset_regions(to_geometry(frame), to_geometry(regions), distance);
  rust::Vec<OffsetRegion> result;
  for (const geometry::Region& region : offset) {
    OffsetRegion out;
    for (const geometry::Loop& loop : region.loops) {
      OffsetLoop converted;
      for (const geometry::Segment& segment : loop.segments) {
        OffsetSegment piece;
        piece.geometry = from_geometry(segment);
        converted.segments.push_back(std::move(piece));
      }
      out.loops.push_back(std::move(converted));
    }
    result.push_back(std::move(out));
  }
  return result;
}

} // namespace mitcad::bridge
