// SPDX-License-Identifier: MIT
#pragma once

// The boxes of what is shown, for the model's rule of what makes a group
// (mitcad#7093, mitcad_model::far_groups over mitcad_bridge/view_groups.h):
// the 3D view's (view/FarGroupsView.cpp) and those of a scene made from the
// model (render/DocumentScene.cpp, mitcad#7852).

#include <cmath>
#include <cstddef>
#include <cstdint>
#include <vector>

#include <Bnd_Box.hxx>
#include <Standard_Real.hxx>
#include <Standard_ShortReal.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "FarGroups.hpp"
#include "mitcad_bridge/view_groups.h"
#include "rust/cxx.h"

namespace mitcad {

// The boxes the rule takes: six numbers each, and the bodies each stands
// for.
struct ShownBoxes {
  std::vector<double> numbers;
  std::vector<std::uint32_t> bodies;

  void add(const Bnd_Box& box, std::uint32_t count) {
    if (box.IsVoid() || box.IsOpen()) {
      return;
    }
    const BoxCorners corners = cornersOf(box);
    for (const gp_XYZ& corner : {corners.low, corners.high}) {
      for (int k = 1; k <= 3; ++k) {
        // Beyond single precision OCCT's fit leaves it out, too.
        if (!(std::abs(corner.Coord(k)) < ShortRealLast())) {
          return;
        }
      }
    }
    for (const gp_XYZ& corner : {corners.low, corners.high}) {
      numbers.insert(numbers.end(), {corner.X(), corner.Y(), corner.Z()});
    }
    bodies.push_back(count);
  }

  std::vector<Bnd_Box> groups(double viewPixels) const {
    const rust::Vec<double> found =
        bridge::shown_groups(rust::Slice<const double>(numbers.data(), numbers.size()),
                             rust::Slice<const std::uint32_t>(bodies.data(), bodies.size()), viewPixels);
    std::vector<Bnd_Box> boxes;
    for (std::size_t i = 0; i + 6 <= found.size(); i += 6) {
      boxes.emplace_back(gp_Pnt(found[i], found[i + 1], found[i + 2]),
                         gp_Pnt(found[i + 3], found[i + 4], found[i + 5]));
    }
    return boxes;
  }
};

} // namespace mitcad
