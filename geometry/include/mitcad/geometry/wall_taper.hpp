// SPDX-License-Identifier: MIT
#pragma once

// Walls of an extrusion leaned one by one (Taper Edges, mitcad#3910).

#include <string>
#include <vector>

namespace mitcad::geometry {

// A wall leaned by its own angle: the faces named `face` (a whole face
// name, `F5:side(c1[c4,c2])`; its pieces `#k` with it) lean by `taper`
// radians, as an extrusion's taper: positive moves the wall away from the
// material as it runs away from the start (the outside grows, a hole
// shrinks), negative into it.
struct WallTaper {
  std::string face;
  double taper = 0.0;
};

// The walls of one side that lean; every other wall of it stays straight.
using WallTapers = std::vector<WallTaper>;

} // namespace mitcad::geometry
