// SPDX-License-Identifier: MIT
#include "bridge/build.hpp"

#include <cstddef>
#include <map>
#include <stdexcept>
#include <string>

#include "mitcad/geometry/build.hpp"
#include "mitcad_bridge/kernel/build.h"

namespace mitcad::bridge {

namespace {

// Each of `from` with its pair in `to` (as many).
std::map<std::string, std::string> paired(rust::Slice<const rust::String> from,
                                          rust::Slice<const rust::String> to) {
  std::map<std::string, std::string> pairs;
  for (std::size_t i = 0; i < from.size(); ++i) {
    pairs[std::string(from[i])] = std::string(to[i]);
  }
  return pairs;
}

} // namespace

std::shared_ptr<geometry::Shape> rename_faces(const geometry::Shape& shape, rust::Str prefix,
                                              rust::Slice<const rust::String> from,
                                              rust::Slice<const rust::String> to) {
  if (from.size() != to.size()) {
    throw std::invalid_argument("rename faces: as many new names as old ones are needed");
  }
  return geometry::rename_faces(shape, std::string(prefix), paired(from, to));
}

rust::Vec<rust::String> carried_names(const geometry::Shape& shape) {
  rust::Vec<rust::String> names;
  for (const std::string& name : geometry::carried_names(shape)) {
    names.push_back(rust::String(name));
  }
  return names;
}

std::shared_ptr<geometry::Shape> with_carried_names(const geometry::Shape& shape,
                                                    rust::Slice<const rust::String> from,
                                                    rust::Slice<const rust::String> to) {
  if (from.size() != to.size()) {
    throw std::invalid_argument("carried names: as many new names as old ones are needed");
  }
  return geometry::with_carried_names(shape, paired(from, to));
}

} // namespace mitcad::bridge
