// SPDX-License-Identifier: MIT
#pragma once

// The reported part's block (mitcad#6107, GitHub mitcad/Mitcad#1840), made
// with MitCad's operations in the part's order, for the tests of its shell
// (test_shell_rounding_closing_up_at_a_corner.cpp,
// test_shell_measuring_raises.cpp): a block of 50 x 50 x 30 mm with a 20 mm
// through hole, its four upright edges rounded 10 mm, its front rim (z = 30)
// rounded 2 mm, its back rim (z = 0) bevelled 2 mm at 45 degrees, and a
// 30 mm cut 10 mm deep from the front.

#include <cmath>
#include <functional>
#include <string>
#include <vector>

#include <BRep_Tool.hxx>
#include <Geom_Curve.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test::rounded_corner_block {

namespace geo = mitcad::geometry;

inline constexpr double kSize = 50.0;
inline constexpr double kHeight = 30.0;
inline constexpr double kMiddle = 25.0;
// The volumes of the part's body before its shell and of the shelled one.
inline constexpr double kBlock = 58561.188;
inline constexpr double kShelled = 18731.031782;

// The region's prism from z = start to z = end, its region and segments
// named as a sketch's: r{c<first>,...}.
inline geo::ShapePtr prism(const std::string& feature, geo::Region region, int first, double start, double end) {
  std::string name;
  for (geo::Segment& segment : region.loops.front().segments) {
    segment.name = "c" + std::to_string(first++);
    name += (name.empty() ? "" : ",") + segment.name;
  }
  region.name = "r{" + name + "}";
  geo::ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = {region};
  spec.start = start;
  spec.end = end;
  return geo::extrude(spec);
}

inline geo::ShapePtr drill(const std::string& feature, int curve, double radius, double start) {
  return prism(feature, geo::circle_region(kMiddle, kMiddle, radius), curve, start, kHeight);
}

inline std::vector<std::string> edges_where(const geo::Shape& shape,
                                            const std::function<bool(const gp_Pnt&)>& keep) {
  std::vector<std::string> names;
  for (int i = 0; i < shape.edge_count(); ++i) {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(shape.edge(i), first, last);
    if (!curve.IsNull() && keep(curve->Value(0.5 * (first + last))) && !shape.edge_name(i).empty()) {
      names.push_back(shape.edge_name(i));
    }
  }
  return names;
}

// The edges of the body's outline at the height z: the holes' rims left out.
inline std::vector<std::string> rim_at(const geo::Shape& body, double z) {
  return edges_where(body, [z](const gp_Pnt& p) {
    return std::abs(p.Z() - z) < 1e-6 && std::hypot(p.X() - kMiddle, p.Y() - kMiddle) > 20.0;
  });
}

inline geo::ShapePtr cut(const geo::ShapePtr& body, const geo::ShapePtr& tool) {
  const geo::BooleanResult result = geo::boolean(geo::BooleanOp::Cut, {body.get()}, *tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

inline geo::ShapePtr block() {
  const geo::ShapePtr bored = cut(prism("F2", geo::rectangle_region(0.0, 0.0, kSize, kSize), 1, 0.0, kHeight),
                                  drill("F4", 5, 10.0, -1.0));
  if (!bored) {
    return nullptr;
  }
  const std::vector<std::string> upright = edges_where(*bored, [](const gp_Pnt& p) {
    return std::abs(std::abs(p.X() - kMiddle) - kMiddle) < 1e-6 &&
           std::abs(std::abs(p.Y() - kMiddle) - kMiddle) < 1e-6;
  });
  CHECK(upright.size() == 4);
  const geo::ShapePtr corners = geo::fillet("F5", *bored, upright, 10.0);
  const std::vector<std::string> front = rim_at(*corners, kHeight);
  CHECK(front.size() == 8);
  const geo::ShapePtr rounded = geo::fillet("F6", *corners, front, 2.0);
  const std::vector<std::string> back = rim_at(*rounded, 0.0);
  CHECK(back.size() == 8);
  geo::ChamferSpec bevel;
  bevel.type = geo::ChamferType::DistanceAngle;
  bevel.distance = 2.0;
  bevel.angle = kPi / 4.0;
  const geo::ShapePtr bevelled = geo::chamfer("F7", *rounded, back, bevel);
  return cut(bevelled, drill("F9", 6, 15.0, 20.0));
}

// Whether a note of the shape says `text`.
inline bool noted(const geo::Shape& shape, const std::string& text) {
  for (const std::string& note : shape.notes()) {
    if (note.find(text) != std::string::npos) {
      return true;
    }
  }
  return false;
}

// The block's shell with its back removed, `wall` thick inside.
inline geo::ShellSpec back_removed(double wall) {
  geo::ShellSpec spec;
  spec.faces = {geo::face_name("F2", "start", "r{c1,c2,c3,c4}")};
  spec.inside = wall;
  spec.tangent_chain = false;
  return spec;
}

inline geo::ShapePtr shelled(const geo::Shape& body, double wall) {
  return geo::shell("F10", body, back_removed(wall));
}

} // namespace test::rounded_corner_block
