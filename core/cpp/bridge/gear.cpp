// SPDX-License-Identifier: MIT
#include "bridge/gear.hpp"

#include <cstddef>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include "bridge/profile.hpp"
#include "mitcad/geometry/gear.hpp"
#include "mitcad_bridge/kernel/gear.h"

namespace mitcad::bridge {
namespace {

geometry::Region region_of(const Region& region) {
  geometry::Region out;
  out.name = std::string(region.name);
  for (const Loop& loop : region.loops) {
    geometry::Loop converted;
    for (const Segment& segment : loop.segments) {
      converted.segments.push_back(to_geometry(segment));
    }
    out.loops.push_back(std::move(converted));
  }
  return out;
}

} // namespace

std::shared_ptr<geometry::Shape> gear_sweep(rust::Str feature, const Frame& frame, const Region& region, double turn,
                                            double start, rust::Slice<const GearStep> steps, rust::Str start_name,
                                            rust::Str end_name) {
  geometry::GearSweepSpec spec;
  spec.feature = std::string(feature);
  spec.frame = to_geometry(frame);
  spec.region = region_of(region);
  spec.turn = turn;
  spec.start = start;
  for (const GearStep& step : steps) {
    spec.steps.push_back({step.length, step.twist, step.shift});
  }
  spec.start_name = std::string(start_name);
  spec.end_name = std::string(end_name);
  return geometry::gear_sweep(spec);
}

std::shared_ptr<geometry::Shape> gear_cone(rust::Str feature, const Frame& frame, const Region& region, double apex,
                                           double scale, const Loop& blank) {
  geometry::GearConeSpec spec;
  spec.feature = std::string(feature);
  spec.frame = to_geometry(frame);
  spec.region = region_of(region);
  spec.apex = apex;
  spec.scale = scale;
  for (const Segment& segment : blank.segments) {
    spec.blank.segments.push_back(to_geometry(segment));
  }
  return geometry::gear_cone(spec);
}

std::shared_ptr<geometry::Shape> gear_loft(rust::Str feature, rust::Slice<const Frame> frames,
                                           rust::Slice<const Region> regions, rust::Str start_name,
                                           rust::Str end_name) {
  if (frames.size() != regions.size()) {
    throw std::invalid_argument("a gear loft needs a frame for each section");
  }
  geometry::GearLoftSpec spec;
  spec.feature = std::string(feature);
  for (std::size_t i = 0; i < frames.size(); ++i) {
    geometry::GearLoftSection section;
    section.frame = to_geometry(frames[i]);
    const geometry::Region region = region_of(regions[i]);
    if (region.loops.empty()) {
      throw std::invalid_argument("a gear loft's section has no loop");
    }
    section.outline = region.loops.front();
    spec.sections.push_back(std::move(section));
  }
  spec.start_name = std::string(start_name);
  spec.end_name = std::string(end_name);
  return geometry::gear_loft(spec);
}

} // namespace mitcad::bridge
