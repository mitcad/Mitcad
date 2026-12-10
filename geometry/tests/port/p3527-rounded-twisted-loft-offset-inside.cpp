// SPDX-License-Identifier: MIT
// Port patch 3527 (mitcad#3527, GitHub mitcad/Mitcad#1187): an extended
// edge of the offset keeps its curve where its projection covers a sliver of
// its range only, and is extended only as far as its curves agree.
//
// A regular hexagon 50 across its flats lofted (BRepOffsetAPI_ThruSections,
// a solid, not ruled, 1e-6, no compatibility check) through 25 copies of it
// along 90 mm up the z axis, turned 120 degrees and scaled to 2 at the top,
// as MitCad's Sweep with Twist and End Scale places them: six twisted
// B-spline sides between two planar caps. Its side edges rounded with 4 (a
// walked B-spline blend tangent to the sides).
//
// Offset inside with sharp joins (tolerance 1e-6, as MitCad's Shell calls
// it). The image of each rounding's tangential edge, shared by the offsets
// of the rounding and the side, is extended for the intersections
// (BRepOffset_Inter2d::ExtentEdge): its curve on the side's offset came out
// of a projection over a sliver of its range (the offset not done), and its
// extension 30 units past the faces, where the two enlarged offsets are no
// longer tangent, gave it a tolerance of up to 20 mm, so that the corners
// of the wall's floor were fused into one vertex (the thick solid valid by
// the checker but 82361 mm3 for a wall of about 51550).
//
// Expected: one rounding, the closed offset 0.5 and 2 inside; all six, the
// thick solid 2 inside with the top open: each done, one valid shell (one
// valid solid for the thick solid), its tolerances at most 5 % of the
// offset, its volume within 0.5 % of the lab's (OCCT lab, mitcad#3527:
// 436743.0, 386486.0 and 51551.6 mm3; the same wall with the arc join
// 51587.9).
//
// Round 2 (the reported cup): the same loft, and the loft neither turned
// nor scaled, its side edges rounded with 4 and then its bottom rim (the
// tangent chain of a bottom edge) with 2, split where it is not smooth
// (ShapeUpgrade_ShapeDivideContinuity, C1, as MitCad's Shell splits it),
// the thick solid inside with the top open:
// - the straight loft 1 inside raised a construction error: the curve of a
//   rounding's tangential edge on its surface, straight with two poles
//   over [0, 90] across a parameter range of about 1, was extended as a line
//   at unit speed (ExtendPCurve), off the edge's parameters, and the edge's
//   range came out inverted;
// - the straight loft 2 inside (the rim's own radius) kept a piece of the
//   rim's rounding as a sliver: its offset collapses to the line of its
//   centres, but where approximated its images lay up to 2e-6 apart, under
//   the face's tolerance and over the bar of 1e-7;
// - the twisted cup 2 and 3 inside were not done: on a twisted side the
//   images of a point of the rounding's edge and of the nearest point of
//   its other edge lie up to 0.09 apart along the line of centres, so the
//   rim's rounding was not found vanishing; then a side of a piece split at
//   the crease, a chain of edges, got its section once per edge beyond,
//   and the floor's offset, whose sections with a side and with its
//   rounding meet tangentially beside the crease, got two vertices 4.4e-3
//   apart and no loop.
// Expected: each done, valid, one solid, its tolerances at most 5 % of the
// wall, its volume within 0.5 % of the lab's (16958.1, 33099.7, 51482.3 and
// 75829.7 mm3; the twisted 2 mm wall 69.3 under the wall without the rim's
// rounding, which takes 71.0 off the body).
//
// mitcad#3984: the twisted cup at walls thinner than the rim's rounding (1
// and 1.5) was invalid where its edges were split at their curves' C0
// knots too: the edge between the rim's rounding and a side's rounding,
// whose walk crowds its knots towards the crease, came out in 9 + 9 pieces
// each half the last (down to ~5e-6), and the offset's sections met there in
// a cluster of tiny edges (two faces whose wires do not close). Split at
// the surfaces' creases alone (as MitCad's Shell now splits) the wall is
// valid at each (lab case 3984-twisted-cup-thin-wall). Each volume is
// measured on a copy split where it is not C2 (split_volume): 26187.5,
// 38940.7, 51468.9 and 75838.7 mm3 at 1, 1.5, 2 and 3 in the lab, at the
// default precision and at 1e-9 alike.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_ShapeDivideContinuity.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kHeight = 90.0;

