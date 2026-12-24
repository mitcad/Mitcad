// SPDX-License-Identifier: MIT
#include "mitcad/geometry/build.hpp"

#include <algorithm>
#include <map>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

#include "util.hpp"

namespace mitcad::geometry {

ShapePtr rename_faces(const Shape& shape, const std::string& prefix,
                      const std::map<std::string, std::string>& renames) {
  return detail::run("rename faces", [&] {
    std::vector<Shape::NamedFace> faces;
    for (int i = 0; i < shape.face_count(); ++i) {
      NameList names;
      for (const std::string& name : shape.face_names(i)) {
        const auto found = renames.find(name);
        if (found != renames.end()) {
          names.push_back(found->second);
        } else if (prefix.empty()) {
          names.push_back(name);
        } else {
          names.push_back(prefix + '(' + name + ')');
        }
      }
      // Two names of a merged face may take the same new name.
      std::sort(names.begin(), names.end());
      names.erase(std::unique(names.begin(), names.end()), names.end());
      if (!names.empty()) {
        faces.push_back({shape.face(i), names});
      }
    }
    return std::make_shared<Shape>(shape.occt(), faces);
  });
}

NameList carried_names(const Shape& shape) {
  NameList names;
  for (int i = 0; i < shape.face_count(); ++i) {
    const NameList& own = shape.face_names(i);
    names.insert(names.end(), own.begin(), own.end());
  }
  for (const Shape::NamedOpenEdge& open : shape.named_open_edges()) {
    names.insert(names.end(), open.names.begin(), open.names.end());
  }
  std::sort(names.begin(), names.end());
  names.erase(std::unique(names.begin(), names.end()), names.end());
  return names;
}

ShapePtr with_carried_names(const Shape& shape, const std::map<std::string, std::string>& renames) {
  return detail::run("name a copy", [&] {
    const auto renamed = [&renames](const NameList& names) {
      NameList copied;
      copied.reserve(names.size());
      for (const std::string& name : names) {
        const auto found = renames.find(name);
        if (found == renames.end()) {
          throw std::invalid_argument("a name of the body has no copy");
        }
        copied.push_back(found->second);
      }
      std::sort(copied.begin(), copied.end());
      copied.erase(std::unique(copied.begin(), copied.end()), copied.end());
      return copied;
    };
    std::vector<Shape::NamedFace> faces;
    faces.reserve(static_cast<std::size_t>(shape.face_count()));
    for (int i = 0; i < shape.face_count(); ++i) {
      if (!shape.face_names(i).empty()) {
        faces.push_back({shape.face(i), renamed(shape.face_names(i))});
      }
    }
    std::vector<Shape::NamedOpenEdge> open = shape.named_open_edges();
    for (Shape::NamedOpenEdge& edge : open) {
      edge.names = renamed(edge.names);
    }
    auto copy = std::make_shared<Shape>(shape.occt(), faces);
    if (!open.empty()) {
      copy->set_open_edge_names(open);
    }
    copy->set_unified(shape.unified());
    copy->keep_measures_of(shape);
    return copy;
  });
}

} // namespace mitcad::geometry
