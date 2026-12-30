// SPDX-License-Identifier: MIT
// Port patch 7333 (mitcad#7333; the body reported is GitHub
// mitcad/Mitcad#1939's): the offset of a crease whose angle fades out towards
// a corner, between edges its faces meet smoothly, and what was wrong beside
// it.
//
// 1. The crease (test_crease_fading_out_*). A block 40 x 40 x 40 under three
// faces that meet in the corner (0, 0, 0): a flat one, one smooth with it that
// falls away as z = -0.01 x^2, and one that falls as z = -0.0015 y x^2, smooth
// with both along x = 0 and meeting the flat one in a crease whose slope goes
// from 0.6 to nothing at the corner. Its faces are on each other's edges, or
// 0.0002 off them, joined within twice that, as those of a stitched body. With
// its bottom open, a wall 1, 2 and 3 thick inside. Before: Rounded no wall at
// all, Sharp none where the faces are off. Expected: one valid solid with 15
// faces, its volume as measured in the OCCT lab, no edge or vertex of it wider
// than a hundredth of a millimetre.
//
// 2. A curve along the offset of a B-spline surface of 100 spans
// (test_curve_on_an_offset_of_many_spans, BRepLib::BuildCurve3d): on the
// offset within 1e-5. The offset's spans were not counted, and the curve got
// the pieces of a plain surface.
//
// 3. The curves of an offset edge on its two faces keep their parameters when
// the edge is extended (BRepOffset_Inter2d::ExtentEdge) and one of them cannot
// be projected again from the edge's new 3D curve.
//
// The edge there: the segment from (0, 0, 0) to (10, 0, 0) (its range 0 to 10)
// with two curves, both the line v = 0 with u = t, as in the test of patch
// 1180: one on the plane z = 0 trimmed to u from -2 to 12, the other on a
// B-spline surface of degree 1 from u = -4 to 14. That surface lies 0.001 over
// the plane from u = 0 on, as the offsets of two faces do that are tangent
// only nearly, and rises as a ramp of slope 1/4 before it. The new 3D curve
// starts half a millimetre from the ramp, so the projection fails; the curve
// is not on the 3D curve within the edge's tolerance either, so patch 1180
// does not keep it. BRepLib::SameParameter then took the curve, which had kept
// its own longer range, for one of another parametrisation and mapped that
// range onto the edge's: by the ranges here (-4 to 14 onto -0.125 to 10.125)
// the curve slipped 3.8 mm along the edge.
//
// Checked: at every millimetre of the edge's own range its curve on the
// B-spline lies where the 3D curve does, within the 0.03 by which the two part
// where the extension ends (it is halved until they are within a twentieth of
// the offset), and the edge's tolerance is no more than that twentieth.
// Mirrored, the ramp past the edge's other end, the same.
//
// The reported body, its walls built with the kernel's Sharp join, is
// geometry.shell_wall_crossing's (made again from its sizes) and
// cli.shell_surface_body_reported_sharp_*'s (the design itself).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BOPAlgo_MakerVolume.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <Bnd_Box.hxx>
#include <BRepOffset_Inter2d.hxx>
#include <BRep_Builder.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_Plane.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_List.hxx>
#include <OSD_Environment.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kOffset = 1.0;
constexpr double kApart  = 0.001;

// The B-spline surface of degree 1 over u from -4 to 14 and v from -1 to 1,
// (x, y, z) = (u, v, z(u)): kApart over the plane z = 0 along the edge, rising
// with slope 1/4 before u = 0, or past u = 10 where `at_last`.
occ::handle<Geom_BSplineSurface> ramp(bool at_last) {
  const double               xs[4] = {-4.0, 0.0, 10.0, 14.0};
  const double               zs[4] = {at_last ? kApart : kApart + 1.0, kApart, kApart,
                                      at_last ? kApart + 1.0 : kApart};
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 2);
  NCollection_Array1<double> uknots(1, 4);
  NCollection_Array1<int>    umults(1, 4);
  for (int i = 1; i <= 4; ++i) {
    poles.SetValue(i, 1, gp_Pnt(xs[i - 1], -1.0, zs[i - 1]));
    poles.SetValue(i, 2, gp_Pnt(xs[i - 1], 1.0, zs[i - 1]));
    uknots.SetValue(i, xs[i - 1]);
    umults.SetValue(i, (i == 1 || i == 4) ? 2 : 1);
  }
  NCollection_Array1<double> vknots(1, 2);
  NCollection_Array1<int>    vmults(1, 2);
  vknots.SetValue(1, -1.0);
  vknots.SetValue(2, 1.0);
  vmults.Init(2);
  return new Geom_BSplineSurface(poles, uknots, vknots, umults, vmults, 1, 1);
}

