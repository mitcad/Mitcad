// SPDX-License-Identifier: MIT
// A twisted sweep along a smooth path in no plane whose curves bend
// differently where they meet (mitcad#5468, a reported design rebuilt): a
// drop (a circle of radius 35 between two tangent lines to a tip 70 mm
// from its centre) at the start of a line 200 mm long, then an arc of
// radius 250 turning 88 degrees up, an arc of radius 100 turning a
// quarter towards +X in another plane and a line 130 mm long, each
// tangent to the one before, swept with a twist of 90 degrees. The copies
// of the profile were lofted through the whole path at once, and the loft
// overshot between the copies on either side of each place where a line
// meets an arc (the copies' points change their spacing there at once): a
// dent and a crease near the end, where the radius-100 arc meets the last
// line. Each run between such places is now lofted on its own.
//
// The sections square to the path at a quarter, half, three quarters,
// 0.875 (past the last arc) and 0.95 of its length, and the end cap, are
// the drop carried along the path without twisting about it (along each
// arc turned about the arc's axis) and turned by the twist times the
// fraction, within 0.01 mm both ways. The same path with a narrowing
// taper of 1 degree (the drop offset: the same drop sized about its
// centre) and with an end scale of 0.5, likewise. Each wall of the drop is
// one face per run (`#k` pieces of its name), the body one valid solid.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepTools.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Builder.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kFirstLine = 200.0;
constexpr double kBigRadius = 250.0;
constexpr double kBigTurn = 88.0 * kPi / 180.0;
constexpr double kSmallRadius = 100.0;
constexpr double kSmallTurn = kPi / 2.0;
constexpr double kLastLine = 130.0;
constexpr double kDrop = 35.0;      // the drop's circle's radius
constexpr double kTip = 70.0;       // its tip from the centre
constexpr double kTolerance = 0.01; // mm
const double kPathLength = kFirstLine + kBigRadius * kBigTurn + kSmallRadius * kSmallTurn + kLastLine;

const gp_Dir kX(1.0, 0.0, 0.0);
const gp_Dir kY(0.0, 1.0, 0.0);
const gp_Dir kZ(0.0, 0.0, 1.0);

// The path's places: the line along +Y from the origin; the big arc about
// +X (centre (0, 200, 250)) up towards +Z; the small arc about `small_axis`
// (the tangent there x +X) towards +X; the last line along +X.
const gp_Pnt kBigCentre(0.0, kFirstLine, kBigRadius);
const gp_Dir kAfterBig(0.0, std::cos(kBigTurn), std::sin(kBigTurn));
const gp_Pnt kBigEnd(0.0, kFirstLine + kBigRadius * std::sin(kBigTurn), kBigRadius - kBigRadius * std::cos(kBigTurn));
const gp_Dir kSmallAxis(0.0, std::sin(kBigTurn), -std::cos(kBigTurn));
const gp_Pnt kSmallCentre = kBigEnd.Translated(gp_Vec(kX) * kSmallRadius);
const gp_Pnt kSmallEnd = kSmallCentre.Translated(gp_Vec(kAfterBig) * kSmallRadius);

ModelCurve line3(const gp_Pnt& a, const gp_Pnt& b) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Line;
  curve.start = a;
  curve.end = b;
  return curve;
}

ModelCurve arc3(const gp_Pnt& center, const gp_Dir& normal, const gp_Dir& x, double radius, double turn) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Conic;
  curve.center = center;
  curve.normal = normal;
  curve.x_axis = x;
  curve.major = radius;
  curve.minor = radius;
  curve.first = 0.0;
  curve.last = turn;
  return curve;
}

Path bent_path() {
  return {{"c1", line3(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(0.0, kFirstLine, 0.0))},
          {"c9", arc3(kBigCentre, kX, gp_Dir(0.0, 0.0, -1.0), kBigRadius, kBigTurn)},
          {"c12", arc3(kSmallCentre, kSmallAxis, gp_Dir(-1.0, 0.0, 0.0), kSmallRadius, kSmallTurn)},
          {"c14", line3(kSmallEnd, kSmallEnd.Translated(gp_Vec(kX) * kLastLine))}};
}

// The profile's plane at the path's start, square to it: sketch x along
// -X, y along +Z (its normal +Y, along the path).
Frame start_frame() {
  Frame frame;
  frame.origin = gp_Pnt(0.0, 0.0, 0.0);
  frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  frame.y_axis = kZ;
  return frame;
}

