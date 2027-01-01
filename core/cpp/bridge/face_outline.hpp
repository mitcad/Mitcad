// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/face_outline.rs (mitcad#1265).

#include <array>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/face_outline.h.
struct OutlineCurve;

// The faces a face name resolves to seen along `direction`
// (geometry::face_outline).
rust::Vec<OutlineCurve> face_outline(const geometry::Shape& shape, rust::Str face, std::array<double, 3> direction);

// The silhouettes alone of the faces a face name resolves to seen along
// `direction` (geometry::face_silhouettes; mitcad#1909: dimensions to a
// curved outline on a drawing's view).
rust::Vec<OutlineCurve> face_silhouettes(const geometry::Shape& shape, rust::Str face,
                                         std::array<double, 3> direction);

// The curves where the draft along `direction` is `angle` (radians) on the
// faces the names resolve to, on every face for no names
// (geometry::isoclines; mitcad#7003: Silhouette Curve).
rust::Vec<OutlineCurve> isoclines(const geometry::Shape& shape, rust::Slice<const rust::String> faces,
                                  std::array<double, 3> direction, double angle);

// The outline of the whole body seen along `direction`
// (geometry::body_outline; mitcad#8213: Project of a body).
rust::Vec<OutlineCurve> body_outline(const geometry::Shape& shape, std::array<double, 3> direction);

} // namespace mitcad::bridge
