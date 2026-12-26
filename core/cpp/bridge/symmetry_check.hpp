// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/symmetry_check.rs (mitcad#3867): the
// classes of a body's faces about a plane for Symmetry Check, and a face's
// area centroid for a plane between two faces.

#include <array>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/symmetry_check.h.
struct SymmetryFace;
struct SymmetryPlane;

// geometry::symmetry_check of every face: symmetry 0 symmetric, 1 asymmetric,
// 2 unique.
rust::Vec<SymmetryFace> symmetry_faces(const geometry::Shape& shape, std::array<double, 3> origin,
                                       std::array<double, 3> normal, double tolerance);

// geometry::symmetric_plane of the planes through `origin` with `normals`
// (x, y, z of each in turn), by its default limit: plane -1 for none.
SymmetryPlane symmetric_plane(const geometry::Shape& shape, std::array<double, 3> origin,
                              rust::Slice<const double> normals, double tolerance);

// geometry::faces_centroid of the faces the name finds: x, y, z.
rust::Vec<double> faces_centroid(const geometry::Shape& shape, rust::Str face);

} // namespace mitcad::bridge
