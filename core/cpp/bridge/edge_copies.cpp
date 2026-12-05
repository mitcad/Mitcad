// SPDX-License-Identifier: MIT
#include "bridge/edge_copies.hpp"

#include <string>
#include <vector>

#include "mitcad/geometry/edge_copies.hpp"
#include "mitcad_bridge/kernel/edge_copies.h"

namespace mitcad::bridge {
namespace {

std::vector<std::string> strings(rust::Slice<const rust::String> texts) {
  std::vector<std::string> out;
  out.reserve(texts.size());
  for (const rust::String& text : texts) {
    out.emplace_back(text.data(), text.size());
  }
  return out;
}

} // namespace

std::shared_ptr<geometry::Shape> edge_copies(const geometry::Shape& shape, rust::Slice<const rust::String> edges,
                                             rust::Slice<const rust::String> curves) {
  return geometry::edge_copies(shape, strings(edges), strings(curves));
}

std::size_t free_curve_count(const geometry::Shape& shape) { return geometry::free_curve_count(shape); }

rust::Vec<rust::String> free_curve_names(const geometry::Shape& shape) {
  rust::Vec<rust::String> names;
  for (const std::string& name : geometry::free_curve_names(shape)) {
    names.push_back(rust::String(name));
  }
  return names;
}

std::shared_ptr<geometry::Shape> with_free_curve_names(const geometry::Shape& shape,
                                                       rust::Slice<const rust::String> curves) {
  return geometry::with_free_curve_names(shape, strings(curves));
}

} // namespace mitcad::bridge
