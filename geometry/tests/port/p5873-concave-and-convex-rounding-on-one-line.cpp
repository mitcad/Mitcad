// SPDX-License-Identifier: MIT
// Port patch 5873 (mitcad#5873): a straight edge line that is concave on one
// side of a vertex and convex on the other, a flat across the line there.
// A block's top is the plane z = 0. For y > 0 a wall stands on it from x = 0
// on, so that the line x = z = 0 is concave there; for y < 0 the block ends
// at that line, its side below the top, so that it is convex. At y = 0 the
// flat closes the wall and the block's wider half: four edges meet at the
// origin. Both roundings end on the flat, which grows up to both.
//
// Before the patch the corner of the two roundings was looked for among the
// faces round the vertex and gave an open shell or no result. Now the flat
// cuts both; the volumes are exact: the concave rounding adds the corner's
// area along its edge, the convex one takes its own away.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kLength = 20.0; // each edge on the line

// The area between a corner of the angle `a` and a rounding of radius `r`.
double corner_area(double r, double a) {
  return r * r * (1.0 / std::tan(a / 2.0) - (kPi - a) / 2.0);
}

// The profile (x, z) at `y`, extruded by `length` along y.
TopoDS_Shape extruded(double y, double length, const std::vector<gp_Pnt>& profile) {
  BRepBuilderAPI_MakePolygon wire;
  for (const gp_Pnt& p : profile) {
    wire.Add(gp_Pnt(p.X(), y, p.Z()));
  }
  wire.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire()).Face(), gp_Vec(0.0, length, 0.0)).Shape();
}

bool on_line(const gp_Pnt& p) { return std::abs(p.X()) < 1e-6 && std::abs(p.Z()) < 1e-6; }

// The body: the wall's face leans by `wall` (x per z), the block's side for
// y < 0 by `side` (x per depth). With `split` the flat stays two faces, the
// edge between them at the top's height.
TopoDS_Shape body_of(double wall, double side, bool split) {
  const TopoDS_Shape low =
      extruded(0.0, kLength, {gp_Pnt(-20, 0, -20), gp_Pnt(30, 0, -20), gp_Pnt(30, 0, 0), gp_Pnt(-20, 0, 0)});
  const TopoDS_Shape high =
      extruded(0.0, kLength, {gp_Pnt(0, 0, 0), gp_Pnt(30, 0, 0), gp_Pnt(30, 0, 20), gp_Pnt(20.0 * wall, 0, 20)});
  const TopoDS_Shape block = extruded(-kLength, kLength, {gp_Pnt(-20, 0, -20), gp_Pnt(20.0 * side, 0, -20),
                                                          gp_Pnt(0, 0, 0), gp_Pnt(-20, 0, 0)});
  BRepAlgoAPI_Fuse stood(low, high);
  BRepAlgoAPI_Fuse joined(stood.Shape(), block);
  ShapeUpgrade_UnifySameDomain unify(joined.Shape(), true, true, false);
  if (split) {
    for (const TopoDS_Edge& edge : port::edges_where(joined.Shape(), [](const gp_Pnt& m) {
           return std::abs(m.Y()) < 1e-6 && std::abs(m.Z()) < 1e-6 && m.X() > 1e-6;
         })) {
      unify.KeepShape(edge);
    }
  }
  unify.Build();
  TopExp_Explorer solid(unify.Shape(), TopAbs_SOLID);
  return solid.More() ? solid.Current() : TopoDS_Shape();
}

struct Case {
  const char* name;
  double      wall, side; // the leans
  double      concave, convex; // the radii
};

// Both roundings in one build, the edges given either way round.
void check_case(const Case& c, bool split) {
  const TopoDS_Shape body = body_of(c.wall, c.side, split);
  CHECK(port::valid(body));
  const int faces = port::count_of(body, TopAbs_FACE);
  const std::vector<TopoDS_Edge> line = port::edges_where(body, on_line);
  CHECK(line.size() == 2);
  if (line.size() != 2) {
    return;
  }
  const double want = port::volume_of(body) + kLength * corner_area(c.concave, kPi / 2.0 + std::atan(c.wall)) -
                      kLength * corner_area(c.convex, kPi / 2.0 + std::atan(c.side));
  for (const bool turned : {false, true}) {
    BRepFilletAPI_MakeFillet fillet(body);
    for (int k = 0; k < 2; ++k) {
      const TopoDS_Edge&      edge = line[static_cast<std::size_t>(turned ? 1 - k : k)];
      const BRepAdaptor_Curve curve(edge);
      const double            y = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Y();
      fillet.Add(y > 0.0 ? c.concave : c.convex, edge);
    }
    const TopoDS_Shape made = port::built(fillet, c.name);
    CHECK(port::valid(made));
    if (made.IsNull()) {
      continue;
    }
    const double off = port::volume_of(made) - want;
    std::printf("%s, %s flat, edges %s: %d faces, volume off %.2e\n", c.name, split ? "split" : "one",
                turned ? "turned" : "as they are", port::count_of(made, TopAbs_FACE), off);
    CHECK(std::abs(off) < 1e-3);
    // (One face for each rounding, no other new one.)
    CHECK(port::count_of(made, TopAbs_FACE) == faces + 2);
    CHECK(port::count_of(made, TopAbs_SHELL) == 1);
  }
}

// Square, leaning and overhanging walls: the contacts on the top end at the
// same distance from the vertex (one point), the concave one's farther, or
// the convex one's farther.
const Case kCases[] = {{"both square", 0.0, 0.0, 4.0, 4.0},
                       {"the wall leaning back", 0.4, 0.0, 4.0, 4.0},
                       {"the side leaning out", 0.0, 0.4, 4.0, 4.0},
                       {"both leaning", 0.3, 0.2, 4.0, 4.0},
                       {"the wall overhanging", -0.2, 0.3, 4.0, 4.0},
                       {"two radii", 0.0, 0.0, 3.0, 5.0}};

void test_both_roundings_end_on_one_flat() {
  for (const Case& c : kCases) {
    check_case(c, false);
  }
}

void test_both_roundings_end_on_two_flats_side_by_side() {
  for (const Case& c : kCases) {
    check_case(c, true);
  }
}

} // namespace

MITCAD_PORT_TEST("5873", test_both_roundings_end_on_one_flat);
MITCAD_PORT_TEST("5873", test_both_roundings_end_on_two_flats_side_by_side);
