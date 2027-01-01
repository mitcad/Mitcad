// SPDX-License-Identifier: MIT
// The helpers that check.hpp declares (not its suite's parts, which their own
// files define). test_geometry and every test bundle of the geometry link
// this file (geometry/CMakeLists.txt).

#include "check.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <set>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/import.hpp"

namespace test {

std::string rectangle_segment(int first, int i) {
  const auto curve = [first](int k) { return "c" + std::to_string(first + (k + 4) % 4); };
  return curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
}

std::string rectangle_region_name(int first) {
  std::string name = "r{";
  for (int i = 0; i < 4; ++i) {
    name += (i == 0 ? "" : ",") + rectangle_segment(first, i);
  }
  return name + "}";
}

Region rectangle(int first, double x, double y, double width, double height) {
  Region region = mitcad::geometry::rectangle_region(x, y, width, height);
  region.name = rectangle_region_name(first);
  for (int i = 0; i < 4; ++i) {
    region.loops[0].segments[static_cast<std::size_t>(i)].name = rectangle_segment(first, i);
  }
  return region;
}

Region circle(int curve, double cx, double cy, double radius) {
  Region region = mitcad::geometry::circle_region(cx, cy, radius);
  region.loops[0].segments[0].name = "c" + std::to_string(curve);
  region.name = "r{c" + std::to_string(curve) + "}";
  return region;
}

ShapePtr extrude(const std::string& feature, std::vector<Region> regions, double start, double end) {
  mitcad::geometry::ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = std::move(regions);
  spec.start = start;
  spec.end = end;
  return mitcad::geometry::extrude(spec);
}

std::string side(const std::string& feature, int first, int i) {
  return mitcad::geometry::face_name(feature, "side", rectangle_segment(first, i));
}

std::string start_cap(const std::string& feature, int first) {
  return mitcad::geometry::face_name(feature, "start", rectangle_region_name(first));
}

std::string end_cap(const std::string& feature, int first) {
  return mitcad::geometry::face_name(feature, "end", rectangle_region_name(first));
}

std::string edge(const std::string& a, const std::string& b) {
  return mitcad::geometry::make_edge_name(a, b);
}

bool has_name(const mitcad::geometry::NameList& names, const std::string& name) {
  return std::find(names.begin(), names.end(), name) != names.end();
}

int faces_named(const mitcad::geometry::Shape& shape, const std::string& name) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    count += has_name(shape.face_names(i), name) ? 1 : 0;
  }
  return count;
}

bool edge_names_unique(const mitcad::geometry::Shape& shape) {
  std::set<std::string> names;
  for (int i = 0; i < shape.edge_count(); ++i) {
    const auto faces = shape.edge_faces(i);
    const bool named_faces = faces[0] >= 0 && faces[1] >= 0 &&
                             !shape.face_names(faces[0]).empty() &&
                             !shape.face_names(faces[1]).empty();
    if (named_faces && shape.edge_name(i).empty()) {
      std::fprintf(stderr, "edge %d between named faces has no name\n", i);
      return false;
    }
    if (!shape.edge_name(i).empty() && !names.insert(shape.edge_name(i)).second) {
      std::fprintf(stderr, "edge name used twice: %s\n", shape.edge_name(i).c_str());
      return false;
    }
    // Every name resolves back to its own edge.
    if (!shape.edge_name(i).empty() && shape.find_edges(shape.edge_name(i)) != std::vector<int>{i}) {
      std::fprintf(stderr, "edge name does not resolve to its edge: %s\n",
                   shape.edge_name(i).c_str());
      return false;
    }
  }
  return true;
}

std::string geometry_cases() {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  std::string out;
  if (_dupenv_s(&value, &length, "MITCAD_GEOMETRY_CASES") == 0 && value != nullptr) {
    out = value;
    std::free(value);
  }
  return out;
#else
  const char* value = std::getenv("MITCAD_GEOMETRY_CASES");
  return value != nullptr ? std::string(value) : std::string();
#endif
}

ShapePtr case_body(const std::string& path, const std::string& feature) {
  std::ifstream in(path, std::ios::binary);
  if (!in) {
    return nullptr;
  }
  std::ostringstream data;
  data << in.rdbuf();
  const std::string bytes = data.str();
  return mitcad::geometry::import_body(mitcad::geometry::read_brep_data(bytes.data(), bytes.size()), feature, 0);
}

} // namespace test