// The tangent points of the drop's lines on its circle, in the sketch.
const double kSide = kDrop * std::sin(kPi / 3.0); // 30.31
const double kHeight = kDrop * std::cos(kPi / 3.0); // 17.5

// The drop: the circle's arc below the tangent points (c2, 240 degrees),
// the line up to the tip (c4) and back down (c7).
Region drop_region() {
  Segment arc;
  arc.name = "c2";
  arc.kind = SegmentKind::Arc;
  arc.center = gp_Pnt2d(0.0, 0.0);
  arc.radius = kDrop;
  arc.start_angle = 5.0 * kPi / 6.0;
  arc.end_angle = 13.0 * kPi / 6.0;
  Segment up;
  up.name = "c4";
  up.kind = SegmentKind::Line;
  up.start = gp_Pnt2d(kSide, kHeight);
  up.end = gp_Pnt2d(0.0, kTip);
  Segment down;
  down.name = "c7";
  down.kind = SegmentKind::Line;
  down.start = gp_Pnt2d(0.0, kTip);
  down.end = gp_Pnt2d(-kSide, kHeight);
  Region region;
  region.name = "r1";
  region.loops.push_back(Loop{{arc, up, down}});
  return region;
}

// The drop as a wire in 3D where the profile lies (sketch (u, v) at
// (-u, 0, v)).
TopoDS_Wire drop_wire() {
  const gp_Pnt right(-kSide, 0.0, kHeight);
  const gp_Pnt left(kSide, 0.0, kHeight);
  const gp_Pnt tip(0.0, 0.0, kTip);
  const gp_Pnt bottom(0.0, 0.0, -kDrop);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(left, bottom, right).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(right, tip).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(tip, left).Edge());
  return wire.Wire();
}

SweepSpec drop_sweep() {
  SweepSpec spec;
  spec.feature = "F4";
  spec.frame = start_frame();
  spec.regions = {drop_region()};
  spec.path = bent_path();
  spec.extent1 = 1.0;
  spec.extent2 = 1.0;
  spec.orientation = SweepOrientation::Perpendicular;
  return spec;
}

// A place on the path `s` along it: its point, its tangent and the drop's
// tip's direction carried along without twisting about the path (along
// a line unchanged, along an arc turned about the arc's axis).
struct PathPlace {
  gp_Pnt point;
  gp_Dir tangent;
  gp_Dir up;
};

PathPlace place_at(double s) {
  if (s <= kFirstLine) {
    return {gp_Pnt(0.0, s, 0.0), kY, kZ};
  }
  s -= kFirstLine;
  const gp_Pnt big_start(0.0, kFirstLine, 0.0);
  const double big_length = kBigRadius * kBigTurn;
  if (s <= big_length) {
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(kBigCentre, kX), s / kBigRadius);
    return {big_start.Transformed(turn), kY.Transformed(turn), kZ.Transformed(turn)};
  }
  s -= big_length;
  gp_Trsf big;
  big.SetRotation(gp_Ax1(kBigCentre, kX), kBigTurn);
  const gp_Dir up = kZ.Transformed(big);
  const double small_length = kSmallRadius * kSmallTurn;
  gp_Trsf small;
  small.SetRotation(gp_Ax1(kSmallCentre, kSmallAxis), std::min(s, small_length) / kSmallRadius);
  if (s <= small_length) {
    return {kBigEnd.Transformed(small), kAfterBig.Transformed(small), up.Transformed(small)};
  }
  s -= small_length;
  return {kSmallEnd.Translated(gp_Vec(kX) * s), kX, up.Transformed(small)};
}

// The drop as it should be `s` along the path: carried there, turned by
// `twist` times the fraction run about the path and sized by `size` about
// the path's point.
TopoDS_Wire expected_drop(double s, double twist, double size) {
  const PathPlace at = place_at(s);
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(at.point, at.tangent), twist * s / kPathLength);
  gp_Trsf move;
  move.SetDisplacement(gp_Ax3(gp_Pnt(0.0, 0.0, 0.0), kY, kZ), gp_Ax3(at.point, at.tangent, at.up.Transformed(turn)));
  gp_Trsf grow;
  grow.SetScale(at.point, size);
  return TopoDS::Wire(BRepBuilderAPI_Transform(drop_wire(), grow.Multiplied(move), true).Shape());
}

