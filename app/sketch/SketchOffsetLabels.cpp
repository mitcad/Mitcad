// SPDX-License-Identifier: MIT
// One sketch dimension label per offset distance (mitcad#3468, GitHub
// mitcad/Mitcad#1179): an exact offset holds its distance with a dimension
// at each pair of curves (core/sketch/src/offset_labels.rs), which the
// `sketch` query marks with the offset and a rank. A view draws the label,
// rank 0, or when that cannot be drawn the next one it can, so that each
// offset distance stays visible, editable and pickable once. Only the
// sketch model's data: the app's unit tests take this file alone.
#include "SketchModel.hpp"

#include <map>

namespace mitcad::sketch {

std::vector<bool> SketchModel::drawnDimensions(const std::vector<bool>& drawable) const {
  std::vector<bool> drawn(dimensions.size(), false);
  // Each offset distance's label: its drawable dimension of the lowest rank.
  std::map<QString, std::size_t> labels;
  for (std::size_t i = 0; i < dimensions.size() && i < drawable.size(); ++i) {
    if (!drawable[i]) {
      continue;
    }
    const DimensionData& d = dimensions[i];
    if (d.offsetLabel.isEmpty()) {
      drawn[i] = true;
      continue;
    }
    const auto found = labels.find(d.offsetLabel);
    if (found == labels.end()) {
      labels.emplace(d.offsetLabel, i);
    } else if (d.offsetRank < dimensions[found->second].offsetRank) {
      found->second = i;
    }
  }
  for (const auto& label : labels) {
    drawn[label.second] = true;
  }
  return drawn;
}

} // namespace mitcad::sketch
