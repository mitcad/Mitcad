// SPDX-License-Identifier: MIT
// A rounding of a pocket's floor edges that ends where the floor ends at
// the rim and the pocket's wall runs on past it (port patch 4449,
// mitcad#4449), on a body built by MitCad's own extrusions and join.
//
// The body: a plate x -2 to 52, y -20 to 0, z -6 to 0 under a wall part
// z 0 to 10 whose outline holds a pocket open towards y = 0: the pocket's
// floor (z = 0) is bounded by the line y = -7.5 and two quarter arcs of 7.5
// about (7.5, 0) and (42.5, 0), its walls the concave quarter cylinders and
// the plane y = -7.5 above them. Past the rim (the plate's face y = 0) the
// quarter cylinders run on tangentially into two walls 2 thick standing on
// nothing (x -2 to 0 and 50 to 52, y 0 to 15), whose undersides lie in the
// floor's plane. At each end of the pocket's floor edges (x 0 and 50, y 0,
// z 0) five edges meet: the floor's arc, the floor's edge with the rim,
// the cylinder's tangent edge with the wall past the rim, that wall's edge
// with its underside and the underside's edge with the rim, the case of the
// lid in mitcad#4449's design (its Fillet3).
//
// The floor's three edges with the walls (arc, line, arc: one tangent
// chain) are rounded with 2. The rounding's section at each end vertex
// lies in the rim's plane, its contacts on the cylinder's tangent edge and
// on the floor's edge with the rim. Before the patch the geometry kernel's
// corner failed at both ends ("two faces met round the vertex share no
// edge"); with it the end is cut on the rim's plane alone and the rim's
// face grows over the end of the rounding up to the cylinder's tangent
// edge, as the design's stored body has it.
//
// Checks: one valid solid of three more faces; the corner under the
// rounding filled up to the rim's plane, nothing past it; the walls past
// the rim and the plate kept; the volume added the rounding's own: a
// straight piece 35 long and two quarter turns about the cylinders' axes
// of the section 4 - pi (its centroid 7.5 - 2 (10 - 3 pi) / (3 (4 - pi))
// from the axis, Pappus).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
    ++n;
  }
  return n;
}

Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

Segment arc(const std::string& name, double cx, double cy, double radius, double from, double to) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Arc;
  s.center = gp_Pnt2d(cx, cy);
  s.radius = radius;
  s.start_angle = from;
  s.end_angle = to;
  return s;
}

// An outline on the plane z = 0 extruded along +z from `from` to `to`.
ShapePtr extruded(const std::string& feature, const Region& region, double from, double to) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(0.0, 0.0, 0.0);
  spec.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 1.0, 0.0);
  spec.direction = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = {region};
  spec.start = from;
  spec.end = to;
  return extrude(spec);
}

// The plate under the floor, z -6 to 0.
ShapePtr plate() {
  Region region;
  region.name = "r{p1,p2,p3,p4}";
  region.loops.push_back(Loop{{line("p1", -2.0, -20.0, 52.0, -20.0), line("p2", 52.0, -20.0, 52.0, 0.0),
                               line("p3", 52.0, 0.0, -2.0, 0.0), line("p4", -2.0, 0.0, -2.0, -20.0)}});
  return extruded("F1", region, -6.0, 0.0);
}

// The walls, z 0 to 10: the plate's outline with the pocket open towards
// y = 0 and the walls 2 thick running on past the rim to y = 15.
ShapePtr walls() {
  const double q = 0.5 * std::acos(-1.0);
  Region region;
  region.name = "r{w1,w2,w3,w4,w5,w6,w7,w8,w9,w10,w11}";
  region.loops.push_back(Loop{{line("w1", -2.0, -20.0, 52.0, -20.0), line("w2", 52.0, -20.0, 52.0, 15.0),
                               line("w3", 52.0, 15.0, 50.0, 15.0), line("w4", 50.0, 15.0, 50.0, 0.0),
                               arc("w5", 42.5, 0.0, 7.5, -q, 0.0), line("w6", 42.5, -7.5, 7.5, -7.5),
                               arc("w7", 7.5, 0.0, 7.5, 2.0 * q, 3.0 * q), line("w8", 0.0, 0.0, 0.0, 15.0),
                               line("w9", 0.0, 15.0, -2.0, 15.0), line("w10", -2.0, 15.0, -2.0, -20.0)}});
  return extruded("F2", region, 0.0, 10.0);
}

