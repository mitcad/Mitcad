// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/sliver_faces.rs (mitcad#4822): faces
// narrower than a tolerance taken out of stored bodies.

#include <cstdint>
#include <memory>
#include <string>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// What geometry::clean_sliver_faces did (geometry::SliverCleaning).
struct SliverCleaningResult {
  std::shared_ptr<geometry::Shape> body;
  std::uint32_t faces = 0;
  std::string details;
};

std::shared_ptr<SliverCleaningResult> clean_sliver_faces(const geometry::Shape& body, double tolerance);

// Null when no face was taken out.
std::shared_ptr<geometry::Shape> sliver_cleaned_body(const SliverCleaningResult& result);
std::uint32_t sliver_cleaned_faces(const SliverCleaningResult& result);
rust::String sliver_cleaning_details(const SliverCleaningResult& result);

} // namespace mitcad::bridge
