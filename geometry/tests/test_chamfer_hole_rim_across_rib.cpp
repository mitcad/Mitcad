// SPDX-License-Identifier: MIT
// A hole's rim chamfered where a rib stands across the hole (mitcad#4896).
//
// A plate 40 x 40, 3 thick (z from -3 to 0), a rib standing on its top
// across the whole plate (y from -1.45 to 1.55, 10 high), and a hole of
// radius 1.75 about the z axis through the plate up to its top: the rib's
// foot is the hole's ceiling between the rib's walls. The hole's rim on the
// plate's top is two short arcs, one beyond each wall (y > 1.55 and
// y < -1.45), each ending at both its ends against its wall. Both arcs are
// chamfered with 2.5 at once, as a pattern repeats a hole's rim chamfer on
// a copy that lands across a rib.
//
// The geometry kernel's chamfer finds no face to end the bevels on (the
// walls stand above the plate, the bevels cut into it) and fails. The
// route that ends a dressup on the plane of the wall at its end took the
// region past one wall, which holds the arc's other end on that wall and
// the other arc past the other wall, as touching the chamfered edges
// elsewhere, and built nothing. Its region is now cut back to the band
// between the two walls, which touches the arcs at their ends only: the
// bevels end on the walls' planes, the walls grown down over the bevels'
// ends, as modellers build it.
//
// A second case turns the hole so that its seam lies on the arc beyond the
// higher wall, off its middle (mitcad#5077: a pattern's copy of a hole
// across a rib, the copy turned so that its seam lands there). That arc is
// then two edges, the rim of a piece of the plate's top narrower than the
// bevel near its ends; the cut of the band between the walls opens the
// hole's face, and the merge after it drops the seam and joins the two
// edges into one on the cleared body. The route found only edges of the
// cleared body with a picked edge's middle or ends and built nothing; it
// now takes the edge the two pieces are joined into.
//
// Checked, in both cases: one valid closed solid, every face named, the volume that of the
// plate, rib and hole less the bevel's frustum (radius 4.25 at the top to
// 1.75 at 2.5 below it) beyond the two walls, built apart with booleans
// (within 1e-6), the material between the walls under the rib kept and the
// bevels' material beyond them gone.

#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kHalf = 20.0;      // the plate's half width
constexpr double kThick = 3.0;      // the plate's thickness under its top (z = 0)
constexpr double kRibLow = -1.45;   // the rib's walls
constexpr double kRibHigh = 1.55;   //
constexpr double kRibHeight = 10.0; //
constexpr double kHole = 1.75;      // the hole's radius
constexpr double kBevel = 2.5;      // the chamfer

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return std::abs(props.Mass());
}

bool closed(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1;
}

bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

bool all_faces_named(const Shape& shape) {
  for (int f = 0; f < shape.face_count(); ++f) {
    if (shape.face_names(f).empty()) {
      std::fprintf(stderr, "face %d has no name (surface kind %d)\n", f,
                   static_cast<int>(BRepAdaptor_Surface(shape.face(f)).GetType()));
      return false;
    }
  }
  return true;
}

// A rectangle from (x0, y0) to (x1, y1), its sides c<first>...
Region rectangle(int first, double x0, double y0, double x1, double y1) {
  const std::vector<gp_Pnt2d> points{gp_Pnt2d(x0, y0), gp_Pnt2d(x1, y0), gp_Pnt2d(x1, y1), gp_Pnt2d(x0, y1)};
  Region region;
  Loop loop;
  std::string name = "r{";
  for (std::size_t i = 0; i < points.size(); ++i) {
    Segment segment;
    segment.name = "c" + std::to_string(first + static_cast<int>(i));
    segment.start = points[i];
    segment.end = points[(i + 1) % points.size()];
    loop.segments.push_back(segment);
    name += (i == 0 ? "" : ",") + segment.name;
  }
  region.loops.push_back(loop);
  region.name = name + "}";
  return region;
}

ShapePtr prism_z(const std::string& feature, std::vector<Region> regions, double start, double end) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = std::move(regions);
  spec.start = start;
  spec.end = end;
  return extrude(spec);
}

// The edges of the hole's rim on the plate's top (their middles on the
// circle at z = 0) beyond the wall at `wall`: y above it (`above`) or below.
std::vector<std::string> rim_edges_beyond(const Shape& shape, double wall, bool above) {
  std::vector<std::string> names;
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (BRep_Tool::Degenerated(TopoDS::Edge(shape.edge(i)))) {
      continue;
    }
    const BRepAdaptor_Curve curve(TopoDS::Edge(shape.edge(i)));
    const gp_Pnt m = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    const bool on_rim = std::abs(m.Z()) < 1e-6 && std::abs(std::hypot(m.X(), m.Y()) - kHole) < 1e-6;
    if (on_rim && (above ? m.Y() > wall : m.Y() < wall)) {
      names.push_back(shape.edge_name(i));
    }
  }
  return names;
}

