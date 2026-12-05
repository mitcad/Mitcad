// SPDX-License-Identifier: MIT
// Blend Surface's Reverse Edge Pairing (mitcad#3464, GitHub
// mitcad/Mitcad#1165): two open chains meet at the nearer pair of corners
// unless the blend reverses the pairing. The reported case: a flat lug and
// a lug standing a quarter turn to it, one straight edge on each, G1 to
// the faces beside them. The automatic pairing turns the bridge over (it
// meets the second face from its inner side); the reversed one bridges
// them untwisted. A multi-edge chain of open edges pairs the other
// corners when reversed; closed chains keep their seam matching. Every
// operation leaves its inputs as they are (the input check is on).

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopExp.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/surface_fills.hpp"
#include "mitcad/geometry/surface_offsets.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "mitcad/geometry/surfaces.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kTolerance = 1.0e-3;

double area(const g::Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.occt(), props);
  return props.Mass();
}

// The block `feature` of a rectangle (sides c1..c4: bottom, right, top,
// left in the frame) extruded along the frame's normal from `start` to
// `end`.
g::ShapePtr block(const std::string& feature, const g::Frame& frame, double x, double y, double width,
                  double height, double start, double end) {
  g::ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame = frame;
  spec.direction = frame.normal();
  g::Region r = g::rectangle_region(x, y, width, height);
  r.name = "r1";
  for (std::size_t i = 0; i < r.loops.front().segments.size(); ++i) {
    r.loops.front().segments[i].name = "c" + std::to_string(i + 1);
  }
  spec.regions = {r};
  spec.start = start;
  spec.end = end;
  return g::extrude(spec);
}

// The name of the edge between the faces whose names contain `a` and `b`.
std::string edge_between(const g::Shape& shape, const std::string& a, const std::string& b) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    const std::string name = shape.edge_name(i);
    if (name.find(a) != std::string::npos && name.find(b) != std::string::npos) {
      return name;
    }
  }
  return std::string();
}

// The ends of the named edge.
std::pair<gp_Pnt, gp_Pnt> ends_of(const g::Shape& shape, const std::string& name) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (shape.edge_name(i) == name) {
      TopoDS_Vertex first;
      TopoDS_Vertex last;
      TopExp::Vertices(shape.edge(i), first, last);
      return {BRep_Tool::Pnt(first), BRep_Tool::Pnt(last)};
    }
  }
  return {gp_Pnt(1.0e9, 0.0, 0.0), gp_Pnt(1.0e9, 0.0, 0.0)};
}

// Whether the edge runs between the two points (either way).
bool runs_between(const std::pair<gp_Pnt, gp_Pnt>& ends, const gp_Pnt& p, const gp_Pnt& q) {
  return (ends.first.Distance(p) < kTolerance && ends.second.Distance(q) < kTolerance) ||
         (ends.first.Distance(q) < kTolerance && ends.second.Distance(p) < kTolerance);
}

// Whether an edge of the shape runs between the two points: a side of a
// blend joins the corners it pairs.
bool joins(const g::Shape& shape, const gp_Pnt& p, const gp_Pnt& q) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(shape.edge(i), first, last);
    if (runs_between({BRep_Tool::Pnt(first), BRep_Tool::Pnt(last)}, p, q)) {
      return true;
    }
  }
  return false;
}

// The blend's normal (as its face is oriented) halfway along the end of
// the blend that lies at `side` (a point of that chain's edge line, within
// `reach`), dotted with `outward`. Halfway along each end the blend meets
// its chain; its normal there against the face beside's outward normal
// says from which side the blend meets the face.
double facing(const g::Shape& blend, const gp_Pnt& side, const gp_Vec& line, double reach, const gp_Dir& outward) {
  const TopoDS_Face& face = blend.face(0);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  surface->Bounds(u0, u1, v0, v1);
  const double u = 0.5 * (u0 + u1);
  for (const double v : {v0, v1}) {
    gp_Pnt at;
    gp_Vec du;
    gp_Vec dv;
    surface->D1(u, v, at, du, dv);
    // Off the chain's line by its part across the line.
    const gp_Vec off(side, at);
    const gp_Vec along = line.Normalized();
    if ((off - along * off.Dot(along)).Magnitude() > reach) {
      continue;
    }
    gp_Vec normal = du.Crossed(dv);
    if (normal.Magnitude() < 1.0e-12) {
      return 0.0;
    }
    normal.Normalize();
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    return normal.Dot(gp_Vec(outward));
  }
  std::fprintf(stderr, "no end of the blend lies on the chain's edge\n");
  return 0.0;
}

