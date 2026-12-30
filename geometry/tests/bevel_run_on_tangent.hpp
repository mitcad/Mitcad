// SPDX-License-Identifier: MIT
#pragma once

// What a chamfer of the bodies in faces_running_on_tangent.hpp takes or adds
// (mitcad#6388): a chamfer of the distance 1 between two flat faces turned by
// the angle a has a section of sin(a) / 2, a triangle with two sides of 1.

#include "faces_running_on_tangent.hpp"

namespace run_on {

// The integral of sin(a) / 2 along flat_and_ruled's edge from x = 0 to end.
inline double flat_bevel_section(double end) {
  return integral(
      [](double x) {
        const double slope = 0.02 + 0.02 * (kLength - x) * (kLength - x);
        const double along = std::sqrt(1.0 + x * x / 144.0); // the edge's length per x
        return 0.5 * std::sin(std::atan(slope * along)) * along;
      },
      0.0, end);
}

// The volume of the chamfer of the distance d itself along flat_and_ruled's
// edge from x = 0 to end, cut by the wall at x = 6: in each plane across the
// edge the region between the two faces and the straight line through the
// places at d from the edge on them, the faces bent as they are.
inline double flat_bevel_volume(double end, double distance) {
  return integral(
      [distance](double t) {
        const double along = std::sqrt(1.0 + t * t / 144.0); // the edge's length per x
        const double nx = -t / 12.0 / along, ny = 1.0 / along;
        const double bend = 1.0 / (12.0 * along * along * along); // the edge's, towards the ruled face
        const auto   x_at = [t, nx](double s) { return t + s * nx; };
        // The ruled face over the flat one's plane, at s across the edge.
        const auto height = [t, ny, &x_at](double s) {
          const double x = x_at(s), y = t * t / 24.0 + s * ny;
          return (0.02 + 0.02 * (kLength - x) * (kLength - x)) * (y - x * x / 24.0);
        };
        double reach = 0.0, over = distance;
        for (int i = 0; i < 50; ++i) {
          const double s = 0.5 * (reach + over);
          (std::hypot(s, height(s)) < distance ? reach : over) = s;
        }
        const double rise = height(reach);
        return along * integral(
                           [&](double s) {
                             if (x_at(s) > kLength) {
                               return 0.0;
                             }
                             const double line = rise * (s + distance) / (reach + distance);
                             return (line - (s > 0.0 ? height(s) : 0.0)) * (1.0 - bend * s);
                           },
                           -distance, reach);
      },
      0.0, end);
}

// The same along the long way round of ball_and_cylinder(…, low, half).
inline double waist_bevel_section(double low, double half) {
  const double radius   = std::sqrt(100.0 - low * low) - 5.0;
  const auto   on_curve = [radius](double angle) {
    const double x = 5.0 + radius * std::cos(angle), y = radius * std::sin(angle);
    return gp_Pnt(x, y, std::sqrt(100.0 - x * x - y * y));
  };
  const auto area = [&on_curve](double angle) {
    const gp_Vec normal(gp_Pnt(0.0, 0.0, 0.0), on_curve(angle));
    const double step = 1.0e-5;
    return 0.5 * std::sin(normal.Angle(gp_Vec(std::cos(angle), std::sin(angle), 0.0)))
           * on_curve(angle - step).Distance(on_curve(angle + step)) / (2.0 * step);
  };
  return integral(area, half / radius, 2.0 * std::acos(-1.0) - half / radius);
}

} // namespace run_on
