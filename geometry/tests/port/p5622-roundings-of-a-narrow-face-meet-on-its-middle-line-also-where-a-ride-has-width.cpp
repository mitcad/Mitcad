// SPDX-License-Identifier: MIT
// Port patch 5622 (mitcad#5622): two convex roundings of a strip between
// parallel faces (the rims of a plate's side face) that together reach
// across it meet on the strip's middle line at every radius above half its
// width, also where port patch 0016's ride has width (between half and the
// full width; 5276 took the middle line only from the full width on). The
// section is symmetric about the plate's middle plane, the same in either
// order of the edges, and continuous in the radius. With
// RideOnContactLines (the `.f3d` import's) 0016's lopsided ride stays.
//
// The plate of the report, 40 x 20 x 2, the two rims of its 20 mm side face
// x = 40 rounded together: 0.9 two roundings beside each other as stock;
// from 1 on the section a ball of radius r touching the face beyond its
// edge and passing through the side face's middle line takes, exact:
// c (r + 1) / 2 - r^2 asin(c / r) / 2 with c = sqrt(2 r - 1), each rounding
// along the 20 mm; the halves below and above the middle plane alike; from
// just above 1 one edge on the middle line where the two meet. 1 and 3 in
// both orders. With RideOnContactLines at 1.5, 0016's ride (1586.906283, the
// halves 796.281 and 790.626 the one way, swapped the other).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepPrimAPI_MakeBox.hxx>

#include "port_test.hpp"

namespace {

// The section one rounding of radius r >= 1 takes where its ball passes
// through the side face's middle line, 1 from the edge.
double middle_section(double r) {
  const double c = std::sqrt(2.0 * r - 1.0);
  return 0.5 * c * (r + 1.0) - 0.5 * r * r * std::asin(c / r);
}

// The plate's volume with both rims of the side face rounded with r.
double expected_volume(double r) {
  return 1600.0 - 2.0 * 20.0 * (r < 1.0 ? test::fillet_loss(r) : middle_section(r));
}

// The edges of the shape whose middle lies within 1e-6 of p.
std::vector<TopoDS_Edge> edges_at(const TopoDS_Shape& shape, const gp_Pnt& p) {
  return port::edges_where(shape, [&](const gp_Pnt& m) { return m.Distance(p) < 1e-6; });
}

// The plate with the two rims of its side face x = 40 rounded with r, the
// top one first or the bottom one; with `contact`, RideOnContactLines.
TopoDS_Shape side_rims_rounded(double r, bool top_first, bool contact) {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(40, 20, 2).Shape();
  const std::vector<TopoDS_Edge> top = edges_at(plate, gp_Pnt(40, 10, 2));
  const std::vector<TopoDS_Edge> bottom = edges_at(plate, gp_Pnt(40, 10, 0));
  CHECK(top.size() == 1 && bottom.size() == 1);
  if (top.size() != 1 || bottom.size() != 1) {
    return TopoDS_Shape();
  }
  const std::vector<TopoDS_Edge> edges =
      top_first ? std::vector<TopoDS_Edge>{top[0], bottom[0]} : std::vector<TopoDS_Edge>{bottom[0], top[0]};
  return contact ? port::rounded_on_contact_lines(plate, edges, r) : port::rounded(plate, edges, r);
}

// The volume of the shape below (or above) the plate's middle plane z = 1.
double half_volume(const TopoDS_Shape& shape, bool lower) {
  const TopoDS_Shape half = BRepPrimAPI_MakeBox(gp_Pnt(-1, -1, lower ? -1 : 1), gp_Pnt(42, 22, lower ? 1 : 3)).Shape();
  BRepAlgoAPI_Common common(shape, half);
  if (!common.IsDone() || common.HasErrors()) {
    return -1.0;
  }
  return port::volume_of(common.Shape());
}

void test_side_rims_meet_on_the_middle_line_at_every_radius() {
  double last = 1600.0;
  for (const double r : {0.9, 1.0, 1.01, 1.2, 1.5, 1.9, 1.99, 2.0, 2.5, 3.0}) {
    for (const bool top_first : {true, false}) {
      std::printf("  radius %.2f, %s first\n", r, top_first ? "top" : "bottom");
      const TopoDS_Shape rounded = side_rims_rounded(r, top_first, false);
      CHECK(port::valid(rounded));
      if (!port::valid(rounded)) {
        continue;
      }
      const double volume = port::volume_of(rounded);
      CHECK_NEAR_TOL(volume, expected_volume(r), 1e-7);
      CHECK(volume < last);
      CHECK(port::max_tolerance(rounded) < 1e-5);
      // Symmetric about the middle plane.
      const double lower = half_volume(rounded, true);
      const double upper = half_volume(rounded, false);
      CHECK(lower > 0.0 && upper > 0.0);
      CHECK_NEAR_TOL(lower, upper, 1e-6);
      // Neither rim left; above half the thickness the side face gone and
      // the two roundings meeting in an edge on its middle line.
      CHECK(edges_at(rounded, gp_Pnt(40, 10, 2)).empty());
      CHECK(edges_at(rounded, gp_Pnt(40, 10, 0)).empty());
      if (r > 1.0) {
        CHECK(port::count_of(rounded, TopAbs_FACE) == 7);
        CHECK(edges_at(rounded, gp_Pnt(40, 10, 1)).size() == 1);
      }
    }
    last = expected_volume(r);
  }
  // (Continuous: 1591.415927 at 1, 1579.939 at 1.99, 1579.852756 at 2.)
  CHECK_NEAR_TOL(expected_volume(1.0), 1591.415927, 1e-6);
  CHECK_NEAR_TOL(expected_volume(2.0), 1579.852756, 1e-6);
  CHECK(std::abs(expected_volume(1.99) - expected_volume(2.0)) < 0.1);
}

// RideOnContactLines: 0016's ride as before the patch, lopsided, the halves
// swapped with the order of the edges.
void test_contact_line_rides_keep_the_lopsided_section() {
  double lower_first = 0.0;
  for (const bool top_first : {true, false}) {
    const TopoDS_Shape rounded = side_rims_rounded(1.5, top_first, true);
    CHECK(port::valid(rounded));
    if (!port::valid(rounded)) {
      continue;
    }
    CHECK_NEAR_TOL(port::volume_of(rounded), 1586.906283, 1e-6);
    const double lower = half_volume(rounded, true);
    const double upper = half_volume(rounded, false);
    CHECK(std::abs(lower - upper) > 1.0);
    if (top_first) {
      lower_first = lower;
    } else {
      CHECK_NEAR_TOL(upper, lower_first, 1e-6);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("5622", test_side_rims_meet_on_the_middle_line_at_every_radius);
MITCAD_PORT_TEST("5622", test_contact_line_rides_keep_the_lopsided_section);
