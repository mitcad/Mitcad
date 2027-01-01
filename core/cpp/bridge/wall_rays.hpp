// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/wall_rays.rs.

#include <cstdint>
#include <memory>

#include "bridge/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/wall_rays.h.
struct WallRayProbe;
struct WallRayFound;

// The walls of a body on its exact faces (mitcad#8036): a ray from a face
// along its normal to where it leaves the material, or with `outside` what is
// round the body. What a face needs is set up when a ray first reaches it and
// kept for the next call.
class WallRays {
public:
  WallRays(const geometry::Shape& shape, bool outside);
  ~WallRays();
  WallRays(const WallRays&) = delete;
  WallRays& operator=(const WallRays&) = delete;

  // Per face in the shape's face order: 0 plane, 1 any other surface, 2 none
  // (a mesh body's, its triangles).
  rust::Vec<std::uint8_t> faces() const;
  // Per probe the wall at the point of its face nearest to `from`.
  rust::Vec<WallRayFound> walls(rust::Slice<const WallRayProbe> probes) const;
  // Per probe the place where the distance between its two faces is least
  // near by (OCCT's located extremum), at most its `within` from `from`; none
  // where there is no such place, as in an even wall or on a boundary.
  rust::Vec<WallRayFound> narrowest(rust::Slice<const WallRayProbe> probes) const;

private:
  struct State;
  std::unique_ptr<State> state_;
};

std::unique_ptr<WallRays> wall_rays(const geometry::Shape& shape, bool outside);

} // namespace mitcad::bridge
