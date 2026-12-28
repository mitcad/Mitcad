// SPDX-License-Identifier: MIT
#include "bridge/step_tree.hpp"

#include <cstddef>
#include <cstdint>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/io/step.hpp"
#include "mitcad_bridge/kernel/step_tree.h"

namespace mitcad::bridge {
namespace {

io::Placement placement_of(const TreePlacement& from) {
  io::Placement placement;
  for (std::size_t r = 0; r < 3; ++r) {
    for (std::size_t c = 0; c < 3; ++c) {
      placement.rotation[r][c] = from.rotation[3 * r + c];
    }
    placement.translation[r] = from.translation[r];
  }
  placement.name = std::string(from.name);
  return placement;
}

io::LengthUnit length_unit(TreeUnit unit) {
  switch (unit) {
  case TreeUnit::Centimeter:
    return io::LengthUnit::Centimeter;
  case TreeUnit::Meter:
    return io::LengthUnit::Meter;
  case TreeUnit::Inch:
    return io::LengthUnit::Inch;
  case TreeUnit::Foot:
    return io::LengthUnit::Foot;
  default:
    return io::LengthUnit::Millimeter;
  }
}

std::uint8_t reason_of(io::StepUnwritten::Why why) {
  switch (why) {
  case io::StepUnwritten::Why::PickNotWritten:
    return 0;
  case io::StepUnwritten::Why::SeveralParts:
    return 1;
  case io::StepUnwritten::Why::DatumMissing:
    return 2;
  case io::StepUnwritten::Why::KindUnknown:
    break;
  }
  return 3;
}

} // namespace

rust::Vec<TreeUnwritten> write_step_tree(rust::Str path, const ShapeList& shapes,
                                         rust::Slice<const TreeBody> bodies,
                                         rust::Slice<const TreeDefinition> definitions,
                                         const AnnotationList& annotations, rust::Slice<const TreeView> views,
                                         bool ap242, TreeUnit unit) {
  if (shapes.size() != bodies.size()) {
    throw std::invalid_argument("write_step_tree: one body per shape is needed");
  }
  io::StepTree tree;
  for (const TreeDefinition& from : definitions) {
    if (from.first_body > bodies.size() || from.body_count > bodies.size() - from.first_body) {
      throw std::invalid_argument("write_step_tree: a definition's bodies are not in the list");
    }
    io::StepTree::Definition definition;
    definition.name = std::string(from.name);
    for (std::size_t i = from.first_body; i < from.first_body + from.body_count; ++i) {
      const TreeBody& info = bodies[i];
      io::Body body;
      body.name = std::string(info.name);
      body.shape = shapes.at(i)->occt();
      if (info.has_color) {
        body.color = io::Color{info.color[0], info.color[1], info.color[2]};
      }
      for (const TreeFaceColor& face : info.face_colors) {
        body.face_colors.push_back(
            io::FaceColor{face.face, io::Color{face.color[0], face.color[1], face.color[2]}});
      }
      for (const TreePlacement& placement : info.placements) {
        body.placements.push_back(placement_of(placement));
      }
      definition.bodies.push_back(std::move(body));
    }
    definition.body_product = from.body_product;
    for (const TreeInstance& instance : from.instances) {
      definition.instances.push_back(io::StepTree::Instance{instance.definition, placement_of(instance.placement)});
    }
    if (from.first_annotation > annotations.items.size() ||
        from.annotation_count > annotations.items.size() - from.first_annotation) {
      throw std::invalid_argument("write_step_tree: a definition's annotations are not in the list");
    }
    for (std::size_t i = 0; i < from.annotation_count; ++i) {
      definition.annotations.push_back(annotations.items[from.first_annotation + i]);
    }
    tree.definitions.push_back(std::move(definition));
  }
  for (const TreeView& from : views) {
    io::StepView view;
    view.name = std::string(from.name);
    view.eye = from.eye;
    view.target = from.target;
    view.up = from.up;
    view.height = from.height;
    for (const std::size_t annotation : from.annotations) {
      view.annotations.push_back(annotation);
    }
    tree.views.push_back(std::move(view));
  }
  const std::vector<io::StepUnwritten> unwritten = io::write_step_tree(
      std::string(path), tree,
      io::StepWriteOptions{ap242 ? io::StepSchema::AP242 : io::StepSchema::AP214, length_unit(unit)});
  rust::Vec<TreeUnwritten> out;
  for (const io::StepUnwritten& one : unwritten) {
    TreeUnwritten to;
    to.definition = one.definition;
    to.annotation = one.annotation;
    to.reason = reason_of(one.why);
    to.picture = one.picture;
    out.push_back(to);
  }
  return out;
}

} // namespace mitcad::bridge