// The pocket floor's edges with the walls: on z = 0 between x 0 and 50,
// below the rim (y < 0) and above y = -7.5.
std::vector<std::string> floor_edges(const Shape& body) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    bool on_floor = true;
    double ymin = 1e9;
    double ymax = -1e9;
    for (int i = 0; i <= 8; ++i) {
      const gp_Pnt p =
        curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 8.0);
      on_floor = on_floor && std::abs(p.Z()) < 1e-6 && p.X() > -1e-6 && p.X() < 50.0 + 1e-6 &&
                 p.Y() > -7.5 - 1e-6;
      ymin = std::min(ymin, p.Y());
      ymax = std::max(ymax, p.Y());
    }
    if (on_floor && ymin < -1e-3 && ymax < 1e-6) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

bool inside(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

void test_pocket_floor_end_at_rim() {
  const ShapePtr under = plate();
  const ShapePtr above = walls();
  CHECK(under != nullptr && above != nullptr);
  if (!under || !above) {
    return;
  }
  const BooleanResult joined = boolean(BooleanOp::Join, {under.get()}, *above);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = joined.pieces.front().shape;
  const std::vector<std::string> edges = floor_edges(*body);
  std::printf("  the body: %d faces, %zu floor edges\n", count_of(body->occt(), TopAbs_FACE), edges.size());
  CHECK(edges.size() == 3);
  if (edges.size() != 3) {
    return;
  }
  const ShapePtr made = fillet("F3", *body, edges, 2.0);
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const TopoDS_Shape& result = made->occt();
  const double pi = std::acos(-1.0);
  const double section = 4.0 - pi;
  const double centroid = 7.5 - 2.0 * (10.0 - 3.0 * pi) / (3.0 * (4.0 - pi));
  const double expected = section * 35.0 + 2.0 * section * 0.5 * pi * centroid;
  const double added = volume_of(result) - volume_of(body->occt());
  // (Under the rounding at each end, in the corner of the floor and the
  // cylinder just short of the rim's plane; just past that plane, where
  // nothing was; the walls past the rim; the plate under the rim.)
  const bool corner_start = inside(result, gp_Pnt(0.3, -0.001, 0.3));
  const bool corner_end = inside(result, gp_Pnt(49.7, -0.001, 0.3));
  const bool past_start = inside(result, gp_Pnt(0.3, 0.001, 0.3));
  const bool past_end = inside(result, gp_Pnt(49.7, 0.001, 0.3));
  const bool wall = inside(result, gp_Pnt(-1.0, 5.0, 0.3)) && inside(result, gp_Pnt(51.0, 5.0, 0.3));
  const bool under_rim = inside(result, gp_Pnt(25.0, -0.001, -0.3));
  std::printf("  rounded with 2: %d faces, added %.4f (the rounding's own %.4f), corners %d %d, past the rim %d %d, "
              "walls %d, plate %d\n",
              count_of(result, TopAbs_FACE), added, expected, corner_start ? 1 : 0, corner_end ? 1 : 0,
              past_start ? 1 : 0, past_end ? 1 : 0, wall ? 1 : 0, under_rim ? 1 : 0);
  CHECK(count_of(result, TopAbs_SOLID) == 1);
  CHECK(BRepCheck_Analyzer(result).IsValid());
  CHECK(count_of(result, TopAbs_FACE) == count_of(body->occt(), TopAbs_FACE) + 3);
  CHECK(corner_start && corner_end);
  CHECK(!past_start && !past_end);
  CHECK(wall);
  CHECK(under_rim);
  CHECK(std::abs(added - expected) <= 1e-4 * expected);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_pocket_floor_end_at_rim) {
  test::guarded("test_pocket_floor_end_at_rim", test::test_pocket_floor_end_at_rim);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
