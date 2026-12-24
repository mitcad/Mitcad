// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <TopoDS_Shape.hxx>

#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"

namespace mitcad {

// The faces of regions prepared from the document (Document::prepare_profile,
// mitcad#5257), in their order, built on all cores: each from its own copy
// of the region's numbers, which reads no document, so on any thread. New
// shapes that nothing else holds; null where a face cannot be built.
std::vector<TopoDS_Shape> buildProfileFaces(const std::vector<rust::Box<PreparedProfile>>& prepared);

} // namespace mitcad
