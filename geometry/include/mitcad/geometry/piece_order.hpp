// SPDX-License-Identifier: MIT
#pragma once

// The order of the pieces of a split face (mitcad#3751): a pattern whose
// copies are built once (core/model/src/features/copy_once.rs) numbers the
// pieces of each copy's split faces as the copy-by-copy build numbers them,
// in the order the kernel gives the pieces that share a name their "#k"
// at the copy's place. Read only: the shape is not modified.

#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// The faces of `shape` at the indices `faces` (of the shape's face order)
// in the order FaceNamer numbers the pieces that share a name ("#0", "#1",
// ...; the order Shape::find_faces lists them in, detail::piece_order): the
// positions in `faces`, each once. An index of no face is an error.
std::vector<int> face_piece_order(const Shape& shape, const std::vector<int>& faces);

} // namespace mitcad::geometry
