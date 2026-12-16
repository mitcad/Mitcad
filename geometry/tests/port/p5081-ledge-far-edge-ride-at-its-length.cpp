// SPDX-License-Identifier: MIT
// Port patch 5081: the start of a rounding whose ball rides on a ledge's far
// edge (port patch 0011's edge overflow) found at every radius
// (mitcad#5081, follow-up of mitcad#5029).
//
// A block 20 x 34 x 16 with a pocket (x -1..14.4, y -1..36, z 1.6 up) that
// leaves a wall at x = 14.4, and a ledge 2 wide (x 12.4..14.4), 1 long
// (y 25..26) and 3 high (z 1.6..4.6) against the wall. The ledge's top edge
// along the wall (concave) is rounded with R > 2: the contact on the ledge's
// top would lie R from the wall, past its far edge 2 away, so the ball rides
// on the far edge: its centre R from the wall and h = sqrt(4R - 4) above the
// top. The ledge's top vanishes; the volume added is the section between
// the wall, the top and the ball, 2h - (integral of sqrt(R^2 - t^2) over t
// from -R to 2 - R), times the ledge's length 1.
//
// Radii 2.5, 2.9 and 3.1 built; 3.0 failed ("faulty contour": the walk
// found no section from its start). The start's search goes from the
// ledge's top over its far edge and front onto the pocket's floor, where
// the ball in the floor's corner with the wall cuts into the faces passed
// and is not taken: the top's side rolls on the far edge. At R = 3, the
// ledge's height, that rejected ball touches the wall exactly on the
// rounded edge (z = 4.6), ON the wall, and the wall's start point became
// that point instead of the contact 4.6 + R up the wall; at 2.9 it lay
// below the edge, outside the wall, and the earlier contact was kept. With
// the patch the wall's side starts from its contact before the rejected
// section, and 3.0 builds as its neighbours do (in the OCCT lab the volume
// added matched the integral below to 1e-5 at all four radii 2.5 to 3.1).
//
// The same at mitcad#5029's cap in a pocket's corner (port patch 5029's
// test body: the ledge's strip with a quarter disc of radius 2 filling the
// corner beyond it), whose rounding failed at exactly 3.0 with or without
// patch 5029: the cap's chain (the line along the wall and the arc) and the
// line alone, each rounded with 3.0, now valid with the volume of patch
// 5029's test (3.3671 in the OCCT lab).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

TopoDS_Shape ledge_in_pocket() {
  const TopoDS_Shape block  = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 20.0, 34.0, 16.0).Shape();
  const TopoDS_Shape pocket = BRepPrimAPI_MakeBox(gp_Pnt(-1.0, -1.0, 1.6), 15.4, 37.0, 16.0).Shape();
  const TopoDS_Shape ledge  = BRepPrimAPI_MakeBox(gp_Pnt(12.4, 25.0, 1.6), 2.0, 1.0, 3.0).Shape();
  const TopoDS_Shape fused  = BRepAlgoAPI_Fuse(BRepAlgoAPI_Cut(block, pocket).Shape(), ledge).Shape();
  ShapeUpgrade_UnifySameDomain unify(fused, true, true, false);
  unify.Build();
  return unify.Shape();
}

// The planar faces of a shape in the plane z = 4.6 (the ledge's top).
int faces_on_ledge_top(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer e(shape, TopAbs_FACE); e.More(); e.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(e.Current()));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (plane.Axis().Direction().IsParallel(gp::DZ(), 1e-9) && std::abs(plane.Location().Z() - 4.6) < 1e-7) {
      ++count;
    }
  }
  return count;
}

// The section's area between the wall, the ledge's top and the ball riding
// on the far edge.
double added_section(double r) {
  const double h         = std::sqrt(4.0 * r - 4.0);
  const auto   primitive = [r](double t) {
    return 0.5 * (t * std::sqrt(std::max(0.0, r * r - t * t)) + r * r * std::asin(t / r));
  };
  return 2.0 * h - (primitive(2.0 - r) - primitive(-r));
}

void test_ledge_far_edge_ride_at_its_length() {
  const TopoDS_Shape body = ledge_in_pocket();
  CHECK(port::valid(body));
  CHECK(faces_on_ledge_top(body) == 1);
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [](const gp_Pnt& q) {
    return std::abs(q.X() - 14.4) < 1e-7 && std::abs(q.Z() - 4.6) < 1e-7 && q.Y() > 25.0 && q.Y() < 26.0;
  });
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  const double volume = port::volume_of(body);
  for (const double r : {2.9, 3.0, 3.1}) {
    const TopoDS_Shape rounded = port::rounded(body, edges, r);
    CHECK(!rounded.IsNull());
    if (rounded.IsNull()) {
      std::printf("ledge rounded %.1f: failed\n", r);
      continue;
    }
    const double added = port::volume_of(rounded) - volume;
    std::printf("ledge rounded %.1f: valid %d, %d faces, volume added %.6f (exact %.6f), ledge's top faces %d\n", r,
                port::valid(rounded) ? 1 : 0, port::count_of(rounded, TopAbs_FACE), added, added_section(r),
                faces_on_ledge_top(rounded));
    CHECK(port::valid(rounded));
    // (The ball rides on the far edge: the ledge's top is taken away, the
    // rounding takes its place.)
    CHECK(faces_on_ledge_top(rounded) == 0);
    CHECK(port::count_of(rounded, TopAbs_FACE) == 12);
    CHECK(std::abs(added - added_section(r)) < 5e-5);
    // (1.5e-7 in the OCCT lab.)
    CHECK(port::max_tolerance(rounded) < 1e-6);
  }
}

