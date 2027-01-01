// SPDX-License-Identifier: MIT
// Port patch 6761 (mitcad#6761; the body reported is GitHub
// mitcad/Mitcad#641's three-way pipe): the Rounded shell (the thick solid,
// arc join) of a body whose creases turn from concave to convex inside their
// edges.
//
// The body: a ruled side from a circle of radius 20 at z = 0 (on the z axis)
// to one of 10 at z = -40 centred at x = 25 (an oblique cone), a cylinder of
// 20 from z = 0 to 15 on it and one of 10 under it down to z = -55, joined.
// Along the top rim, at the angle t round it, the side leans out from the
// axis by (25 cos t - 10) / 40 going down: the rim is concave where
// cos t > 10 / 25 and convex past it, the faces tangent at 66.4 degrees; the
// lower rim the other way round. Shelled 2 inside with both ends open: before,
// the kernel took the kind at an edge's middle for the whole edge and rolled
// a tube along all of it, the offsets of the faces ran on past their section
// where the rim is convex, and the inside of the wall crossed itself, in a
// solid the checker calls valid.
//
// Shelled 1 inside, the sections of the offsets along the convex parts are
// flat slivers over the rims, and the intersection of the offsets missed
// them.
//
// The three-way pipe itself (the body of the port test 2418, built there the
// same way: MitCad's loft, a cylinder on each end, mirrored and joined, the
// crotch rounded 20), shelled 5 inside with its three ends open: besides its
// rims, the crotch's rounding vanishes to a point where the top cylinder
// touches it, and the offsets of the two meet there in a short edge (0.118
// long), which the arc join did not look for: no closed wall.
//
// A block 60 x 24 x 15 with a ruled part 20 high on it, whose front runs from
// the block's straight front edge to a curve that leans out in the middle and
// in at both sides: that edge turns twice, and the tube on its middle piece
// closes in a point at both ends. The kernel measured the angle of a tube at
// points chosen by the bend of its curves, on straight ones at the ends alone:
// 0 there, a section of one pole, and GeomFill_CircularBlendFunc::GetTolerance
// wrote beside an array (the process ended with a double free).
//
// The turns are taken however little the crease leaves tangency (mitcad#7333):
// cases on either side of each rule of the patch's header, below, and in
// p7333-crease-fading-out-between-smooth-edges.cpp (registered under 6761) a
// turn beside a corner where the crease fades out.
//
// Expected: one valid solid, and no point of the wall's inside nearer than
// the wall to a face kept (the nodes of the inside's triangles, which lie on
// its faces, within 0.002).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <string>

#include <BOPAlgo_Builder.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <OSD_Environment.hxx>
#include <Poly_Triangulation.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Trsf.hxx>

#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/profile.hpp"
#include "port_test.hpp"

namespace {

namespace g = mitcad::geometry;

constexpr double kTop = 20.0;
constexpr double kBottom = 10.0;
constexpr double kShift = 25.0;
constexpr double kHeight = 40.0;
constexpr double kEnds = 15.0;

TopoDS_Wire circle(double x, double z, double radius) {
  const gp_Circ circ(gp_Ax2(gp_Pnt(x, 0, z), gp_Dir(0, 0, 1)), radius);
  return BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(circ).Edge()).Wire();
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse fuse(a, b);
  return fuse.IsDone() && !fuse.HasErrors() ? fuse.Shape() : TopoDS_Shape();
}

TopoDS_Shape elbow(double shift = kShift, double bottom = kBottom) {
  BRepOffsetAPI_ThruSections side(true, true);
  side.AddWire(circle(0, 0, kTop));
  side.AddWire(circle(shift, -kHeight, bottom));
  side.Build();
  if (!side.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape up =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), kTop, kEnds).Shape();
  const TopoDS_Shape down =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(shift, 0, -kHeight - kEnds), gp_Dir(0, 0, 1)), bottom, kEnds)
          .Shape();
  const TopoDS_Shape half = fused(side.Shape(), up);
  return half.IsNull() ? half : fused(half, down);
}

TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  if (a.IsNull() || b.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape whole = fused(a, b);
  if (whole.IsNull()) {
    return whole;
  }
  ShapeUpgrade_UnifySameDomain unify(whole, true, true, false);
  unify.Build();
  return unify.Shape();
}

// The three-way pipe with its crotch rounded 20 (the port test 2418's).
TopoDS_Shape pipe() {
  const auto section = [](double cx, double z, double radius, const char* name) {
    g::LoftSection s;
    s.frame.origin = gp_Pnt(0, 0, z);
    s.region = g::circle_region(cx, 0, radius);
    s.region.loops[0].segments[0].name = name;
    s.region.name = std::string("r{") + name + "}";
    return s;
  };
  g::LoftSpec spec;
  spec.feature = "F4";
  spec.sections = {section(0.0, 315.0, 170.0, "c2"), section(225.0, 0.0, 85.0, "c1")};
  spec.merge_tangent = true;
  const TopoDS_Shape up =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 315.0), gp_Dir(0, 0, 1)), 170.0, 60.0).Shape();
  const TopoDS_Shape down =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(225.0, 0, -15.0), gp_Dir(0, 0, 1)), 85.0, 15.0).Shape();
  const TopoDS_Shape right = joined(joined(g::loft(spec)->occt(), up), down);
  if (right.IsNull()) {
    return right;
  }
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)));
  const TopoDS_Shape body = joined(right, BRepBuilderAPI_Transform(right, mirror, true).Shape());
  if (body.IsNull()) {
    return body;
  }
  // The crease between the two cones, in the plane x = 0 below the top.
  return port::rounded(body, port::edges_where(body, [](const gp_Pnt& p) {
                         return std::abs(p.X()) < 1e-3 && p.Z() < 314.0;
                       }),
                       20.0);
}

// The block whose straight front edge turns twice. Given `head_front`, the
// front of the ruled part's top runs along that Bezier curve instead.
TopoDS_Shape block(std::initializer_list<double> head_front = {3.0, -5.0, -5.0, -5.0, 3.0}) {
  const gp_Pnt low[4] = {gp_Pnt(0, 0, 0), gp_Pnt(60, 0, 0), gp_Pnt(60, 24, 0), gp_Pnt(0, 24, 0)};
  BRepBuilderAPI_MakeWire foot;
  for (int i = 0; i < 4; ++i) {
    foot.Add(BRepBuilderAPI_MakeEdge(low[i], low[(i + 1) % 4]).Edge());
  }
  const int                  count = static_cast<int>(head_front.size());
  NCollection_Array1<gp_Pnt> poles(1, count);
  int                        at = 0;
  for (const double y : head_front) {
    poles(at + 1) = gp_Pnt(60.0 * at / (count - 1), y, 20);
    ++at;
  }
  const occ::handle<Geom_BezierCurve> front = new Geom_BezierCurve(poles);
  const gp_Pnt right(60, 24, 20);
  const gp_Pnt left(0, 24, 20);
  BRepBuilderAPI_MakeWire head;
  head.Add(BRepBuilderAPI_MakeEdge(front).Edge());
  head.Add(BRepBuilderAPI_MakeEdge(poles(count), right).Edge());
  head.Add(BRepBuilderAPI_MakeEdge(right, left).Edge());
  head.Add(BRepBuilderAPI_MakeEdge(left, poles(1)).Edge());
  if (!foot.IsDone() || !head.IsDone()) {
    return TopoDS_Shape();
  }
  BRepOffsetAPI_ThruSections side(true, true);
  side.AddWire(foot.Wire());
  side.AddWire(head.Wire());
  side.Build();
  if (!side.IsDone()) {
    return TopoDS_Shape();
  }
  return joined(side.Shape(), BRepPrimAPI_MakeBox(gp_Pnt(0, 0, -15), gp_Pnt(60, 24, 0)).Shape());
}