double gap_to(const gp_Pnt& point, const TopoDS_Shape& shape) {
  BRepExtrema_DistShapeShape measure(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return measure.IsDone() && measure.NbSolution() > 0 ? measure.Value() : std::numeric_limits<double>::infinity();
}

// The largest distance from points along the edges of `from` to `to`.
double farthest(const TopoDS_Shape& from, const TopoDS_Shape& to) {
  constexpr int kSamples = 24;
  double largest = 0.0;
  for (TopExp_Explorer e(from, TopAbs_EDGE); e.More(); e.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
    for (int k = 0; k <= kSamples; ++k) {
      const double u = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / kSamples;
      largest = std::max(largest, gap_to(curve.Value(u), to));
    }
  }
  return largest;
}

// The edges of the body's section by the plane square to the path at the
// place, near the path's point there (within twice the drop's reach).
TopoDS_Compound section_near(const Shape& body, const PathPlace& at, double size) {
  BRep_Builder builder;
  TopoDS_Compound near_edges;
  builder.MakeCompound(near_edges);
  BRepAlgoAPI_Section section(body.occt(), gp_Pln(at.point, at.tangent), false);
  section.ComputePCurveOn1(false);
  section.Approximation(true);
  section.Build();
  if (!section.IsDone()) {
    return near_edges;
  }
  for (TopExp_Explorer e(section.Shape(), TopAbs_EDGE); e.More(); e.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
    const gp_Pnt middle = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
    if (middle.Distance(at.point) <= 2.0 * kTip * size) {
      builder.Add(near_edges, e.Current());
    }
  }
  return near_edges;
}

bool one_valid_solid(const Shape& body) {
  int solids = 0;
  for (TopExp_Explorer s(body.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  return solids == 1 && BRepCheck_Analyzer(body.occt()).IsValid();
}

// The sections at the fractions and the end cap against the drop carried,
// turned and sized as `size` says for a place along the path.
template <class Size>
void check_sections(const char* what, const Shape& body, double twist, Size size) {
  CHECK(one_valid_solid(body));
  for (const double fraction : {0.25, 0.5, 0.75, 0.875, 0.95}) {
    const double s = fraction * kPathLength;
    const TopoDS_Wire expected = expected_drop(s, twist, size(s));
    const TopoDS_Compound found = section_near(body, place_at(s), size(s));
    const double out = farthest(expected, found);
    const double in = farthest(found, expected);
    std::printf("%s at %.3f: the drop to the section %.6f mm, the section to the drop %.6f mm\n", what, fraction,
                out, in);
    CHECK(out <= kTolerance && in <= kTolerance);
  }
  // The end cap: the drop turned by the whole twist.
  const std::vector<int> end = body.find_faces("F4:end(r1)");
  CHECK(end.size() == 1);
  if (end.size() == 1) {
    const TopoDS_Wire cap = BRepTools::OuterWire(TopoDS::Face(body.face(end.front())));
    const TopoDS_Wire expected = expected_drop(kPathLength, twist, size(kPathLength));
    const double out = farthest(expected, cap);
    const double in = farthest(cap, expected);
    std::printf("%s end cap: the drop to the cap %.6f mm, the cap to the drop %.6f mm\n", what, out, in);
    CHECK(out <= kTolerance && in <= kTolerance);
  }
  CHECK(body.find_faces("F4:start(r1)").size() == 1);
  // One wall of each of the drop's curves per run: the lines and the two
  // arcs of the path.
  for (const char* wall : {"F4:side(c2)", "F4:side(c4)", "F4:side(c7)"}) {
    CHECK(body.find_faces(wall).size() == 4);
  }
}

void test_twist() {
  SweepSpec spec = drop_sweep();
  spec.twist = kPi / 2.0;
  const ShapePtr body = sweep(spec);
  check_sections("twist", *body, spec.twist, [](double) { return 1.0; });
}

void test_taper() {
  SweepSpec spec = drop_sweep();
  spec.taper = -kPi / 180.0;
  const double slope = std::tan(spec.taper);
  const ShapePtr body = sweep(spec);
  // The drop offset by s tan(taper): its circle's radius 35 + that, its
  // tip twice that from the centre, the drop sized about its centre.
  check_sections("taper", *body, 0.0, [slope](double s) { return (kDrop + s * slope) / kDrop; });
}

void test_end_scale() {
  SweepSpec spec = drop_sweep();
  spec.scale = 0.5;
  const ShapePtr body = sweep(spec);
  check_sections("end scale", *body, 0.0, [](double s) { return 1.0 - 0.5 * s / kPathLength; });
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sweep_twist_bends) {
  test::guarded("twist", test::test_twist);
  test::guarded("taper", test::test_taper);
  test::guarded("end scale", test::test_end_scale);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("sweep twist bends: all checks passed\n");
  return 0;
}