void test_a_quarter_turned_lug_is_bridged_untwisted_when_its_pairing_is_reversed() {
  // The flat lug: x -30..0, y 0..20, z 0..5; its end's top edge (x 0,
  // z 5) from y 0 to 20, the top face beside it.
  const g::ShapePtr flat = block("F2", g::Frame{}, -30.0, 0.0, 30.0, 20.0, 0.0, 5.0);
  // The standing lug, a quarter turn about x to the flat one: sketched on
  // x and z (normal -y), x 20..50, z -15..5, y 5..0; its end's edge
  // (x 20, y 0) from z -15 to 5, its face at y 0 beside it.
  g::Frame upright;
  upright.x_axis = gp_Dir(1.0, 0.0, 0.0);
  upright.y_axis = gp_Dir(0.0, 0.0, 1.0);
  const g::ShapePtr standing = block("F3", upright, 20.0, -15.0, 30.0, 20.0, -5.0, 0.0);

  const gp_Pnt a0(0.0, 0.0, 5.0);
  const gp_Pnt a1(0.0, 20.0, 5.0);
  const gp_Pnt b_low(20.0, 0.0, -15.0);
  const gp_Pnt b_high(20.0, 0.0, 5.0);
  g::BlendEnd from;
  from.chain.body = flat.get();
  from.chain.edges = {edge_between(*flat, "F2:end", "F2:side(c2")};
  from.chain.face = "F2:end(r1)";
  g::BlendEnd to;
  to.chain.body = standing.get();
  to.chain.edges = {edge_between(*standing, "F3:end", "F3:side(c4")};
  to.chain.face = "F3:end(r1)";
  CHECK(!from.chain.edges.front().empty() && !to.chain.edges.front().empty());
  CHECK(runs_between(ends_of(*flat, from.chain.edges.front()), a0, a1));
  CHECK(runs_between(ends_of(*standing, to.chain.edges.front()), b_low, b_high));
  from.continuity = g::Continuity::G1;
  to.continuity = g::Continuity::G1;

  // The faces beside: the flat lug's top (out +z), the standing lug's
  // face at y 0 (out -y). The blend meets each from one side: the same
  // side of both is untwisted, opposite sides a bridge turned over.
  const gp_Dir up(0.0, 0.0, 1.0);
  const gp_Dir front(0.0, -1.0, 0.0);
  const auto ends_facing = [&](const g::Shape& blend) {
    const double at_flat = facing(blend, a0, gp_Vec(a0, a1), 0.01, up);
    const double at_standing = facing(blend, b_low, gp_Vec(b_low, b_high), 0.01, front);
    // G1: tangent to both faces.
    CHECK_NEAR_TOL(std::abs(at_flat), 1.0, 1e-3);
    CHECK_NEAR_TOL(std::abs(at_standing), 1.0, 1e-3);
    return at_flat * at_standing;
  };

  // The automatic pairing (the nearer corners: 20 + 34.6 mm against
  // 28.3 + 28.3 mm) as reported: the flat lug's outer corner meets the
  // standing lug's top, and the bridge turns over.
  const g::ShapePtr automatic = g::blend_surface("F4", from, to);
  CHECK(joins(*automatic, a0, b_high));
  CHECK(joins(*automatic, a1, b_low));
  CHECK(ends_facing(*automatic) < -0.99);

  // Reversed: the other corners, from the same picks, untwisted, still on
  // both edges and G1 to both faces.
  const g::ShapePtr reversed = g::blend_surface("F4", from, to, true);
  CHECK(automatic->find_faces("F4:blend").size() == 1);
  CHECK(reversed->find_faces("F4:blend").size() == 1);
  CHECK(joins(*reversed, a0, b_low));
  CHECK(joins(*reversed, a1, b_high));
  CHECK(ends_facing(*reversed) > 0.99);

  // Switched back: the automatic result again.
  CHECK_NEAR_TOL(area(*g::blend_surface("F4", from, to, false)), area(*automatic), 1e-12);
}

// The walls (sides c1..c4) of a 20 x 10 rectangle `feature` from z0 to z1.
g::ShapePtr walls_at(const std::string& feature, double z0, double z1) {
  const g::ShapePtr solid = block(feature, g::Frame{}, 0.0, 0.0, 20.0, 10.0, z0, z1);
  return g::open_faces(*solid, feature, {"start", "end"});
}

