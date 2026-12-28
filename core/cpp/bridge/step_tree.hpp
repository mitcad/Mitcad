// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/step_tree.rs (mitcad#1915).

#include <cstdint>

#include "bridge/shape.hpp"
#include "bridge/step_annotations.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated
// mitcad_bridge/kernel/step_tree.h.
struct TreeBody;
struct TreeDefinition;
struct TreeView;
struct TreeUnwritten;
enum class TreeUnit : std::uint8_t;

// Writes a design's component tree to a STEP file (io::write_step_tree);
// each body's shape is at its index of `shapes`, and each definition's
// annotations (mitcad#7236) are a run of `annotations`. Returns the
// annotations that did not become data.
rust::Vec<TreeUnwritten> write_step_tree(rust::Str path, const ShapeList& shapes,
                                         rust::Slice<const TreeBody> bodies,
                                         rust::Slice<const TreeDefinition> definitions,
                                         const AnnotationList& annotations, rust::Slice<const TreeView> views,
                                         bool ap242, TreeUnit unit);

} // namespace mitcad::bridge