// The loft of the hexagon, turned by `end_turn` and scaled to `end_scale`
// at the top.
TopoDS_Shape hexagon_loft(double end_turn, double end_scale) {
  const double r = 25.0 / std::cos(kPi / 6.0);
  BRepOffsetAPI_ThruSections loft(true, false, 1.0e-6);
  loft.CheckCompatibility(false);
  for (int i = 0; i <= 24; ++i) {
    const double z = kHeight * i / 24.0;
    const double turn = end_turn * i / 24.0;
    const double scale = 1.0 + (end_scale - 1.0) * i / 24.0;
    BRepBuilderAPI_MakePolygon polygon;
    for (int k = 1; k <= 6; ++k) {
      const double a = k * kPi / 3.0 + turn;
      polygon.Add(gp_Pnt(scale * r * std::cos(a), scale * r * std::sin(a), z));
    }
    polygon.Close();
    loft.AddWire(polygon.Wire());
  }
  try {
    OCC_CATCH_SIGNALS
    loft.Build();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the loft raised '%s'\n", failure.what());
    return TopoDS_Shape();
  }
  return loft.IsDone() ? loft.Shape() : TopoDS_Shape();
}

// The twisted, scaled loft of the hexagon.
TopoDS_Shape twisted_loft() { return hexagon_loft(2.0 * kPi / 3.0, 2.0); }

// The loft's side edges (from the bottom to the top), at most `count`.
std::vector<TopoDS_Edge> side_edges(const TopoDS_Shape& loft, std::size_t count) {
  std::vector<TopoDS_Edge> sides;
  for (const TopoDS_Edge& edge : port::edges_where(loft, [](const gp_Pnt& p) {
         return p.Z() > 1.0 && p.Z() < kHeight - 1.0;
       })) {
    TopoDS_Vertex a;
    TopoDS_Vertex b;
    TopExp::Vertices(edge, a, b);
    const double za = BRep_Tool::Pnt(a).Z();
    const double zb = BRep_Tool::Pnt(b).Z();
    if (sides.size() < count && std::abs(std::abs(za - zb) - kHeight) < 1e-6) {
      sides.push_back(edge);
    }
  }
  return sides;
}

// The top: the face whose points all lie at z = 90.
TopoDS_Shape top_of(const TopoDS_Shape& body) {
  for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
    bool all = true;
    for (TopExp_Explorer v(faces.Current(), TopAbs_VERTEX); v.More() && all; v.Next()) {
      all = std::abs(BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Z() - kHeight) < 1e-6;
    }
    if (all) {
      return faces.Current();
    }
  }
  return TopoDS_Shape();
}