void check_extended(bool at_last) {
  const occ::handle<Geom_BSplineSurface> surface = ramp(at_last);
  const occ::handle<Geom_Plane>          base    = new Geom_Plane(gp_Ax3(gp::XOY()));
  const occ::handle<Geom_Surface> plane = new Geom_RectangularTrimmedSurface(base, -2.0, 12.0, -5.0, 5.0);
  // (Two curves: ExtentEdge tells the one from the other by its handle.)
  const occ::handle<Geom2d_Line> on_plane   = new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(1.0, 0.0));
  const occ::handle<Geom2d_Line> on_surface = new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(1.0, 0.0));
  BRep_Builder                   builder;
  TopoDS_Edge                    edge;
  builder.MakeEdge(edge);
  builder.UpdateEdge(edge, on_plane, plane, TopLoc_Location(), 1e-7);
  builder.UpdateEdge(edge, on_surface, surface, TopLoc_Location(), 1e-7);
  builder.Range(edge, 0.0, 10.0);

  TopoDS_Edge longer;
  bool        done = false;
  try {
    OCC_CATCH_SIGNALS
    done = BRepOffset_Inter2d::ExtentEdge(edge, longer, kOffset);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "ExtentEdge: %s\n", failure.what());
  }
  CHECK(done && !longer.IsNull());
  if (!done || longer.IsNull()) {
    return;
  }
  double                          first = 0.0, last = 0.0;
  const occ::handle<Geom_Curve>   curve  = BRep_Tool::Curve(longer, first, last);
  double                          pfirst = 0.0, plast = 0.0;
  const occ::handle<Geom2d_Curve> pcurve =
    BRep_Tool::CurveOnSurface(longer, surface, TopLoc_Location(), pfirst, plast);
  CHECK(!curve.IsNull() && !pcurve.IsNull());
  if (curve.IsNull() || pcurve.IsNull()) {
    return;
  }
  double off = 0.0;
  for (int i = 0; i <= 10; ++i) {
    const gp_Pnt2d uv = pcurve->Value(i);
    off               = std::max(off, surface->Value(uv.X(), uv.Y()).Distance(curve->Value(i)));
  }
  std::printf("ramp %s the edge: extended over [%g, %g], tolerance %.3g, its curve on the B-spline %.3g mm off\n",
              at_last ? "past" : "before", first, last, BRep_Tool::Tolerance(longer), off);
  CHECK(first < 0.0 && last > 10.0);
  CHECK(off <= 0.03);
  CHECK(BRep_Tool::Tolerance(longer) <= 0.05 * kOffset);
}

void test_curves_keep_their_parameters() { check_extended(false); }

void test_curves_keep_their_parameters_past_the_last_end() { check_extended(true); }

// The Bezier face through two rows of poles, x along them.
TopoDS_Face bezier(const std::vector<gp_Pnt>& low, const std::vector<gp_Pnt>& high) {
  const int                  count = static_cast<int>(low.size());
  NCollection_Array2<gp_Pnt> poles(1, count, 1, 2);
  for (int i = 0; i < count; ++i) {
    const auto at = static_cast<std::size_t>(i);
    poles.SetValue(i + 1, 1, low[at]);
    poles.SetValue(i + 1, 2, high[at]);
  }
  return BRepBuilderAPI_MakeFace(new Geom_BezierSurface(poles), Precision::Confusion()).Face();
}

constexpr double kNoTurn = -1.0;