// mitcad#5029's cap (port patch 5029's test body, p5029-…): a pocket whose
// walls x = 14.4 and y = 28 meet in a concave cylinder of radius 2 about
// x = 12.4, y = 26, and a cap 3 high in that corner, a quarter disc filling
// it and the strip 2 by 1 along the wall x = 14.4 (y 25 to 26).
TopoDS_Shape pocket_with_cap() {
  const TopoDS_Shape             block  = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 20.0, 34.0, 16.0).Shape();
  const TopoDS_Shape             pocket = BRepPrimAPI_MakeBox(gp_Pnt(-1.0, -1.0, 1.6), 15.4, 29.0, 16.0).Shape();
  const std::vector<TopoDS_Edge> corner = port::edges_where(pocket, [](const gp_Pnt& p) {
    return std::abs(p.X() - 14.4) < 1e-6 && std::abs(p.Y() - 28.0) < 1e-6;
  });
  CHECK(corner.size() == 1);
  const TopoDS_Shape rounded_pocket = port::rounded(pocket, corner, 2.0);
  CHECK(!rounded_pocket.IsNull());
  if (rounded_pocket.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape body = BRepAlgoAPI_Cut(block, rounded_pocket).Shape();
  const TopoDS_Shape disc = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(12.4, 26.0, 1.6), gp::DZ()), 2.0, 3.0).Shape();
  const TopoDS_Shape quarter_box = BRepPrimAPI_MakeBox(gp_Pnt(12.4, 26.0, 1.6), 2.0, 2.0, 3.0).Shape();
  const TopoDS_Shape quarter     = BRepAlgoAPI_Common(disc, quarter_box).Shape();
  const TopoDS_Shape strip       = BRepPrimAPI_MakeBox(gp_Pnt(12.4, 25.0, 1.6), 2.0, 1.0, 3.0).Shape();
  const TopoDS_Shape fused =
    BRepAlgoAPI_Fuse(body, BRepAlgoAPI_Fuse(quarter, strip).Shape()).Shape();
  ShapeUpgrade_UnifySameDomain unify(fused, true, true, true);
  unify.Build();
  return unify.Shape();
}

// The material the cap's rounding of radius r adds (patch 5029's test): the
// section between the cap's top, the wall (or the corner) and the cylinder
// of radius r about the line r - 2 past the cap's far edge, along the strip
// and over the quarter disc.
double cap_added_volume(double r) {
  const double tc   = r - 2.0;
  const double h    = std::sqrt(r * r - tc * tc);
  const auto   prim = [r, h](double t) {
    return h * t - (0.5 * t * std::sqrt(std::max(0.0, r * r - t * t)) + 0.5 * r * r * std::asin(std::min(1.0, t / r)));
  };
  const auto section = [&](double t_end) { return t_end <= tc ? 0.0 : prim(std::min(t_end, r)) - prim(tc); };
  const int  n       = 20000; // Simpson's rule over the quarter disc
  double     sum     = 0.0;
  for (int i = 0; i <= n; ++i) {
    const double y = 2.0 * i / n;
    const double w = (i == 0 || i == n) ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
    sum += w * section(tc + std::sqrt(std::max(0.0, 4.0 - y * y)));
  }
  return section(r) + sum * (2.0 / n) / 3.0;
}

void test_cap_in_a_pocket_corner_at_the_caps_height() {
  const TopoDS_Shape body = pocket_with_cap();
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double d = 2.0 * std::sqrt(0.5);
  // The cap's top edges along the wall (the line) and along the corner (the arc).
  const std::vector<TopoDS_Edge> line = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.X() - 14.4) < 1e-6 && std::abs(p.Y() - 25.5) < 1e-6 && std::abs(p.Z() - 4.6) < 1e-6;
  });
  const std::vector<TopoDS_Edge> arc = port::edges_where(body, [d](const gp_Pnt& p) {
    return std::abs(p.X() - (12.4 + d)) < 1e-6 && std::abs(p.Y() - (26.0 + d)) < 1e-6 && std::abs(p.Z() - 4.6) < 1e-6;
  });
  CHECK(line.size() == 1);
  CHECK(arc.size() == 1);
  if (line.size() != 1 || arc.size() != 1) {
    return;
  }
  const int    faces    = port::count_of(body, TopAbs_FACE);
  const double volume   = port::volume_of(body);
  const double expected = cap_added_volume(3.0);
  for (const bool whole : {true, false}) {
    std::vector<TopoDS_Edge> edges = line;
    if (whole) {
      edges.push_back(arc.front());
    }
    const TopoDS_Shape rounded = port::rounded(body, edges, 3.0);
    CHECK(!rounded.IsNull());
    if (rounded.IsNull()) {
      std::printf("cap's %s rounded 3.0: failed\n", whole ? "chain" : "line");
      continue;
    }
    const double added = port::volume_of(rounded) - volume;
    std::printf("cap's %s rounded 3.0: valid %d, faces %+d, volume added %.7f (exact %.7f)\n", whole ? "chain" : "line",
                port::valid(rounded) ? 1 : 0, port::count_of(rounded, TopAbs_FACE) - faces, added, expected);
    CHECK(port::valid(rounded));
    // (The cap's top gone, a piece along the line and one over the corner,
    // as at 2.5 in patch 5029's test; the line alone runs on through the
    // corner as the chain does.)
    CHECK(port::count_of(rounded, TopAbs_FACE) == faces + 1);
    CHECK(std::abs(added - expected) < 1e-4);
  }
}

} // namespace

MITCAD_PORT_TEST("5081", test_ledge_far_edge_ride_at_its_length);
MITCAD_PORT_TEST("5081", test_cap_in_a_pocket_corner_at_the_caps_height);
