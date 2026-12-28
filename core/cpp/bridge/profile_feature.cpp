// SPDX-License-Identifier: MIT
#include "bridge/profile_feature.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <stdexcept>
#include <string>

#include <gp_Vec.hxx>

#include "bridge/profile.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/hole.hpp"
#include "mitcad/geometry/reference.hpp"
#include "mitcad/geometry/revolve.hpp"
#include "mitcad/geometry/thread.hpp"
#include "mitcad_bridge/kernel/profile_feature.h"

namespace mitcad::bridge {
namespace {

gp_Pnt point(const std::array<double, 3>& p) { return gp_Pnt(p[0], p[1], p[2]); }
gp_Dir direction(const std::array<double, 3>& d) { return gp_Dir(d[0], d[1], d[2]); }

std::array<double, 3> array(const gp_XYZ& xyz) { return {xyz.X(), xyz.Y(), xyz.Z()}; }

geometry::ShapePtr body_at(const ShapeList& bodies, std::size_t index) {
  if (index >= bodies.size() || !bodies.at(index)) {
    throw std::invalid_argument("a target's body is missing");
  }
  return bodies.at(index);
}

// None for an unset target.
std::optional<geometry::Target> target(const TargetInput& input, const ShapeList& bodies) {
  geometry::Target result;
  result.offset = input.offset;
  switch (input.kind) {
  case TargetKind::Unset:
    return std::nullopt;
  case TargetKind::Plane:
    result.kind = geometry::Target::Kind::Plane;
    result.plane = gp_Pln(point(input.plane_origin), direction(input.plane_normal));
    break;
  case TargetKind::Face:
    result.kind = geometry::Target::Kind::Face;
    result.body = body_at(bodies, input.body);
    result.face = std::string(input.face);
    result.extend = input.extend;
    break;
  case TargetKind::Body:
    result.kind = geometry::Target::Kind::Body;
    result.body = body_at(bodies, input.body);
    result.through = input.through;
    break;
  default:
    throw std::invalid_argument("unknown target kind");
  }
  return result;
}

geometry::ExtrudeSide side(const ExtrudeSideInput& input, const ShapeList& bodies) {
  geometry::ExtrudeSide result;
  // Side two as side one mirrored (mitcad#6958) has neither.
  result.mirrored = is_mirrored(input.target);
  if (!result.mirrored) {
    result.target = target(input.target, bodies);
  }
  result.distance = input.distance;
  result.taper = input.taper;
  if (input.thin) {
    geometry::ThinWall wall;
    wall.location = input.wall_location == 0   ? geometry::WallLocation::Side1
                    : input.wall_location == 3 ? geometry::WallLocation::Both
                    : input.wall_location == 2 ? geometry::WallLocation::Side2
                                               : geometry::WallLocation::Center;
    wall.thickness = input.wall_thickness;
    wall.thickness2 = input.wall_thickness2;
    result.thin = wall;
  }
  result.walls = wall_tapers(input.walls_selected, input.wall_faces, input.wall_tapers);
  return result;
}

AxisOutput axis_output(const gp_Ax1& axis) {
  return AxisOutput{array(axis.Location().XYZ()), array(axis.Direction().XYZ())};
}

} // namespace

std::optional<geometry::Target> target_of(const TargetInput& input, const ShapeList& bodies) {
  return target(input, bodies);
}

bool is_mirrored(const TargetInput& input) { return input.kind == TargetKind::Mirrored; }

std::optional<geometry::WallTapers> wall_tapers(bool selected, const rust::Vec<rust::String>& faces,
                                                const rust::Vec<double>& tapers) {
  if (!selected) {
    return std::nullopt;
  }
  if (faces.size() != tapers.size()) {
    throw std::invalid_argument("each wall to lean needs its angle");
  }
  geometry::WallTapers walls;
  walls.reserve(faces.size());
  for (std::size_t i = 0; i < faces.size(); ++i) {
    walls.push_back(geometry::WallTaper{std::string(faces[i]), tapers[i]});
  }
  return walls;
}

std::shared_ptr<geometry::Shape> extrude_feature(rust::Str feature, const Frame& frame,
                                                 rust::Slice<const Region> regions,
                                                 const ExtrudeFeatureInput& input,
                                                 const ShapeList& bodies) {
  return geometry::extrude_feature(extrude_spec(feature, frame, regions, input, bodies));
}

geometry::ExtrudeFeatureSpec extrude_spec(rust::Str feature, const Frame& frame,
                                          rust::Slice<const Region> regions,
                                          const ExtrudeFeatureInput& input, const ShapeList& bodies) {
  geometry::ExtrudeFeatureSpec spec;
  spec.feature = std::string(feature);
  spec.frame = to_geometry(frame);
  spec.regions = to_geometry(regions);
  spec.direction = direction(input.direction);
  spec.start_offset = input.start_offset;
  spec.start = target(input.start, bodies);
  spec.side1 = side(input.side1, bodies);
  if (input.two_sides) {
    spec.side2 = side(input.side2, bodies);
  }
  spec.direction_by_offset = input.direction_by_offset;
  return spec;
}

std::shared_ptr<geometry::Shape> revolve(rust::Str feature, const Frame& frame,
                                         rust::Slice<const Region> regions, const RevolveInput& input,
                                         const ShapeList& bodies) {
  geometry::RevolveSpec spec;
  spec.feature = std::string(feature);
  spec.frame = to_geometry(frame);
  spec.regions = to_geometry(regions);
  spec.axis = gp_Ax1(point(input.axis_origin), direction(input.axis_direction));
  spec.angle1 = input.angle1;
  if (input.two_sides) {
    spec.angle2 = input.angle2;
  }
  spec.target = target(input.target, bodies);
  return geometry::revolve(spec);
}

std::shared_ptr<geometry::Shape> hole_tool(rust::Str feature, const HoleInput& input,
                                           const ShapeList& bodies) {
  geometry::HoleSpec spec;
  spec.feature = std::string(feature);
  if (input.origins.size() != input.directions.size() || input.origins.size() % 3 != 0) {
    throw std::invalid_argument("the hole positions are not points and directions");
  }
  for (std::size_t i = 0; i + 2 < input.origins.size(); i += 3) {
    spec.positions.emplace_back(gp_Pnt(input.origins[i], input.origins[i + 1], input.origins[i + 2]),
                                gp_Dir(input.directions[i], input.directions[i + 1],
                                       input.directions[i + 2]));
  }
  spec.diameter = input.diameter;
  spec.type = input.shape == 1   ? geometry::HoleType::Counterbore
              : input.shape == 2 ? geometry::HoleType::Countersink
              : input.shape == 3 ? geometry::HoleType::Counterdrill
              : input.shape == 4 ? geometry::HoleType::NutPocket
                                 : geometry::HoleType::Simple;
  // A nut pocket (mitcad#1518): a slot of 0 is none.
  spec.pocket_across_flats = input.pocket_across_flats;
  spec.pocket_depth = input.pocket_depth;
  spec.pocket_angle = input.pocket_angle;
  spec.pocket_offset = input.pocket_offset;
  if (input.pocket_slot > 0.0) {
    spec.pocket_slot = input.pocket_slot;
  }
  if (!input.pocket_slot_ends.empty()) {
    if (input.pocket_slot_ends.size() != input.origins.size()) {
      throw std::invalid_argument("the insertion slot ends do not match the hole positions");
    }
    for (std::size_t i = 0; i + 2 < input.pocket_slot_ends.size(); i += 3) {
      spec.pocket_slot_ends.push_back({input.pocket_slot_ends[i], input.pocket_slot_ends[i + 1],
                                      input.pocket_slot_ends[i + 2]});
    }
  }
  spec.pocket_only = input.pocket_only;
  // Print bridging (mitcad#1516): a flag per position.
  spec.bridging = input.bridging == 1   ? geometry::Bridging::Sacrificial
                  : input.bridging == 2 ? geometry::Bridging::Stepped
                                        : geometry::Bridging::None;
  spec.bridge_layer = input.bridge_layer;
  for (const std::uint8_t bridged : input.bridged) {
    spec.bridged.push_back(bridged != 0);
  }
  spec.taper = input.taper;
  spec.counterbore_diameter = input.counterbore_diameter;
  spec.counterbore_depth = input.counterbore_depth;
  spec.countersink_diameter = input.countersink_diameter;
  spec.countersink_angle = input.countersink_angle;
  spec.flat = input.flat;
  if (!input.flat) {
    spec.tip_angle = input.tip_angle;
  }
  spec.depth = input.depth;
  // A press fit's section (mitcad#1517).
  spec.press_fit = input.press_fit == 1   ? geometry::PressFit::Polygon
                   : input.press_fit == 2 ? geometry::PressFit::CrushRibs
                                          : geometry::PressFit::None;
  spec.press_fit_count = static_cast<int>(input.press_fit_count);
  spec.press_fit_inner = input.press_fit_inner;
  spec.press_fit_bore = input.press_fit_bore;
  spec.press_fit_angle = input.press_fit_angle;
  // A print shape's roofs (mitcad#1515): a zero vector leaves its hole round.
  if (!input.print_roofs.empty()) {
    if (input.print_roofs.size() != input.origins.size()) {
      throw std::invalid_argument("the print shape has no roof direction for every hole");
    }
    for (std::size_t i = 0; i + 2 < input.print_roofs.size(); i += 3) {
      const gp_Vec roof(input.print_roofs[i], input.print_roofs[i + 1], input.print_roofs[i + 2]);
      if (roof.Magnitude() > 0.5) {
        spec.roofs.emplace_back(gp_Dir(roof));
      } else {
        spec.roofs.emplace_back(std::nullopt);
      }
    }
    spec.roof_sag = input.print_roof_sag;
  }
  switch (input.extent) {
  case 1:
  case 4:
    spec.extent = input.extent == 4 ? geometry::HoleExtent::ToNext : geometry::HoleExtent::ThroughAll;
    for (std::size_t i = 0; i < input.through; ++i) {
      spec.bodies.push_back(body_at(bodies, i));
    }
    break;
  case 2:
  case 3:
    spec.extent = geometry::HoleExtent::Target;
    spec.target = target(input.target, bodies);
    spec.follow_target = input.extent == 3;
    break;
  default:
    spec.extent = geometry::HoleExtent::Distance;
    break;
  }
  return geometry::hole_tool(spec);
}

namespace {

// The geometry library's spec of a thread (modeled_thread, threaded_shell).
geometry::ThreadSpec thread_spec(rust::Str feature, const ThreadInput& input) {
  geometry::ThreadSpec spec;
  spec.feature = std::string(feature);
  for (const rust::String& face : input.faces) {
    spec.faces.emplace_back(face);
  }
  spec.pitch = input.pitch;
  spec.major = input.major;
  spec.minor = input.minor;
  spec.pitch_diameter = input.pitch_diameter;
  spec.right_handed = input.right_handed;
  spec.angle = input.angle;
  spec.full_length = input.full_length;
  spec.length = input.length;
  spec.offset = input.offset;
  spec.high_end = input.high_end;
  spec.radial_clearance = input.radial_clearance;
  spec.flank_clearance = input.flank_clearance;
  spec.groove = input.groove;
  spec.chamfer = input.chamfer;
  spec.chamfer_angle = input.chamfer_angle;
  spec.chamfer_diameter = input.chamfer_diameter;
  for (const std::uint8_t ends : input.chamfer_ends) {
    spec.chamfer_ends.push_back({(ends & 1U) != 0, (ends & 2U) != 0, (ends & 4U) != 0, (ends & 8U) != 0});
  }
  spec.taper = input.taper;
  spec.taper_high_end = input.taper_high_end;
  for (const double turned : input.angles) {
    spec.angles.push_back(turned);
  }
  spec.starts = static_cast<int>(input.starts);
  spec.flank_angle = input.flank_angle;
  spec.flat_ends = input.flat_ends;
  // A fade (mitcad#3136).
  spec.fade_length = input.fade_length;
  for (const std::uint8_t ends : input.fade_ends) {
    spec.fade_ends.push_back({(ends & 1U) != 0, (ends & 2U) != 0});
  }
  // An undercut (mitcad#3137).
  spec.undercut_width = input.undercut_width;
  spec.undercut_diameter = input.undercut_diameter;
  spec.undercut_radius = input.undercut_radius;
  spec.undercut_angle = input.undercut_angle;
  for (const std::uint8_t ends : input.undercut_ends) {
    spec.undercut_ends.push_back({(ends & 1U) != 0, (ends & 2U) != 0});
  }
  // How the grooves meet it (mitcad#5242).
  spec.undercut_flat_ends = input.undercut_flat_ends;
  // Rounded crests and roots (mitcad#4160).
  spec.rounding = input.rounding;
  // Its faces whole (mitcad#4833).
  spec.whole_faces = input.whole_faces;
  return spec;
}

} // namespace

std::shared_ptr<geometry::Shape> modeled_thread(rust::Str feature, const geometry::Shape& body,
                                                const ThreadInput& input) {
  return geometry::modeled_thread(body, thread_spec(feature, input));
}

std::shared_ptr<geometry::Shape> threaded_shell(rust::Str shell, rust::Str thread, const geometry::Shape& threaded,
                                                const geometry::Shape& plain, const geometry::Shape& hollow_plain,
                                                const ThreadInput& input, double wall) {
  return geometry::threaded_shell(std::string(shell), threaded, plain, hollow_plain, thread_spec(thread, input), wall);
}

PlaneOutput face_plane(const geometry::Shape& shape, rust::Str face) {
  const gp_Pln plane = geometry::face_plane(shape, std::string(face));
  return PlaneOutput{array(plane.Location().XYZ()), array(plane.Axis().Direction().XYZ())};
}

CylinderOutput face_cylinder(const geometry::Shape& shape, rust::Str face) {
  const geometry::CylinderFace cylinder = geometry::face_cylinder(shape, std::string(face));
  return CylinderOutput{axis_output(cylinder.axis), cylinder.radius, cylinder.length, cylinder.internal};
}

} // namespace mitcad::bridge
