// SPDX-License-Identifier: MIT
#pragma once

#include <string>

#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

struct InsertionPrism {
  ShapePtr shape;
  bool axis_covers_silhouette;
};

// The silhouette of an already placed part, swept from its axis plane or
// its back to the exit plane `travel` from `axis_at` along `direction`.
// The planes are perpendicular to the direction. Reports whether the
// part's section in the axis plane covers the whole silhouette.
InsertionPrism insertion_prism(const std::string& feature, const Shape& part, const gp_Pnt& axis_at,
                               const gp_Vec& direction, double travel, bool from_back);

} // namespace mitcad::geometry
