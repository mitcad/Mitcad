// SPDX-License-Identifier: MIT
#include "bridge/sliver_faces.hpp"

#include <string>

#include "mitcad/geometry/sliver_faces.hpp"
#include "mitcad_bridge/kernel/sliver_faces.h"

namespace mitcad::bridge {

std::shared_ptr<SliverCleaningResult> clean_sliver_faces(const geometry::Shape& body, double tolerance) {
  const geometry::SliverCleaning cleaning = geometry::clean_sliver_faces(body, tolerance);
  auto result = std::make_shared<SliverCleaningResult>();
  result->body = cleaning.body;
  result->faces = static_cast<std::uint32_t>(cleaning.faces);
  result->details = cleaning.details;
  return result;
}

std::shared_ptr<geometry::Shape> sliver_cleaned_body(const SliverCleaningResult& result) { return result.body; }

std::uint32_t sliver_cleaned_faces(const SliverCleaningResult& result) { return result.faces; }

rust::String sliver_cleaning_details(const SliverCleaningResult& result) { return rust::String(result.details); }

} // namespace mitcad::bridge
