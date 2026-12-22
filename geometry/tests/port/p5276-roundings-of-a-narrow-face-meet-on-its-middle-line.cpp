// SPDX-License-Identifier: MIT
// Port patch 5276 (mitcad#5276): where two roundings of a face narrower than
// both would drop one of them, the face a strip between parallel faces
// whose two edges make one angle with it (the rims of a plate, of a slot's
// floor), the two meet on the face's middle line instead: each ball
// touches its own face beyond its edge and passes through that line, the
// face vanishes. Before the patch, once the earlier rounding's contact
// reached the other edge (a rounding as wide as the face or wider), or the
// later one's ride on it had no width, the other edge's rounding was
// dropped, the edge left sharp (1650). Where the later rounding's ride on
// the earlier one's contact line has width, 0016's ride stays as it was
// (the bodies stored in the files the `.f3d` import reads are built so).
//
// The reported plate 20 x 20 x 2, the two rims of one side face rounded
// together: with 1 a full round as before; with 1.2, 1.5 and 1.9 0016's
// ride as before, alike in either order; with 2, 2.5 and 3 a pointed
// section symmetric about the plate's middle plane, its tip on the side
// face's middle line, alike in either order, its volume exact; at no radius
// a rim left, the volume falling as the radius grows. One rim alone with 3
// runs over the side face as before (edge overflow, 0011). The eight rims
// of the top and the bottom face: no rim left, the volume falling as the
// radius grows.
//
// Since port patch 5622 two convex roundings of such a strip meet on its
// middle line wherever the ride has width too (geometry.port.5622); these
// tests ask for 5622's RideOnContactLines (the `.f3d` import's), which
// keeps the rides as this patch left them.
//
// The section: a ball of radius r touching the face beyond its edge (r
// from it) and passing through the face of the edge h from the edge (h the
// half width t / 2 of the strip) touches the face beyond c = sqrt(r^2 -
// (r - h)^2) from the edge; between the two faces and its arc it takes
// c (r + h) / 2 - r^2 asin(c / r) / 2 (with h = r: r^2 (1 - pi / 4)).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepPrimAPI_MakeBox.hxx>

#include "port_test.hpp"

namespace {

// The section one rounding of radius r takes where its ball passes through
// the face of its edge h from the edge (the edges at right angles).
double section(double r, double h) {
  const double c = std::sqrt(r * r - (r - h) * (r - h));
  return 0.5 * c * (r + h) - 0.5 * r * r * std::asin(c / r);
}

// The edges of the shape whose middle lies within 1e-6 of p.
std::vector<TopoDS_Edge> edges_at(const TopoDS_Shape& shape, const gp_Pnt& p) {
  return port::edges_where(shape, [&](const gp_Pnt& m) { return m.Distance(p) < 1e-6; });
}

// The plate 20 x 20 x 2 with the two rims of its side face x = 0 rounded
// with r, the top one first or the bottom one.
TopoDS_Shape side_rims_rounded(double r, bool top_first) {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(20, 20, 2).Shape();
  const std::vector<TopoDS_Edge> top = edges_at(plate, gp_Pnt(0, 10, 2));
  const std::vector<TopoDS_Edge> bottom = edges_at(plate, gp_Pnt(0, 10, 0));
  CHECK(top.size() == 1 && bottom.size() == 1);
  if (top.size() != 1 || bottom.size() != 1) {
    return TopoDS_Shape();
  }
  return top_first ? port::rounded_on_contact_lines(plate, {top[0], bottom[0]}, r)
                   : port::rounded_on_contact_lines(plate, {bottom[0], top[0]}, r);
}

void test_plate_rims_meet_on_the_side_faces_middle_line() {
  // (Below half the thickness, 0.9: two roundings beside each other on the
  // side face, as stock.)
  {
    const TopoDS_Shape rounded = side_rims_rounded(0.9, true);
    CHECK(port::valid(rounded));
    if (port::valid(rounded)) {
      CHECK_NEAR_TOL(port::volume_of(rounded), 800.0 - 2.0 * test::fillet_loss(0.9) * 20.0, 1e-7);
      CHECK(port::count_of(rounded, TopAbs_FACE) == 8);
    }
  }
  // The volumes: 1 the full round; 1.2 to 1.9 0016's ride, as before the
  // patch; from 2 on the two meet on the middle line (before, one rim was
  // left sharp: 782.831853 at 2, 769.364991 at 3).
  const struct {
    double radius;
    double volume;
    bool middle;
  } cases[] = {{1.0, 800.0 - 2.0 * section(1.0, 1.0) * 20.0, false},
               {1.2, 788.917866, false},
               {1.5, 786.906283, false},
               {1.9, 784.104597, false},
               {2.0, 800.0 - 2.0 * section(2.0, 1.0) * 20.0, true},
               {2.5, 800.0 - 2.0 * section(2.5, 1.0) * 20.0, true},
               {3.0, 800.0 - 2.0 * section(3.0, 1.0) * 20.0, true}};
  double last = 800.0;
  for (const auto& c : cases) {
    for (const bool top_first : {true, false}) {
      std::printf("  radius %.2f, %s first\n", c.radius, top_first ? "top" : "bottom");
      const TopoDS_Shape rounded = side_rims_rounded(c.radius, top_first);
      CHECK(port::valid(rounded));
      if (!port::valid(rounded)) {
        continue;
      }
      const double volume = port::volume_of(rounded);
      CHECK_NEAR_TOL(volume, c.volume, 1e-7);
      CHECK(volume < last);
      // The side face gone, the two roundings in its place.
      CHECK(port::count_of(rounded, TopAbs_FACE) == 7);
      // Neither rim left; from 2 on the two meet in an edge on the middle
      // line.
      CHECK(edges_at(rounded, gp_Pnt(0, 10, 2)).empty());
      CHECK(edges_at(rounded, gp_Pnt(0, 10, 0)).empty());
      if (c.middle) {
        CHECK(edges_at(rounded, gp_Pnt(0, 10, 1)).size() == 1);
      }
    }
    last = c.volume;
  }
  // (The middle line's volumes: 779.852756, 775.911902 and 772.506923.)
  CHECK_NEAR_TOL(800.0 - 2.0 * section(2.0, 1.0) * 20.0, 779.852756, 1e-9);
  CHECK_NEAR_TOL(800.0 - 2.0 * section(3.0, 1.0) * 20.0, 772.506923, 1e-9);
}

// The reported plate's one-rim fillet: the top rim alone with 3 rolls over
// the side face on the bottom rim (edge overflow), as before.
void test_one_rim_runs_over_the_side_face_as_before() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(20, 20, 2).Shape();
  const std::vector<TopoDS_Edge> top = edges_at(plate, gp_Pnt(0, 10, 2));
  CHECK(top.size() == 1);
  if (top.size() != 1) {
    return;
  }
  const TopoDS_Shape rounded = port::rounded(plate, {top[0]}, 3.0);
  CHECK(port::valid(rounded));
  if (!port::valid(rounded)) {
    return;
  }
  CHECK_NEAR_TOL(port::volume_of(rounded), 800.0 - section(3.0, 2.0) * 20.0, 1e-7);
  CHECK(port::count_of(rounded, TopAbs_FACE) == 6);
}