// The block, the falling face `gap` over its place. Given `turn`, its crease
// turns once more, that far before the corner: z = 7.5e-5 y x^2 (x + turn). 0:
// it only fades out there, a degree slower.
TopoDS_Shape block(double gap, double turn = kNoTurn) {
  const double        low = -0.0015 * 20.0 * 400.0 + gap;
  NCollection_List<TopoDS_Shape> faces;
  faces.Append(BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), -20, 0, -20, 0).Face());
  faces.Append(bezier({gp_Pnt(0, -20, 0), gp_Pnt(10, -20, 0), gp_Pnt(20, -20, -4)},
                      {gp_Pnt(0, 20, 0), gp_Pnt(10, 20, 0), gp_Pnt(20, 20, -4)}));
  if (turn >= 0.0) {
    const double third = 20.0 / 3.0;
    faces.Append(bezier({gp_Pnt(-20, 0, gap), gp_Pnt(-2 * third, 0, gap), gp_Pnt(-third, 0, gap), gp_Pnt(0, 0, gap)},
                        {gp_Pnt(-20, 20, 0.0015 * 400.0 * (turn - 20.0) + gap),
                         gp_Pnt(-2 * third, 20, 0.0015 * 400.0 * turn / 3.0 + gap), gp_Pnt(-third, 20, gap),
                         gp_Pnt(0, 20, gap)}));
  } else {
    faces.Append(bezier({gp_Pnt(-20, 0, gap), gp_Pnt(-10, 0, gap), gp_Pnt(0, 0, gap)},
                        {gp_Pnt(-20, 20, low), gp_Pnt(-10, 20, gap), gp_Pnt(0, 20, gap)}));
  }
  const gp_Pln sides[5] = {gp_Pln(gp_Pnt(-20, 0, 0), gp_Dir(-1, 0, 0)), gp_Pln(gp_Pnt(20, 0, 0), gp_Dir(1, 0, 0)),
                           gp_Pln(gp_Pnt(0, -20, 0), gp_Dir(0, -1, 0)), gp_Pln(gp_Pnt(0, 20, 0), gp_Dir(0, 1, 0)),
                           gp_Pln(gp_Pnt(0, 0, -40), gp_Dir(0, 0, -1))};
  for (const gp_Pln& side : sides) {
    faces.Append(BRepBuilderAPI_MakeFace(side, -60, 60, -60, 60).Face());
  }
  BOPAlgo_MakerVolume maker;
  maker.SetArguments(faces);
  maker.SetFuzzyValue(2.0 * gap);
  maker.Perform();
  if (maker.HasErrors()) {
    return TopoDS_Shape();
  }
  TopExp_Explorer solid(maker.Shape(), TopAbs_SOLID);
  return solid.More() ? solid.Current() : TopoDS_Shape();
}

// The volumes of the body and of three of its walls inside (1, 2 and 3 thick,
// or as said), and the walls' faces; the volume of the wall 5 thick where that
// is made too.
struct Expected {
  double body;
  double walls[3];
  int    faces;
  double wall_5 = 0.0;
};

constexpr Expected kFading{62133.3, {7354.87, 14136.2, 20365.0}, 15};

// The wall `wall` thick inside `body`, `open` taken away.
void make_wall(BRepOffsetAPI_MakeThickSolid& maker, const TopoDS_Shape& body, const NCollection_List<TopoDS_Shape>& open,
               int wall, GeomAbs_JoinType join) {
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, open, -wall, 1e-6, BRepOffset_Skin, false, false, join, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "wall %d: the thick solid raised '%s'\n", wall, failure.what());
  }
}