bool flat_at(const TopoDS_Shape& face, double z) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
  box.Get(x1, y1, z1, x2, y2, z2);
  return std::abs(z1 - z) < 1e-6 && std::abs(z2 - z) < 1e-6;
}

void thick_solid(BRepOffsetAPI_MakeThickSolid& maker, const TopoDS_Shape& body,
                 const NCollection_List<TopoDS_Shape>& open, double wall) {
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, open, -wall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "wall %g: the thick solid raised '%s'\n", wall, failure.what());
  }
}

// What check_wall looks at in the solid `maker` made; `kept`: the faces kept;
// the rest as check_wall has it.
void check_made(BRepOffsetAPI_MakeThickSolid& maker, const TopoDS_Shape& kept, int openings, double wall,
                double deflection, int least_tubes, double widest_vertex, double volume) {
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::fprintf(stderr, "wall %g: not done: error %d\n", wall, static_cast<int>(maker.MakeOffset().Error()));
    return;
  }
  const TopoDS_Shape result = maker.Shape();
  if (!port::valid(result)) {
    std::fprintf(stderr, "check failed: wall %g, %d openings: %d solids, not valid, tolerance %.9g mm\n", wall, openings,
                 port::count_of(result, TopAbs_SOLID), port::max_tolerance(result));
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  double widest = 0.0;
  for (TopExp_Explorer it(result, TopAbs_VERTEX); it.More(); it.Next()) {
    widest = std::max(widest, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  std::printf("wall %g: the widest vertex %.3g\n", wall, widest);
  CHECK(widest <= widest_vertex);
  BRep_Builder builder;
  // The inside: what the kept faces, their edges and corners generated.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> from;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> inside;
  TopExp::MapShapes(kept, TopAbs_FACE, from);
  const int faces = from.Extent();
  TopExp::MapShapes(kept, TopAbs_EDGE, from);
  int tubes = 0;
  for (int i = 1; i <= from.Extent(); ++i) {
    for (NCollection_List<TopoDS_Shape>::Iterator it(maker.Generated(from(i))); it.More(); it.Next()) {
      if (it.Value().ShapeType() == TopAbs_FACE && inside.FindIndex(it.Value()) == 0) {
        inside.Add(it.Value());
        tubes += i > faces ? 1 : 0;
      }
    }
  }
  // (An edge split at its turns inside the kernel gives its tubes all the
  // same: one at least on the concave part of each rim.)
  CHECK(tubes >= least_tubes);
  CHECK(inside.Extent() >= faces + least_tubes);
  BRepMesh_IncrementalMesh mesh(result, deflection, false, 0.2);
  // One search for all the nodes: one for each computed the boxes of the kept
  // faces anew every time, for the same least distance (mitcad#8007).
  TopoDS_Compound nodes;
  builder.MakeCompound(nodes);
  for (int i = 1; i <= inside.Extent(); ++i) {
    TopLoc_Location location;
    const auto triangles = BRep_Tool::Triangulation(TopoDS::Face(inside(i)), location);
    CHECK(!triangles.IsNull());
    if (triangles.IsNull()) {
      continue;
    }
    for (int n = 1; n <= triangles->NbNodes(); ++n) {
      builder.Add(nodes, BRepBuilderAPI_MakeVertex(triangles->Node(n).Transformed(location.Transformation())).Vertex());
    }
  }
  const BRepExtrema_DistShapeShape distance(nodes, kept);
  const bool                       found = distance.IsDone() && distance.NbSolution() > 0;
  const double                     least = found ? distance.Value() : 1e9;
  const gp_Pnt                     at = found ? distance.PointOnShape1(1) : gp_Pnt();
  std::printf("wall %g: volume %.3f, %d faces inside (%d tubes), nearest the kept faces %.5f at (%.3f %.3f %.3f)\n",
              wall, port::volume_of(result), inside.Extent(), tubes, least, at.X(), at.Y(), at.Z());
  CHECK(std::abs(least - std::abs(wall)) <= 0.002);
  CHECK(volume == 0.0 || std::abs(std::abs(port::volume_of(result)) - volume) <= 0.5);
}

// The body shelled `wall` inside, Rounded, with its flat faces at the heights
// `ends` (`openings` of them) open; `deflection` of the triangles whose nodes
// are measured; `least_tubes` roundings at least along its creases, no vertex
// wider than `widest_vertex`. A `wall` below 0 is one outside. `volume`: the
// wall's, within 0.5; 0 where none is known.
void check_wall(const TopoDS_Shape& body, std::initializer_list<double> ends, int openings, double wall,
                double deflection, int least_tubes = 2, double widest_vertex = 1.0, double volume = 0.0) {
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  NCollection_List<TopoDS_Shape> open;
  TopoDS_Compound kept;
  BRep_Builder builder;
  builder.MakeCompound(kept);
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Shape face = it.Current();
    if (std::any_of(ends.begin(), ends.end(), [&](double z) { return flat_at(face, z); })) {
      open.Append(it.Current());
    } else {
      builder.Add(kept, it.Current());
    }
  }
  CHECK(open.Extent() == openings);
  const int                    failures = test::failures;
  BRepOffsetAPI_MakeThickSolid maker;
  thick_solid(maker, body, open, wall);
  check_made(maker, kept, openings, wall, deflection, least_tubes, widest_vertex, volume);
  if (test::failures > failures) {
    // which sections were found along each crease, whole or in part (mitcad#8004)
    std::fprintf(stderr, "wall %g failed; once more with the offset's trace:\n", wall);
    OSD_Environment trace("MITCAD_TRACE_OFFSET_CREASE", "1");
    trace.Build();
    BRepOffsetAPI_MakeThickSolid traced;
    thick_solid(traced, body, open, wall);
    trace.Remove();
  }
}

void test_wall_2() { check_wall(elbow(), {kEnds, -kHeight - kEnds}, 2, 2.0, 0.05); }

void test_wall_1() { check_wall(elbow(), {kEnds, -kHeight - kEnds}, 2, 1.0, 0.05); }

// Port patch 8004 (mitcad#8004): the intersection finds the section of the
// offsets across a turn in part, by the last digits. Beside the lower rim here
// it found one half only of the first body's, and of the second's one half
// 0.0016 short of the turn and then the same half again, whole: no wall.
void test_section_found_in_part() { check_wall(elbow(18.0), {kEnds, -kHeight - kEnds}, 2, 2.0, 0.05, 3); }

void test_section_found_in_part_and_again() {
  check_wall(elbow(25.0, 12.0), {kEnds, -kHeight - kEnds}, 2, 1.0, 0.05, 3);
}

void test_pipe_crotch_rounded_5() { check_wall(pipe(), {375.0, -15.0}, 3, 5.0, 1.0); }

// The rules of the turns (mitcad#7333), a case on either side of each.

// No least sine: the sine at the middle of the top rim's concave part is
// 0.75 (shift - 10) / 40, 1e-6 at a shift of 10.00005. The patch's first form
// left a rim whole under 0.01 (10.53).
void test_rim_a_millionth_past_tangency() { check_wall(elbow(10.00005), {kEnds, -kHeight - kEnds}, 2, 2.0, 0.05, 1); }

// The front leaning by s ((2 t - 1.03)^2 - d^2) at t along the edge: past
// tangency for d of its length, 0.12 of 60, between two of the 33 points the
// turns are looked for from.
TopoDS_Shape dipping(double s, double d) {
  return block({s * (1.03 * 1.03 - d * d), s * (1.03 * 1.03 - d * d - 2.0 * 1.03), s * (0.97 * 0.97 - d * d)});
}

void test_two_turns_between_the_points_looked_at() { check_wall(dipping(6.0, 0.002), {20.0, -15.0}, 2, 1.0, 0.05, 0); }

void test_two_turns_between_the_points_looked_at_the_other_way() {
  check_wall(dipping(-6.0, 0.002), {20.0, -15.0}, 2, 1.0, 0.05, 1);
}

// The front leaning by s (t - 1 + d): one turn, d of the edge before its end,
// 1.2 mm from the corner. Shelled 1 the end past it is outside the side's
// wall and has its own join, shelled 2 it lies in it.
TopoDS_Shape turning_at_the_end(double s, double d) { return block({s * (d - 1.0), s * (d - 0.5), s * d}); }

void test_end_outside_the_side_s_wall() {
  check_wall(turning_at_the_end(-6.0, 0.02), {20.0, -15.0}, 2, 1.0, 0.05, 1);
}

void test_end_in_the_side_s_wall() { check_wall(turning_at_the_end(-6.0, 0.02), {20.0, -15.0}, 2, 2.0, 0.05, 0); }

// The same turn, d of the edge before its end, where the edges are known to
// `tolerance` only. Past it the offsets are apart by the largest sine there,
// |s| d / 20, times the wall or the way to the end, whichever is less. Within
// the tolerance the turn is left with the end, over it, it is split
// (mitcad#7605).
void check_wide_edges(const TopoDS_Shape& body, double tolerance, double wall, int least_tubes) {
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  std::printf("edges %g wide\n", tolerance);
  ShapeFix_ShapeTolerance().SetTolerance(body, tolerance, TopAbs_EDGE);
  ShapeFix_ShapeTolerance().SetTolerance(body, tolerance, TopAbs_VERTEX);
  check_wall(body, {20.0, -15.0}, 2, wall, 0.05, least_tubes);
}

// Just within and just over it: 0.006 apart at 1.
void test_turn_within_the_edge_s_tolerance_of_the_end() {
  check_wide_edges(turning_at_the_end(6.0, 0.02), 0.0062, 1.0, 1);
  check_wide_edges(turning_at_the_end(-6.0, 0.02), 0.0062, 1.0, 0);
}

void test_turn_over_the_edge_s_tolerance_from_the_end() {
  check_wide_edges(turning_at_the_end(6.0, 0.02), 0.0058, 1.0, 1);
  check_wide_edges(turning_at_the_end(-6.0, 0.02), 0.0058, 1.0, 1);
}

// The analysis takes faces for tangent whose angle in the middle of their edge
// is within one that grows with the body's tolerance over the wall: 0.24 for
// 0.03 over 1, the angle there 0.14. The edge got no tube.
void test_edge_of_one_kind_known_to_less_than_its_angle() {
  check_wide_edges(block({-2.8, -2.8, -2.8}), 0.03, 1.0, 1);
}

// The other lean (mitcad#7704): the join is the section of the two offsets, and
// a border of the one runs beside it, 0.070 away for a sine of 0.14 and 0.193
// for 0.37. The border's ends, as wide as that where the edges are known to
// 0.03, took the section for the border, and no wall came. (0.025 was built.)
// As its code reads, patch 7243 narrowed that reach to twice the edges' tolerance:
// 0.06 for 0.03, short of both, and 0.15 for 0.075, over the 0.070.
void test_section_beside_a_border_as_wide_as_the_way_to_it() {
  check_wide_edges(block({2.8, 2.8, 2.8}), 0.03, 1.0, 0);
  check_wide_edges(block({2.8, 2.8, 2.8}), 0.075, 1.0, 0);
  check_wide_edges(block({8.0, 8.0, 8.0}), 0.03, 1.0, 0);
}

// The nearest a body gets to patch 7704's limit: the section beside its border by
// half the angle of the faces times the wall, and faces within a tenth of a
// radian have theirs found along the edge (patch 7605). The front leans by 0.102
// and by 0.097.
void test_section_beside_a_border_at_the_least_angle_of_a_crease() {
  check_wide_edges(block({2.05, 2.05, 2.05}), 0.03, 1.0, 0);
  check_wide_edges(block({1.95, 1.95, 1.95}), 0.03, 1.0, 0);
}

// The sine along the top rim's concave part is 3.75e-4 at most (as above): the
// section of the offsets, known to its tolerance over that, runs to and fro over
// their borders, and was cut in two there (mitcad#7605).
void test_rim_whose_section_strays_past_its_border() {
  check_wall(elbow(10.02), {kEnds, -kHeight - kEnds}, 2, 1.0, 0.05, 1);
}

// Faces within a tenth of a radian of tangent all along the edge
// (mitcad#7605): the analysis took them for smooth there, and no wall came.
// The edge turning once and not at all, by a sine of 0.0011 at most there: the
// walk of the offsets, that flat to each other, found no section.
void test_nearly_tangent_edge_turning_once() {
  check_wall(turning_at_the_end(1.0, 0.05), {20.0, -15.0}, 2, 1.0, 0.05, 1);
}

void test_nearly_tangent_edge_of_one_kind() {
  check_wall(block({0.002, 0.012, 0.022}), {20.0, -15.0}, 2, 2.0, 0.05, 0);
}

// Concave by a sine of 0.05 at its ends and tangent in its middle, without a
// turn: the tube closes in a point there and opens again. Taken for smooth, the
// edge got one image for both offsets, and no wall came. (The convex one keeps
// that image: 7490's port test.)
void test_nearly_tangent_edge_touching_in_its_middle() {
  check_wall(block({-1.0, 1.0, -1.0}), {20.0, -15.0}, 2, 1.0, 0.05, 1);
}

// The section of the offsets beside a turn stops 0.0054 short of the point the
// tube closes in, on the wall 2 outside. It is computed on to it: the point's
// vertex was as wide as the gap (0.00003 in the lab now).
void test_section_short_of_the_turn() {
  check_wall(elbow(), {kEnds, -kHeight - kEnds}, 2, -2.0, 0.05, 2, 0.001);
}

// Patch 7333's limit of a sine of 1e-4 in the middle of an edge, under which no
// section is computed anew on to a turn (SectionOnToTurns): the wall is right on
// either side of it. The short parts of the rims have 0.75 (shift - 10) / 40
// there: 0.94e-4 and 1.05e-4.
void test_rims_beside_the_least_sine_of_a_section_run_on() {
  for (const double shift : {10.005, 10.0056}) {
    std::printf("the lower circle %g aside\n", shift);
    check_wall(elbow(shift), {kEnds, -kHeight - kEnds}, 2, -2.0, 0.05, 1, 0.001);
  }
}

// The same limit at an edge's end that is no turn: a vertex on the top rim, on
// the side of it that leans out by the sine `sine`, a tenth of a millimetre from
// the turn.
TopoDS_Shape elbow_with_a_vertex_on_its_rim(double shift, double sine) {
  const double    angle = std::acos((10.0 + kHeight * sine) / shift);
  BOPAlgo_Builder splitter;
  splitter.AddArgument(elbow(shift));
  splitter.AddArgument(BRepBuilderAPI_MakeVertex(gp_Pnt(kTop * std::cos(angle), kTop * std::sin(angle), 0)).Vertex());
  splitter.Perform();
  if (splitter.HasErrors()) {
    return TopoDS_Shape();
  }
  TopExp_Explorer solid(splitter.Shape(), TopAbs_SOLID);
  return solid.More() ? solid.Current() : TopoDS_Shape();
}

void test_vertex_beside_a_turn_at_the_least_sine() {
  const int edges = port::count_of(elbow(10.02), TopAbs_EDGE);
  for (const double sine : {0.9e-4, 1.1e-4}) {
    const TopoDS_Shape body = elbow_with_a_vertex_on_its_rim(10.02, sine);
    std::printf("a vertex where the rim's sine is %g\n", sine);
    CHECK(!body.IsNull() && port::count_of(body, TopAbs_EDGE) == edges + 1);
    check_wall(body, {kEnds, -kHeight - kEnds}, 2, -1.0, 0.05, 1);
  }
}

// Port patch 8028 (mitcad#8028): the block's front leans out at a corner, so its
// edge ends concave there, and the wall is outside. The tubes of the two upright
// edges at that corner meet in a section that runs past the tubes' own faces, and
// its curves on them were looked for within the faces only: an exception, no wall.
// The front leans out at both ends, one deeper than the other, and at the first
// end alone; on the last front, which leans out at its second end, the section of
// a tube and a face's offset is traced again too, with the same fault there. The
// volumes are calculated: the points outside the block nearer than the wall to
// its sides, those run on past the open top and bottom. (Sharp joins have 30 mm3
// more at 1.)
void test_edge_that_ends_concave_at_a_corner() {
  struct Case {
    double front[3];
    double wall;
    double volume;
  };
  for (const Case& c : {Case{{-3.0, 5.0, -3.0}, 1.0, 6057.507}, Case{{-3.0, 5.0, -3.0}, 0.5, 3001.165},
                        Case{{-4.0, 6.0, -1.0}, 1.0, 6049.959}, Case{{-2.0, 7.0, -5.0}, 1.0, 6074.063},
                        Case{{-6.0, 3.0, 3.0}, 1.0, 6037.663}, Case{{6.0, -3.0, -3.0}, 1.5, 9049.079}}) {
    std::printf("the front %g, %g, %g\n", c.front[0], c.front[1], c.front[2]);
    check_wall(block({c.front[0], c.front[1], c.front[2]}), {20.0, -15.0}, 2, -c.wall, 0.05, 4, 1.0, c.volume);
  }
}

void test_straight_edge_turning_twice() { check_wall(block(), {20.0, -15.0}, 2, 1.0, 0.05, 1); }

} // namespace

