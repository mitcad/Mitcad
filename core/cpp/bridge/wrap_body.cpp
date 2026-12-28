// SPDX-License-Identifier: MIT
#include "bridge/wrap_body.hpp"

#include <array>
#include <cstddef>
#include <stdexcept>

#include "mitcad/geometry/wrap_body.hpp"
#include "mitcad_bridge/kernel/wrap_body.h"

namespace mitcad::bridge {
namespace {

std::array<double, 3> three(rust::Slice<const double> values) {
  if (values.size() != 3) {
    throw std::invalid_argument("wrap body: a point or a direction of three numbers");
  }
  return {values[0], values[1], values[2]};
}

} // namespace

std::shared_ptr<geometry::Shape> wrap_body(const geometry::Shape& body, rust::Slice<const double> origin,
                                           rust::Slice<const double> along, rust::Slice<const double> away,
                                           double radius, bool full_turn) {
  geometry::WrapBodySpec spec;
  spec.origin = three(origin);
  spec.along = three(along);
  spec.away = three(away);
  spec.radius = radius;
  spec.full_turn = full_turn;
  return geometry::wrap_body(body, spec);
}

rust::Vec<double> wrap_extent(const geometry::Shape& body, rust::Slice<const double> origin,
                              rust::Slice<const double> along, rust::Slice<const double> away, double radius) {
  geometry::WrapBodySpec spec;
  spec.origin = three(origin);
  spec.along = three(along);
  spec.away = three(away);
  spec.radius = radius;
  const geometry::WrapExtent extent = geometry::wrap_extent(body, spec);
  rust::Vec<double> values;
  for (const std::size_t end : {std::size_t{0}, std::size_t{1}}) {
    values.push_back(extent.s[end]);
    values.push_back(extent.t[end]);
    values.push_back(extent.h[end]);
  }
  return values;
}

} // namespace mitcad::bridge