// The hole's rim bevelled beyond both walls, its seam at `seam` (radians
// from the x axis; `split`: on the arc beyond the higher wall, which is then
// two edges).
void check_rim_arcs_on_both_sides_of_a_rib(double seam, bool split) {
  const ShapePtr plate = prism_z("F1", {rectangle(1, -kHalf, -kHalf, kHalf, kHalf)}, -kThick, 0.0);
  const ShapePtr rib = prism_z("F2", {rectangle(5, -kHalf, kRibLow, kHalf, kRibHigh)}, 0.0, kRibHeight);
  const BooleanResult joined = boolean(BooleanOp::Join, {plate.get()}, *rib);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  // The hole: a circle whose seam lies between the walls.
  Region circle;
  Loop loop;
  Segment round;
  round.name = "c9";
  round.kind = SegmentKind::Circle;
  round.center = gp_Pnt2d(0.0, 0.0);
  round.radius = kHole;
  round.rotation = seam;
  loop.segments.push_back(round);
  circle.loops.push_back(loop);
  circle.name = "r{c9}";
  const ShapePtr bore = prism_z("F3", {circle}, -kThick, 0.0);
  const BooleanResult holed = boolean(BooleanOp::Cut, {joined.pieces.front().shape.get()}, *bore);
  CHECK(holed.pieces.size() == 1);
  if (holed.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = holed.pieces.front().shape;
  // The two arcs of the rim on the plate's top, beyond the walls (the one
  // beyond the higher wall in two edges where the seam lies on it).
  const std::vector<std::string> beyond_high = rim_edges_beyond(*body, kRibHigh, true);
  const std::vector<std::string> beyond_low = rim_edges_beyond(*body, kRibLow, false);
  CHECK(beyond_high.size() == (split ? 2U : 1U));
  CHECK(beyond_low.size() == 1U);
  if (beyond_high.empty() || beyond_low.size() != 1U) {
    return;
  }
  ChamferSet set;
  set.edges = beyond_high;
  set.edges.push_back(beyond_low.front());
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = kBevel;
  ShapePtr made;
  try {
    made = chamfer("F4", *body, {set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the chamfer failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const TopoDS_Shape& shape = made->occt();
  CHECK(closed(shape));
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  CHECK(all_faces_named(*made));
  // The exact result: the body less the bevel's frustum beyond the walls.
  const TopoDS_Shape frustum =
      BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, -kBevel), gp_Dir(0.0, 0.0, 1.0)), kHole, kHole + kBevel, kBevel)
          .Shape();
  const double outer = 4.0 * (kHole + kBevel);
  TopoDS_Shape expected = body->occt();
  for (const auto& [y0, y1] : {std::pair<double, double>{kRibHigh, outer}, std::pair<double, double>{-outer, kRibLow}}) {
    const TopoDS_Shape beyond = BRepPrimAPI_MakeBox(gp_Pnt(-outer, y0, -outer), gp_Pnt(outer, y1, outer)).Shape();
    BRepAlgoAPI_Common part(frustum, beyond);
    CHECK(part.IsDone());
    BRepAlgoAPI_Cut less(expected, part.Shape());
    CHECK(less.IsDone());
    expected = less.Shape();
  }
  const double exact = volume_of(expected);
  const double got = volume_of(shape);
  std::printf("chamfered: %.9f mm3, the body less the frustum beyond the walls %.9f mm3 (the body %.9f)\n", got,
              exact, volume_of(body->occt()));
  CHECK_NEAR_TOL(got, exact, 1e-6);
  // Between the walls, over the hole's ceiling, the material stays; beyond
  // them the bevel's is gone, the rest of the plate there kept.
  const double z = -0.5;
  const double bevel_radius = kHole + (kBevel + z); // the frustum's radius at z
  CHECK(inside(*made, gp_Pnt(0.5 * (kHole + bevel_radius), 0.05, z)));
  CHECK(!inside(*made, gp_Pnt(0.0, kRibHigh + 0.5 * (bevel_radius - kRibHigh), z)));
  CHECK(!inside(*made, gp_Pnt(0.0, kRibLow - 0.5 * (bevel_radius + kRibLow), z)));
  CHECK(inside(*made, gp_Pnt(0.0, bevel_radius + 0.5, z)));
  CHECK(inside(*made, gp_Pnt(0.0, 0.05, 0.5)));
}

void test_rim_arcs_on_both_sides_of_a_rib() {
  check_rim_arcs_on_both_sides_of_a_rib(0.0, false);
}

// The hole's seam on the arc beyond the higher wall, off its middle (at 105
// degrees; the arc runs from about 62 to 118 degrees): that arc is two
// edges, as where a pattern's copy of the hole is turned so that its seam
// lands beyond a wall (mitcad#5077). The cut that takes the material
// between the walls away opens the hole's face, the merge after it drops
// the seam and joins the two edges into one, which the dressup of the
// cleared body is run on.
void test_seam_on_an_arc() {
  constexpr double kDegree = 3.14159265358979323846 / 180.0;
  check_rim_arcs_on_both_sides_of_a_rib(105.0 * kDegree, true);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_hole_rim_across_rib) {
  test::guarded("a hole's rim chamfered on both sides of a rib across it",
                test::test_rim_arcs_on_both_sides_of_a_rib);
  test::guarded("the same with the hole's seam on one of the arcs", test::test_seam_on_an_arc);
  if (test::failures == 0) {
    std::puts("test_chamfer_hole_rim_across_rib: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