MITCAD_PORT_TEST("6761", test_wall_2);
MITCAD_PORT_TEST("6761", test_wall_1);
MITCAD_PORT_TEST("6761", test_section_found_in_part);
MITCAD_PORT_TEST("6761", test_section_found_in_part_and_again);
MITCAD_PORT_TEST("6761", test_pipe_crotch_rounded_5);
MITCAD_PORT_TEST("6761", test_straight_edge_turning_twice);
MITCAD_PORT_TEST("6761", test_edge_that_ends_concave_at_a_corner);
MITCAD_PORT_TEST("6761", test_rim_a_millionth_past_tangency);
MITCAD_PORT_TEST("6761", test_two_turns_between_the_points_looked_at);
MITCAD_PORT_TEST("6761", test_two_turns_between_the_points_looked_at_the_other_way);
MITCAD_PORT_TEST("6761", test_end_outside_the_side_s_wall);
MITCAD_PORT_TEST("6761", test_end_in_the_side_s_wall);
MITCAD_PORT_TEST("6761", test_section_short_of_the_turn);
MITCAD_PORT_TEST("6761", test_rims_beside_the_least_sine_of_a_section_run_on);
MITCAD_PORT_TEST("6761", test_vertex_beside_a_turn_at_the_least_sine);
MITCAD_PORT_TEST("6761", test_turn_within_the_edge_s_tolerance_of_the_end);
MITCAD_PORT_TEST("6761", test_turn_over_the_edge_s_tolerance_from_the_end);
MITCAD_PORT_TEST("6761", test_edge_of_one_kind_known_to_less_than_its_angle);
MITCAD_PORT_TEST("6761", test_section_beside_a_border_as_wide_as_the_way_to_it);
MITCAD_PORT_TEST("6761", test_section_beside_a_border_at_the_least_angle_of_a_crease);
MITCAD_PORT_TEST("6761", test_rim_whose_section_strays_past_its_border);
MITCAD_PORT_TEST("6761", test_nearly_tangent_edge_turning_once);
MITCAD_PORT_TEST("6761", test_nearly_tangent_edge_of_one_kind);
MITCAD_PORT_TEST("6761", test_nearly_tangent_edge_touching_in_its_middle);