// The body offset `wall` inside with sharp joins, the faces `open` removed
// (a thick solid) or none (the closed offset); null where not done.
TopoDS_Shape inside(const char* label, const TopoDS_Shape& body, double wall,
                    const NCollection_List<TopoDS_Shape>& open) {
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(body, -wall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    for (const TopoDS_Shape& face : open) {
      maker.AddFace(TopoDS::Face(face));
    }
    if (open.IsEmpty()) {
      maker.MakeOffsetShape();
    } else {
      maker.MakeThickSolid();
    }
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", label, failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s: the offset not done: error %d\n", label, static_cast<int>(maker.Error()));
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// The volume of the shape measured on a copy split where its surfaces and
// edges are less than C2 continuous (as MitCad's split_volume measures,
// mitcad#2271). Integrated whole, the offset of a twisted side through
// pieces of very different curvature is measured far off (mitcad#3984: the
// twisted cup's 1 mm wall 26170.4 at the default precision, 26298.7 and
// 26338.2 at 1e-9, 26187.5 split, as half its two sides' areas times the
// wall gives); split, the precisions agree within 0.1 mm3.
double split_volume(const TopoDS_Shape& shape) {
  try {
    OCC_CATCH_SIGNALS
    ShapeUpgrade_ShapeDivideContinuity divide(BRepBuilderAPI_Copy(shape).Shape());
    divide.SetTolerance(1e-6);
    divide.SetBoundaryCriterion(GeomAbs_C2);
    divide.SetPCurveCriterion(GeomAbs_C0);
    divide.SetSurfaceCriterion(GeomAbs_C2);
    divide.Perform();
    const TopoDS_Shape split = divide.Result();
    return port::volume_of(split.IsNull() ? shape : split);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the split for the volume raised '%s'\n", failure.what());
  }
  return port::volume_of(shape);
}

void check_offset(const char* label, const TopoDS_Shape& body, double wall, bool open_top, double expected) {
  NCollection_List<TopoDS_Shape> open;
  if (open_top) {
    const TopoDS_Shape top = top_of(body);
    CHECK(!top.IsNull());
    if (top.IsNull()) {
      return;
    }
    open.Append(top);
  }
  const TopoDS_Shape result = inside(label, body, wall, open);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  if (open_top) {
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  }
  const double tolerance = port::max_tolerance(result);
  CHECK(tolerance <= 0.05 * wall);
  const double v = std::abs(split_volume(result));
  std::printf("%s: %.4f mm3 (expected %.1f), tolerance %g\n", label, v, expected, tolerance);
  CHECK(std::abs(v - expected) <= 5e-3 * expected);
}

// The loft's side edges rounded with 4, then its bottom rim (the tangent
// chain of an edge at z = 0) with 2, split where it is not smooth (C1, as
// MitCad's Shell does); null where a step fails.
TopoDS_Shape cup(const TopoDS_Shape& loft) {
  const std::vector<TopoDS_Edge> sides = side_edges(loft, 6);
  if (sides.size() != 6) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape rounded_sides = port::rounded(loft, sides, 4.0);
  if (rounded_sides.IsNull()) {
    return TopoDS_Shape();
  }
  const std::vector<TopoDS_Edge> bottom =
    port::edges_where(rounded_sides, [](const gp_Pnt& p) { return std::abs(p.Z()) < 1e-6; });
  if (bottom.empty()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape rounded_rim = port::rounded(rounded_sides, {bottom.front()}, 2.0);
  if (rounded_rim.IsNull()) {
    return TopoDS_Shape();
  }
  try {
    OCC_CATCH_SIGNALS
    ShapeUpgrade_ShapeDivideContinuity divide(rounded_rim);
    divide.SetTolerance(1e-6);
    divide.SetSurfaceCriterion(GeomAbs_C1);
    // (mitcad#3984) The surfaces alone, as MitCad's Shell splits since: the
    // edges are not cut at their curves' C0 knots.
    divide.SetBoundaryCriterion(GeomAbs_C0);
    divide.SetPCurveCriterion(GeomAbs_C0);
    divide.Perform();
    return divide.Result();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the split raised '%s'\n", failure.what());
    return TopoDS_Shape();
  }
}

void test_rounded_cup_rim_offset_inside() {
  const TopoDS_Shape straight = cup(hexagon_loft(0.0, 1.0));
  CHECK(!straight.IsNull() && port::valid(straight));
  if (!straight.IsNull()) {
    check_offset("straight cup, top open, 1", straight, 1.0, true, 16958.1);
    check_offset("straight cup, top open, 2", straight, 2.0, true, 33099.7);
  }
  const TopoDS_Shape twisted = cup(twisted_loft());
  CHECK(!twisted.IsNull() && port::valid(twisted));
  if (!twisted.IsNull()) {
    check_offset("twisted cup, top open, 1", twisted, 1.0, true, 26187.5);
    check_offset("twisted cup, top open, 1.5", twisted, 1.5, true, 38940.7);
    check_offset("twisted cup, top open, 2", twisted, 2.0, true, 51468.9);
    check_offset("twisted cup, top open, 3", twisted, 3.0, true, 75838.7);
  }
}

void test_rounded_twisted_loft_offset_inside() {
  const TopoDS_Shape loft = twisted_loft();
  CHECK(!loft.IsNull());
  if (loft.IsNull()) {
    return;
  }
  CHECK(port::valid(loft));
  const std::vector<TopoDS_Edge> one = side_edges(loft, 1);
  const std::vector<TopoDS_Edge> six = side_edges(loft, 6);
  CHECK(one.size() == 1);
  CHECK(six.size() == 6);
  if (one.size() != 1 || six.size() != 6) {
    return;
  }
  const TopoDS_Shape rounded_once = port::rounded(loft, one, 4.0);
  CHECK(!rounded_once.IsNull() && port::valid(rounded_once));
  if (!rounded_once.IsNull()) {
    check_offset("one rounding, closed, 0.5", rounded_once, 0.5, false, 436743.0);
    check_offset("one rounding, closed, 2", rounded_once, 2.0, false, 386486.0);
  }
  const TopoDS_Shape rounded_all = port::rounded(loft, six, 4.0);
  CHECK(!rounded_all.IsNull() && port::valid(rounded_all));
  if (!rounded_all.IsNull()) {
    check_offset("six roundings, top open, 2", rounded_all, 2.0, true, 51551.6);
  }
  test_rounded_cup_rim_offset_inside();
}

} // namespace

MITCAD_PORT_TEST("3527", test_rounded_twisted_loft_offset_inside);