// The index of the opening whose first point is above (or below) z.
int opening_at(const g::Shape& sheet, double z, bool above) {
  const std::vector<g::OpenBoundary> openings = g::open_boundaries(sheet);
  for (std::size_t i = 0; i < openings.size(); ++i) {
    if (!openings[i].points.empty() && (openings[i].points.front().Z() > z) == above) {
      return static_cast<int>(i);
    }
  }
  return -1;
}

void test_a_multi_edge_chain_pairs_its_other_corners_when_reversed() {
  // Open edges of two walls (c1 along y 0, c2 along x 20) of each body:
  // the top of the low walls, the bottom of the high ones, both chains
  // from (0, 0) round the corner to (20, 10).
  const g::ShapePtr low = walls_at("F2", 0.0, 5.0);
  const g::ShapePtr high = walls_at("F3", 10.0, 15.0);
  g::BlendEnd from;
  from.chain.body = low.get();
  from.chain.openings = {{opening_at(*low, 2.5, true), {"F2:side(c1)", "F2:side(c2)"}, {}}};
  g::BlendEnd to;
  to.chain.body = high.get();
  to.chain.openings = {{opening_at(*high, 12.5, false), {"F3:side(c1)", "F3:side(c2)"}, {}}};
  CHECK(from.chain.openings.front().index >= 0 && to.chain.openings.front().index >= 0);
  const gp_Pnt a0(0.0, 0.0, 5.0);
  const gp_Pnt a1(20.0, 10.0, 5.0);
  const gp_Pnt b0(0.0, 0.0, 10.0);
  const gp_Pnt b1(20.0, 10.0, 10.0);
  for (const g::Continuity c : {g::Continuity::G0, g::Continuity::G1}) {
    from.continuity = c;
    to.continuity = c;
    // Automatic: straight up between the chains.
    const g::ShapePtr automatic = g::blend_surface("F4", from, to);
    CHECK(joins(*automatic, a0, b0));
    CHECK(joins(*automatic, a1, b1));
    // Reversed: each chain's start meets the other's end.
    const g::ShapePtr reversed = g::blend_surface("F4", from, to, true);
    CHECK(reversed->find_faces("F4:blend").size() == 1);
    CHECK(joins(*reversed, a0, b1));
    CHECK(joins(*reversed, a1, b0));
    CHECK(area(*reversed) > area(*automatic) + 10.0);
  }
}

void test_closed_chains_keep_their_seam_matching_when_reversed() {
  // The whole top opening of the low walls and the bottom one of the high
  // walls: the same blend whether or not the pairing is reversed.
  const g::ShapePtr low = walls_at("F2", 0.0, 5.0);
  const g::ShapePtr high = walls_at("F3", 10.0, 15.0);
  g::BlendEnd from;
  from.chain.body = low.get();
  from.chain.openings = {{opening_at(*low, 2.5, true), {}, {}}};
  from.continuity = g::Continuity::G0;
  g::BlendEnd to;
  to.chain.body = high.get();
  to.chain.openings = {{opening_at(*high, 12.5, false), {}, {}}};
  to.continuity = g::Continuity::G0;
  const double automatic = area(*g::blend_surface("F4", from, to));
  CHECK(automatic > 0.0);
  CHECK_NEAR_TOL(area(*g::blend_surface("F4", from, to, true)), automatic, 1e-12);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(blend_pairing) {
  mitcad::geometry::enable_input_checks(true);
  test::guarded("test_a_quarter_turned_lug_is_bridged_untwisted_when_its_pairing_is_reversed",
                test::test_a_quarter_turned_lug_is_bridged_untwisted_when_its_pairing_is_reversed);
  test::guarded("test_a_multi_edge_chain_pairs_its_other_corners_when_reversed",
                test::test_a_multi_edge_chain_pairs_its_other_corners_when_reversed);
  test::guarded("test_closed_chains_keep_their_seam_matching_when_reversed",
                test::test_closed_chains_keep_their_seam_matching_when_reversed);
  for (const std::string& change : mitcad::geometry::input_changes()) {
    std::fprintf(stderr, "an input changed: %s\n", change.c_str());
    ++test::failures;
  }
  if (test::failures == 0) {
    std::puts("test_blend_pairing: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
