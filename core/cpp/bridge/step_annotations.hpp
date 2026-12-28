// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/step_annotations.rs (mitcad#7236):
// the 3D annotations of a STEP AP242 file, to write or as read.

#include <cstddef>
#include <memory>
#include <vector>

#include "mitcad/io/step_annotation.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

struct AnnotationList {
  std::vector<io::StepAnnotation> items;
};

// Shared with Rust; defined in the generated
// mitcad_bridge/kernel/step_annotations.h.
struct Annotation;

std::unique_ptr<AnnotationList> new_annotation_list();
void push_annotation(AnnotationList& list, const Annotation& annotation);
std::size_t annotation_count(const AnnotationList& list);
Annotation annotation_at(const AnnotationList& list, std::size_t index);

} // namespace mitcad::bridge
