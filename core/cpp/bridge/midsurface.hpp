// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/midsurface.rs (mitcad#2643): the
// mid-surface of a thin-walled solid.

#include <memory>
#include <utility>

#include "bridge/shape.hpp"
#include "mitcad/geometry/midsurface.hpp"
#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/midsurface.h.
struct MidsurfaceInfo;

// What geometry::midsurface made.
class MidsurfaceMade {
public:
  explicit MidsurfaceMade(geometry::MidsurfaceResult made) : m_made(std::move(made)) {}

  std::shared_ptr<geometry::Shape> shape() const { return m_made.shape; }
  MidsurfaceInfo info() const;

private:
  geometry::MidsurfaceResult m_made;
};

// geometry::midsurface of the body; `firsts[i]` and `seconds[i]` a picked
// pair of faces (none: the walls are searched for).
std::unique_ptr<MidsurfaceMade> midsurface(rust::Str feature, const geometry::Shape& body,
                                           rust::Slice<const rust::String> firsts,
                                           rust::Slice<const rust::String> seconds);

} // namespace mitcad::bridge