void check_walls(double gap, GeomAbs_JoinType join, double turn = kNoTurn, const Expected& expected = kFading,
                 const std::array<int, 3>& thick = {1, 2, 3}) {
  const TopoDS_Shape body = block(gap, turn);
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  CHECK(port::count_of(body, TopAbs_FACE) == 8);
  CHECK(std::abs(port::volume_of(body) - expected.body) <= 0.2);
  NCollection_List<TopoDS_Shape> open;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(it.Current(), box);
    double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
    box.Get(x1, y1, z1, x2, y2, z2);
    if (z2 < -39.9) {
      open.Append(it.Current());
    }
  }
  CHECK(open.Extent() == 1);
  for (std::size_t i = 0; i <= thick.size(); ++i) {
    const int    wall            = i < thick.size() ? thick[i] : 5;
    const double expected_volume = i < thick.size() ? expected.walls[i] : expected.wall_5;
    if (expected_volume == 0.0) {
      continue;
    }
    BRepOffsetAPI_MakeThickSolid maker;
    make_wall(maker, body, open, wall, join);
    CHECK(maker.IsDone());
    if (!maker.IsDone()) {
      std::fprintf(stderr, "gap %g, turn %g, wall %d, %s: not done: error %d; once more with the offset's trace:\n", gap,
                   turn, wall, join == GeomAbs_Arc ? "Rounded" : "Sharp",
                   static_cast<int>(maker.MakeOffset().Error()));
      OSD_Environment trace("MITCAD_TRACE_OFFSET_CREASE", "1");
      trace.Build();
      BRepOffsetAPI_MakeThickSolid traced;
      make_wall(traced, body, open, wall, join);
      trace.Remove();
      continue;
    }
    const TopoDS_Shape result = maker.Shape();
    const double       volume = port::volume_of(result);
    const double       widest = port::max_tolerance(result);
    std::printf("gap %g, turn %g, wall %d, %s: volume %.3f, %d faces, tolerance %.3g\n", gap, turn, wall,
                join == GeomAbs_Arc ? "Rounded" : "Sharp", volume, port::count_of(result, TopAbs_FACE), widest);
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(port::count_of(result, TopAbs_FACE) == expected.faces);
    CHECK(std::abs(volume - expected_volume) <= 0.2);
    CHECK(widest <= 0.01);
  }
}

void test_crease_fading_out_sharp() { check_walls(0.0, GeomAbs_Intersection); }

void test_crease_fading_out_rounded() { check_walls(0.0, GeomAbs_Arc); }

void test_crease_fading_out_stitched_sharp() { check_walls(0.0002, GeomAbs_Intersection); }

void test_crease_fading_out_stitched_rounded() { check_walls(0.0002, GeomAbs_Arc); }

// Port patch 7605 (mitcad#7605): 6 deep and more the falling face's offset ends
// so far before the crease does that more than one point of the section found
// along the crease lies past it, and Rounded had no wall. Expected: the volume
// Sharp gives. The crease as above, and a degree slower at the corner, that on
// faces 0.0002 apart too.
void test_crease_fading_out_in_a_thick_wall() {
  constexpr Expected   kQuick{62133.3, {35945.5, 43953.2, 55013.0}, 15};
  constexpr Expected   kSlow{62333.3, {36067.6, 44106.1, 55204.2}, 15};
  const std::array<int, 3> thick{6, 8, 12};
  check_walls(0.0, GeomAbs_Arc, kNoTurn, kQuick, thick);
  check_walls(0.0, GeomAbs_Intersection, 0.0, kSlow, thick);
  check_walls(0.0, GeomAbs_Arc, 0.0, kSlow, thick);
  check_walls(0.0002, GeomAbs_Arc, 0.0, kSlow, thick);
}

// Patch 6761's rule of a turn beside such an end. The faces are tangent there,
// so a turn beside it is another one, left out only where the offsets do not
// show it: the largest sine between the two, 1.11e-5 e^3 at e from the corner,
// times the wall within the confusion. At 0.13 it is up to 4 mm, at 0.21 it is
// not at 1 mm.
void test_turn_left_with_the_fading_end() {
  check_walls(0.0, GeomAbs_Arc, 0.13, {62338.5, {7378.40, 14182.4, 20432.9}, 15});
}

void test_turn_split_before_the_fading_end() {
  check_walls(0.0, GeomAbs_Arc, 0.21, {62341.7, {7378.89, 14183.3, 20434.2}, 15});
}

// In the last 32nd of the edge, past the last point beside the corner at which
// the turns are looked for: the sine at the corner is exactly zero, the search
// ended at that point, the edge stayed whole and no wall of 3 came.
void test_turn_past_the_last_point_looked_at() {
  check_walls(0.0, GeomAbs_Arc, 0.35, {62347.3, {7379.77, 14185.0, 20436.6}, 15});
}

