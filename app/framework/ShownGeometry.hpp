// SPDX-License-Identifier: MIT
#pragma once

namespace mitcad {

// How much of the design a highlight draws (mitcad#7005, Dependencies…):
// its faces, and its edges and sketch curves that bound none of them.
struct ShownGeometry {
  int faces = 0;
  int edges = 0;
};

} // namespace mitcad
