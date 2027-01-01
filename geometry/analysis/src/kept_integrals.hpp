// SPDX-License-Identifier: MIT
#pragma once

// Internal: the integrals of large B-spline faces, kept from one body to the
// next (mitcad#7336). A join, a cut or a fillet changes a few faces of a body
// and leaves the others as they were, but every new body was measured by
// integrating all its faces again, and so were its faces' areas: an import's
// replay integrated the same spline faces of thousands of spans 17 times.
//
// A face's integral is kept under everything it is made of (FaceKey): the
// numbers of its surface and of its curves, their order and their shared
// vertices, compared one by one. Not its address: a face changed in place is
// another face here, and a copied one the same. A face that a rigid motion took
// from its surface is asked for where the surface lies (face_sums in
// face_integral.cpp, mitcad#8151). The sums are taken about a
// point of the face's own and moved to the point asked for (FaceSums::normal
// holds what that takes), so that a face measures the same, to the last bit,
// whether its integral was kept or is made anew.

#include <cstddef>
#include <cstdint>
#include <memory>
#include <optional>
#include <vector>

#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>

#include "face_integral.hpp"

namespace mitcad::analysis::detail {

// Raw sums of a face's integral about the reference point: the integrand
// (|N| for the surface, r.N for the volume) times 1, r and r r.
struct Sums {
  double m = 0.0;
  double x = 0.0;
  double y = 0.0;
  double z = 0.0;
  double xx = 0.0;
  double yy = 0.0;
  double zz = 0.0;
  double xy = 0.0;
  double xz = 0.0;
  double yz = 0.0;

  void add(const Sums& other, double weight) {
    m += other.m * weight;
    x += other.x * weight;
    y += other.y * weight;
    z += other.z * weight;
    xx += other.xx * weight;
    yy += other.yy * weight;
    zz += other.zz * weight;
    xy += other.xy * weight;
    xz += other.xz * weight;
    yz += other.yz * weight;
  }
};

// Both integrands' sums, and those of the normal's three coordinates, which
// the volume's sums about another point take: there the integrand is
// (r + d).N = r.N + d.N.
struct FaceSums {
  Sums volume;
  Sums surface;
  Sums normal[3];

  void add(const FaceSums& other, double weight) {
    volume.add(other.volume, weight);
    surface.add(other.surface, weight);
    for (int k = 0; k < 3; ++k) {
      normal[k].add(other.normal[k], weight);
    }
  }
};

// A forward face's sums about `at`, a point of its own, and what they took.
struct KeptIntegral {
  gp_Pnt at;
  FaceSums sums;
  IntegralCost cost;
};

// What a forward face's integral is made of, as numbers.
struct FaceKey {
  std::vector<double> numbers;
  std::uint64_t hash = 0;
};

// The key of a face on a B-spline surface of many spans whose boundary
// curves are lines, B-splines and Bezier curves; empty for any other face,
// whose integral is not kept.
std::optional<FaceKey> face_key(const TopoDS_Face& face);

// The integral kept under the key, null when there is none.
std::shared_ptr<const KeptIntegral> kept_integral(const FaceKey& key);

// Keeps the integral. Those not asked for the longest go when there are many
// (a few thousand faces, 32 MB of keys).
void keep_integral(FaceKey key, std::shared_ptr<const KeptIntegral> integral);

} // namespace mitcad::analysis::detail