// On faces 0.0002 apart the same: the tolerance of the edge does not count
// where the end has its own tangency. The wall 5 thick: the offsets have the
// section of the crease's part past the turn as a common edge already, within
// three walls of the part before it, whose section is needed all the same.
void test_turn_split_before_the_fading_end_stitched() {
  check_walls(0.0002, GeomAbs_Arc, 1.0, {62373.4, {7383.85, 14192.8, 20447.9}, 15, 31379.2});
}

// (the walk of the offsets stopped 3.6 mm short of this turn)
void test_turn_split_far_before_the_fading_end_stitched() {
  check_walls(0.0002, GeomAbs_Arc, 5.0, {62533.4, {7410.01, 14242.8, 20519.2}, 16});
}

void test_curve_on_an_offset_of_many_spans() {
  constexpr int              kSpans = 100;
  NCollection_Array2<gp_Pnt> poles(1, kSpans + 3, 1, 2);
  NCollection_Array1<double> uknots(1, kSpans + 1);
  NCollection_Array1<int>    umults(1, kSpans + 1);
  for (int i = 0; i < kSpans + 3; ++i) {
    const double z = 0.3 * ((i * i) % 3);
    poles.SetValue(i + 1, 1, gp_Pnt(i, 0.0, z));
    poles.SetValue(i + 1, 2, gp_Pnt(i, 10.0, z));
  }
  for (int i = 0; i <= kSpans; ++i) {
    uknots.SetValue(i + 1, i);
    umults.SetValue(i + 1, i == 0 || i == kSpans ? 4 : 1);
  }
  NCollection_Array1<double> vknots(1, 2);
  NCollection_Array1<int>    vmults(1, 2);
  vknots.SetValue(1, 0.0);
  vknots.SetValue(2, 1.0);
  vmults.Init(2);
  const occ::handle<Geom_OffsetSurface> offset =
    new Geom_OffsetSurface(new Geom_BSplineSurface(poles, uknots, vknots, umults, vmults, 3, 1), 1.0);
  const occ::handle<Geom2d_Line> line = new Geom2d_Line(gp_Pnt2d(0.0, 0.5), gp_Dir2d(1.0, 0.0));
  const TopoDS_Edge              edge = BRepBuilderAPI_MakeEdge(line, offset, 0.0, kSpans).Edge();
  CHECK(!edge.IsNull() && BRepLib::BuildCurve3d(edge, 1e-6));
  double                        first = 0.0, last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  CHECK(!curve.IsNull());
  if (curve.IsNull()) {
    return;
  }
  double off = 0.0;
  for (int i = 0; i <= 1000; ++i) {
    const double t = kSpans * i / 1000.0;
    off            = std::max(off, curve->Value(t).Distance(offset->Value(t, 0.5)));
  }
  std::printf("the curve along the offset of %d spans is %.3g off it\n", kSpans, off);
  CHECK(off <= 1e-5);
}

} // namespace

MITCAD_PORT_TEST("7333", test_crease_fading_out_sharp);
MITCAD_PORT_TEST("7333", test_crease_fading_out_rounded);
MITCAD_PORT_TEST("7333", test_crease_fading_out_stitched_sharp);
MITCAD_PORT_TEST("7333", test_crease_fading_out_stitched_rounded);
MITCAD_PORT_TEST("7333", test_crease_fading_out_in_a_thick_wall);
MITCAD_PORT_TEST("7333", test_curve_on_an_offset_of_many_spans);
MITCAD_PORT_TEST("7333", test_curves_keep_their_parameters);
MITCAD_PORT_TEST("7333", test_curves_keep_their_parameters_past_the_last_end);
MITCAD_PORT_TEST("6761", test_turn_left_with_the_fading_end);
MITCAD_PORT_TEST("6761", test_turn_split_before_the_fading_end);
MITCAD_PORT_TEST("6761", test_turn_past_the_last_point_looked_at);
MITCAD_PORT_TEST("6761", test_turn_split_before_the_fading_end_stitched);
MITCAD_PORT_TEST("6761", test_turn_split_far_before_the_fading_end_stitched);
