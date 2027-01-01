// SPDX-License-Identifier: MIT
#include "bridge/query.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <string>
#include <utility>
#include <vector>

#include <TopExp_Explorer.hxx>

#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/transform.hpp"
#include "mitcad_bridge/kernel/query.h"

namespace mitcad::bridge {
namespace {

std::array<double, 3> xyz(const gp_Pnt& p) { return {p.X(), p.Y(), p.Z()}; }

} // namespace

rust::Vec<FaceInfo> faces(const geometry::Shape& shape) {
  rust::Vec<FaceInfo> result;
  for (const geometry::FaceInfo& face : geometry::face_infos(shape)) {
    FaceInfo info;
    for (const std::string& name : face.names) {
      info.names.push_back(rust::String(name));
    }
    info.surface = rust::String(face.surface);
    info.area = face.area;
    result.push_back(std::move(info));
  }
  return result;
}

rust::Vec<EdgeInfo> edges(const geometry::Shape& shape) {
  rust::Vec<EdgeInfo> result;
  for (const geometry::EdgeInfo& edge : geometry::edge_infos(shape)) {
    EdgeInfo info;
    info.name = rust::String(edge.name);
    info.curve = rust::String(edge.curve);
    info.length = edge.length;
    result.push_back(std::move(info));
  }
  return result;
}

MassProperties mass_properties(const geometry::Shape& shape) {
  const geometry::MassProperties props = geometry::mass_properties(shape);
  MassProperties result;
  result.volume = props.volume;
  result.area = props.area;
  result.center = xyz(props.center);
  return result;
}

MassProperties fixed_point_properties(const geometry::Shape& shape) {
  const geometry::MassProperties props = geometry::fixed_point_properties(shape);
  MassProperties result;
  result.volume = props.volume;
  result.area = props.area;
  result.center = xyz(props.center);
  return result;
}

double signed_volume_about(const geometry::Shape& shape, std::array<double, 3> at) {
  return geometry::signed_volume_about(shape, gp_Pnt(at[0], at[1], at[2]));
}

SecondMoments second_moments(const geometry::Shape& shape) {
  SecondMoments result;
  result.values = geometry::second_moments(shape);
  return result;
}

VertexMean vertex_mean(const geometry::Shape& shape) {
  const geometry::VertexMean mean = geometry::vertex_mean(shape);
  VertexMean result;
  result.point = xyz(mean.point);
  result.count = mean.count;
  return result;
}

BoundingBox bounding_box(const geometry::Shape& shape) {
  const geometry::BoundingBox box = geometry::bounding_box(shape);
  BoundingBox result;
  result.empty = box.empty;
  result.min = xyz(box.min);
  result.max = xyz(box.max);
  return result;
}

BoundingBox placed_bounding_box(const geometry::Shape& shape, std::array<double, 9> linear,
                                std::array<double, 3> translation) {
  geometry::Affine placement;
  for (std::size_t i = 0; i < 9; ++i) {
    placement.linear[i / 3][i % 3] = linear[i];
  }
  placement.translation = translation;
  const geometry::BoundingBox box = geometry::placed_bounding_box(shape, placement);
  BoundingBox result;
  result.empty = box.empty;
  result.min = xyz(box.min);
  result.max = xyz(box.max);
  return result;
}

BoundingBox enclosing_box(const geometry::Shape& shape) {
  const geometry::BoundingBox box = geometry::enclosing_box(shape);
  BoundingBox result;
  result.empty = box.empty;
  result.min = xyz(box.min);
  result.max = xyz(box.max);
  return result;
}

std::size_t count_edges(const geometry::Shape& shape, rust::Str name) {
  return shape.find_edges(std::string(name)).size();
}

std::size_t count_faces(const geometry::Shape& shape, rust::Str name) {
  // The faces a reference matches, without find_faces' geometric order:
  // that measures every face when several match, 5 s for the 8316 faces
  // of a crossed knurl (mitcad#4861), and a count needs no order.
  return shape.matching_faces(std::string(name)).size();
}

std::unique_ptr<ShapeList> solids(const geometry::Shape& shape) {
  auto list = new_shape_list();
  for (auto& solid : geometry::solids(shape)) {
    list->push(std::move(solid));
  }
  return list;
}

std::size_t solid_count(const geometry::Shape& shape) {
  std::size_t count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

namespace {

std::vector<int> indices(rust::Slice<const std::uint32_t> items) {
  std::vector<int> result;
  result.reserve(items.size());
  for (const std::uint32_t i : items) {
    result.push_back(static_cast<int>(i));
  }
  return result;
}

rust::Vec<BoundingBox> boxes(const std::vector<geometry::BoundingBox>& found) {
  rust::Vec<BoundingBox> result;
  for (const geometry::BoundingBox& box : found) {
    BoundingBox out;
    out.empty = box.empty;
    out.min = xyz(box.min);
    out.max = xyz(box.max);
    result.push_back(out);
  }
  return result;
}

} // namespace

rust::Vec<BoundingBox> face_bounding_boxes(const geometry::Shape& shape, rust::Slice<const std::uint32_t> faces) {
  return boxes(geometry::face_bounding_boxes(shape, indices(faces)));
}

rust::Vec<BoundingBox> edge_bounding_boxes(const geometry::Shape& shape, rust::Slice<const std::uint32_t> edges) {
  return boxes(geometry::edge_bounding_boxes(shape, indices(edges)));
}

rust::Vec<BoundingBox> bounding_boxes(const ShapeList& shapes) {
  return boxes(geometry::bounding_boxes(shapes.items()));
}

rust::Vec<FaceInfo> face_name_lists(const geometry::Shape& shape) {
  // The names the shape keeps by face index: nothing is measured, unlike
  // `faces` (geometry::face_infos measures every face's area).
  rust::Vec<FaceInfo> result;
  const int count = shape.face_count();
  result.reserve(static_cast<std::size_t>(count));
  for (int i = 0; i < count; ++i) {
    FaceInfo info;
    for (const std::string& name : shape.face_names(i)) {
      info.names.push_back(rust::String(name));
    }
    info.area = 0.0;
    result.push_back(std::move(info));
  }
  return result;
}

} // namespace mitcad::bridge
