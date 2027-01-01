// SPDX-License-Identifier: MIT
// Port patch 7976: a closed rim that a hole breaks, rounded wider than the hole
// reaches into the face, the hole's seam inside the body (mitcad#7976).
//
// A disc of radius 30, 25 high, with a hole of 1.6 about (0, 29.8), 12.5 deep,
// which reaches 1.8 into the top and breaks its rim. The rim is one contour, and
// both ends of its rounding meet over the hole. The boolean leaves the hole's wall
// as two faces, split along the hole's seam, wherever that lies inside the
// body: rounded with 3.2 the solid was not valid, and with 2.2 it was valid
// and 0.037 mm3 too large. The wall bulges past the rounding's ends from 6 to -12
// degrees and from 174 to 192, and the seam lies in the bulge too. The disc's own
// seam is under the hole, where the rim is one edge, or away from it, where it is
// two. With the hole's seam off the body the wall is one face, and with 1.0 the
// rounding ends on the hole's rim: both were right.
//
// A hole of 1.8 with its axis 1 inside the rim, whose wall reaches 0.27 past its
// mouth on both sides.
//
// Each result is one valid solid with the volume of the whole rim rounded first
// and the hole cut after it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// A cylinder about (0, y) from z up, its seam at `seam` degrees from the x axis.
TopoDS_Shape cylinder(double y, double z, double radius, double height, double seam) {
  const double turn = seam * std::acos(-1.0) / 180.0;
  const gp_Ax2 axes(gp_Pnt(0.0, y, z), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0.0));
  return BRepPrimAPI_MakeCylinder(axes, radius, height).Shape();
}

struct Disc {
  double radius, height;
  double hole;   // the hole's radius
  double inside; // its axis from the rim
};

// The edges of the disc's top rim.
std::vector<TopoDS_Edge> rim_of(const TopoDS_Shape& body, const Disc& disc) {
  std::vector<TopoDS_Edge> rim;
  for (const TopoDS_Edge& edge :
       port::edges_where(body, [&](const gp_Pnt& p) { return std::abs(p.Z() - disc.height) < 1e-6; })) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - disc.radius) < 1e-6) {
      rim.push_back(edge);
    }
  }
  return rim;
}

TopoDS_Shape less_hole(const TopoDS_Shape& body, const Disc& disc, double seam) {
  const double depth = 0.5 * disc.height;
  return BRepAlgoAPI_Cut(body, cylinder(disc.radius - disc.inside, disc.height - depth, disc.hole, depth, seam)).Shape();
}

// The volume of the disc rounded all round with r, less the hole.
double wanted_volume(const Disc& disc, double r) {
  const TopoDS_Shape whole = cylinder(0.0, 0.0, disc.radius, disc.height, -90.0);
  const TopoDS_Shape first = port::rounded(whole, rim_of(whole, disc), r);
  CHECK(port::valid(first));
  if (first.IsNull()) {
    return 0.0;
  }
  const TopoDS_Shape exact = less_hole(first, disc, 90.0);
  CHECK(port::valid(exact));
  return port::volume_of(exact);
}

// The rim rounded with r, the disc's seam and the hole's at these degrees.
void check_rim(const Disc& disc, double r, double disc_seam, double hole_seam, double wanted) {
  const TopoDS_Shape body = less_hole(cylinder(0.0, 0.0, disc.radius, disc.height, disc_seam), disc, hole_seam);
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> rim = rim_of(body, disc);
  CHECK(rim.size() == (disc_seam == 90.0 ? 1u : 2u));
  const double       before = port::volume_of(body);
  const TopoDS_Shape result = port::rounded(body, rim, r);
  const bool         valid  = port::valid(result);
  const double       volume = result.IsNull() ? 0.0 : port::volume_of(result);
  std::printf("hole %.1f, radius %.1f, the disc's seam at %.0f, the hole's at %.0f: %s, volume %.6f of %.6f, %d faces\n",
              disc.hole, r, disc_seam, hole_seam, valid ? "valid" : "not valid", volume, wanted,
              result.IsNull() ? 0 : port::count_of(result, TopAbs_FACE));
  CHECK(valid);
  if (result.IsNull()) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(std::abs(volume - wanted) <= 1e-3);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

void test_disc_rim_over_a_hole() {
  const Disc   disc{30.0, 25.0, 1.6, 0.2};
  const double wide = wanted_volume(disc, 3.2);
  for (const double disc_seam : {0.0, 90.0}) {
    for (const double hole_seam : {90.0, 0.0, 3.0, -80.0, -90.0, 175.0, 180.0, 188.0}) {
      check_rim(disc, 3.2, disc_seam, hole_seam, wide);
    }
  }
  const double narrower = wanted_volume(disc, 2.2);
  for (const double disc_seam : {0.0, 90.0}) {
    for (const double hole_seam : {-90.0, 0.0}) {
      check_rim(disc, 2.2, disc_seam, hole_seam, narrower);
    }
  }
  check_rim(disc, 1.0, 90.0, -80.0, wanted_volume(disc, 1.0));
}

void test_disc_rim_over_a_hole_more_than_half_inside() {
  const Disc   disc{20.0, 12.0, 1.8, 1.0};
  const double wanted = wanted_volume(disc, 3.2);
  for (const double disc_seam : {0.0, 90.0}) {
    for (const double hole_seam : {-90.0, 0.0}) {
      check_rim(disc, 3.2, disc_seam, hole_seam, wanted);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7976", test_disc_rim_over_a_hole);
MITCAD_PORT_TEST("7976", test_disc_rim_over_a_hole_more_than_half_inside);
