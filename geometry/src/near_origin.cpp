// SPDX-License-Identifier: MIT
#include "near_origin.hpp"

#include <cmath>

#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <gp_Pnt.hxx>

namespace mitcad::geometry::detail {
namespace {

// Bodies nearer to the origin than this (mm) are left where they are: the
// unions that lost a part lay 50 m away and more, none of those at 20 m did.
constexpr double kFarAway = 10000.0;

ShapePtr moved_by(const Shape& shape, const Affine& map) {
  ShapePtr moved = move_shape(shape, map);
  moved->set_unified(shape.unified());
  return moved;
}

} // namespace

std::optional<AtOrigin> at_the_origin(const std::vector<const Shape*>& shapes, const Shape& about) {
  Bnd_Box box;
  BRepBndLib::Add(about.occt(), box, false);
  if (box.IsVoid() || box.IsOpen()) {
    return std::nullopt;
  }
  const gp_Pnt low = box.CornerMin();
  const gp_Pnt high = box.CornerMax();
  // (Whole millimetres: taking them from a coordinate rounds nothing.)
  const double x = std::round(0.5 * (low.X() + high.X()));
  const double y = std::round(0.5 * (low.Y() + high.Y()));
  const double z = std::round(0.5 * (low.Z() + high.Z()));
  if (std::hypot(x, y, z) < kFarAway) {
    return std::nullopt;
  }
  Affine there;
  there.translation = {-x, -y, -z};
  AtOrigin moved;
  moved.back.translation = {x, y, z};
  for (const Shape* shape : shapes) {
    moved.shapes.push_back(moved_by(*shape, there));
  }
  return moved;
}

ShapePtr put_back(const Shape& shape, const AtOrigin& moved) { return moved_by(shape, moved.back); }

} // namespace mitcad::geometry::detail