// How far into the plate the top rim's rounding of one side reaches at
// height z (1 <= z <= 2), r >= 1: its ball's centre c = sqrt(2 r - 1) in
// from the side and r below the top.
double reach_at(double r, double z) {
  const double c = std::sqrt(2.0 * r - 1.0);
  const double d = z - (2.0 - r);
  return c - std::sqrt(std::max(0.0, r * r - d * d));
}

// The material the two side roundings of an upright corner both take,
// integral of reach^2 over the height (Simpson), the top and the bottom
// half alike.
double corner_overlap(double r) {
  const int n = 2000;
  const double step = 1.0 / n;
  double sum = 0.0;
  for (int i = 0; i <= n; ++i) {
    const double w = reach_at(r, 1.0 + i * step);
    sum += w * w * (i == 0 || i == n ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0));
  }
  return 2.0 * sum * step / 3.0;
}

// The eight rims of the plate's top and bottom face. With 1 the full
// rounds, the sides' roundings cut each other at the upright corners (the
// corners' edges stay): the plate less the four sides' sections along their
// 20, plus what two of them take twice at each corner, exact. With 1.01 and
// 1.9 0016's rides, as before the patch (765.779193 and 739.072958). With
// 2 each side's two roundings meet on its middle line (before, every side's
// second rim was dropped: 734.175876, six faces): within 0.1 of the
// sections' model (the corners take some 0.015 less each). The volume falls
// as the radius grows; no rim is left.
void test_eight_rims_of_the_plate() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(20, 20, 2).Shape();
  std::vector<TopoDS_Edge> rims;
  for (const double z : {0.0, 2.0}) {
    for (const gp_Pnt& p : {gp_Pnt(0, 10, z), gp_Pnt(20, 10, z), gp_Pnt(10, 0, z), gp_Pnt(10, 20, z)}) {
      const std::vector<TopoDS_Edge> found = edges_at(plate, p);
      CHECK(found.size() == 1);
      if (found.size() == 1) {
        rims.push_back(found[0]);
      }
    }
  }
  if (rims.size() != 8) {
    return;
  }
  double last = 800.0;
  for (const double r : {1.0, 1.01, 1.9, 2.0}) {
    std::printf("  radius %.2f\n", r);
    const TopoDS_Shape rounded = port::rounded_on_contact_lines(plate, rims, r);
    CHECK(port::valid(rounded));
    if (!port::valid(rounded)) {
      continue;
    }
    const double volume = port::volume_of(rounded);
    const double model = 800.0 - 4.0 * 20.0 * 2.0 * section(r, 1.0) + 4.0 * corner_overlap(r);
    if (r == 1.0) {
      CHECK_NEAR_TOL(volume, model, 1e-7);
    } else if (r == 1.01) {
      CHECK_NEAR_TOL(volume, 765.779193, 1e-7);
    } else if (r == 1.9) {
      CHECK_NEAR_TOL(volume, 739.072958, 1e-7);
    } else {
      CHECK(std::abs(volume - model) < 0.1);
    }
    CHECK(volume < last);
    last = volume;
    // The top, the bottom and the eight roundings; no rim left.
    CHECK(port::count_of(rounded, TopAbs_FACE) == 10);
    for (const double z : {0.0, 2.0}) {
      for (const gp_Pnt& p : {gp_Pnt(0, 10, z), gp_Pnt(20, 10, z), gp_Pnt(10, 0, z), gp_Pnt(10, 20, z)}) {
        CHECK(edges_at(rounded, p).empty());
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("5276", test_plate_rims_meet_on_the_side_faces_middle_line);
MITCAD_PORT_TEST("5276", test_one_rim_runs_over_the_side_face_as_before);
MITCAD_PORT_TEST("5276", test_eight_rims_of_the_plate);
