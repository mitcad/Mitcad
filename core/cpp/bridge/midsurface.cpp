// SPDX-License-Identifier: MIT
#include "bridge/midsurface.hpp"

#include <cstddef>
#include <cstdint>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include "mitcad_bridge/kernel/midsurface.h"

namespace mitcad::bridge {
namespace {

rust::Vec<rust::String> strings(const std::vector<std::string>& values) {
  rust::Vec<rust::String> out;
  for (const std::string& value : values) {
    out.push_back(rust::String(value));
  }
  return out;
}

} // namespace

MidsurfaceInfo MidsurfaceMade::info() const {
  MidsurfaceInfo info;
  for (const geometry::MidsurfacePatch& patch : m_made.patches) {
    MidsurfacePatchData data;
    data.face = rust::String(patch.face);
    data.first = strings(patch.first);
    data.second = strings(patch.second);
    data.thickness = patch.thickness;
    data.min_thickness = patch.min_thickness;
    data.max_thickness = patch.max_thickness;
    data.area = patch.area;
    info.patches.push_back(std::move(data));
  }
  info.unmatched = strings(m_made.unmatched);
  info.unmatched_pairs = static_cast<std::uint32_t>(m_made.unmatched_pairs);
  return info;
}

std::unique_ptr<MidsurfaceMade> midsurface(rust::Str feature, const geometry::Shape& body,
                                           rust::Slice<const rust::String> firsts,
                                           rust::Slice<const rust::String> seconds) {
  if (firsts.size() != seconds.size()) {
    throw std::invalid_argument("midsurface: every picked face needs its opposite face");
  }
  std::vector<std::pair<std::string, std::string>> pairs;
  for (std::size_t i = 0; i < firsts.size(); ++i) {
    pairs.emplace_back(std::string(firsts[i]), std::string(seconds[i]));
  }
  return std::make_unique<MidsurfaceMade>(geometry::midsurface(std::string(feature), body, pairs));
}

} // namespace mitcad::bridge
