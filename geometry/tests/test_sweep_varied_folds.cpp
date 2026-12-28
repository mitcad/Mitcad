// SPDX-License-Identifier: MIT
// Sweeps with a twist, a taper or an end scale that pass through themselves
// (mitcad#7054). They are lofted through copies of the profile, and the
// kernel takes a solid that crosses itself, or is turned inside out, as
// valid: such a body was given with no error. Now one of positive volume is
// kept and says so, in the words of the refusal and with its place, as designs
// hold such bodies; one that is inside out, not valid or not built is refused.
// ("Told": either of the two, never a body without a word.)
//
// - Along a quarter arc of radius 20: a circle that grows (End Scale, Taper
//   Angle) or a bar outside the bend that turns into it (Twist Angle) past the
//   arc's center is told, with how far it reaches, the radius and a place. A
//   circle that grows a little past it is kept, and so is a disc on the
//   bend's inner side that grows far past it, which the kernel turns the
//   right way out. (One it leaves inside out is refused: "growing profile" of
//   test_sweep_profile_on_bend_axis.cpp.)
//   A circle that grows and stays clear of the center builds as before, its
//   volume its area along the path (its center is on it).
// - Between the copies: a loop whose tightest place lies between two copies,
//   for circles wider and narrower than its radius there; and a profile that
//   leans to the path, which folds before it reaches the center.
// - Along one curve that crosses itself, a turning and growing square: one
//   sound solid from pieces, which it says, holding less than the area along
//   the path by what the two branches share. Lifted clear of itself: as
//   before. The same loop with a taper that closes the profile's slot.
// - A circle wider than the arc's radius narrowed to a point at the arc's end,
//   turned on the way or not: told in the same words.
// - A loft along the arc from a circle of 5 to one of 25: kept, with the note
//   and its place; to one of 15 it builds without a note. A loft along a line
//   and a blend, its circles wider than the bend at the blend's end: told in
//   the same words, kept or refused; with circles narrower than the bends it
//   builds without a note, as wide as they are all along though they start at
//   different places round the path (mitcad#7407).
// - A wide square turned round a sharp corner: told in words with a place;
//   a narrow one builds as before.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <functional>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>

#include "../src/spine.hpp"
#include "../src/varied_folds.hpp"
#include "check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 20.0; // the arc's
constexpr const char* kBend = " towards the center of a bend of the path with radius 20\xC2\xA0mm";
constexpr const char* kCrosses = "the sweep passes through itself along its path and could not be built in pieces there";

// A quarter arc about the origin from (20, 0, 0) on, counter-clockwise.
Path quarter() {
  ModelCurve arc;
  arc.kind = ModelCurveKind::Conic;
  arc.center = gp_Pnt(0, 0, 0);
  arc.normal = gp_Dir(0, 0, 1);
  arc.x_axis = gp_Dir(1, 0, 0);
  arc.major = arc.minor = kRadius;
  arc.first = 0.0;
  arc.last = kPi / 2.0;
  return {{"c1", arc}};
}

// A profile of one outline: a circle about the path, a rectangle from (x, y).
Region named(Region region) {
  region.name = "r1";
  int next = 1;
  for (Segment& segment : region.loops.front().segments) {
    segment.name = "c" + std::to_string(next++);
  }
  return region;
}

Region disc(double radius) { return named(circle_region(0, 0, radius)); }

Region bar(double x, double y, double width, double height) { return named(rectangle_region(x, y, width, height)); }

ModelCurve leg(const gp_Pnt& a, const gp_Pnt& b) {
  ModelCurve line;
  line.kind = ModelCurveKind::Line;
  line.start = a;
  line.end = b;
  return line;
}

// One curve that runs up, round a loop and back down across itself, `size`
// times as large as one with a loop of radius 6 at its top; `lift`: how far it
// climbs across its plane from end to end. It starts along +X (a taper that
// closes a slot is bent along a path within the reach of the straight one's
// box, which is close along an axis).
Path loop(double size, double lift) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = 3;
  curve.poles = {gp_Pnt(0, 0, 0), gp_Pnt(120 * size, 100 * size, lift / 3), gp_Pnt(-40 * size, 100 * size, 2 * lift / 3),
                 gp_Pnt(80 * size, 0, lift)};
  for (gp_Pnt& pole : curve.poles) {
    pole.Rotate(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), -std::atan2(100.0, 120.0));
  }
  curve.knots = {0, 0, 0, 0, 1, 1, 1, 1};
  return {{"c1", curve}};
}

// The profile's frame at the start of the path, square to it; x outwards of
// the quarter arc.
Frame start_of(const Path& path) {
  const detail::Spine spine(detail::path_wire(path));
  const gp_Dir t = spine.tangent(0.0);
  Frame frame;
  frame.origin = spine.point(0.0);
  frame.x_axis = t.Crossed(gp_Dir(0, 0, 1));
  frame.y_axis = t.Crossed(frame.x_axis);
  return frame;
}

SweepSpec along(const Path& path, const Region& region) {
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame = start_of(path);
  spec.regions = {region};
  spec.path = path;
  spec.extent1 = 1.0;
  spec.extent2 = 1.0;
  spec.orientation = SweepOrientation::Perpendicular;
  return spec;
}

double length_of(const Path& path) { return detail::Spine(detail::path_wire(path)).length(); }

// As every reported volume (OCCT's fixed rule is a third off on the long
// slanted sides of a taper round a loop).
double held(const Shape& shape) { return volume(shape); }

bool one_valid_solid(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  return solids == 1 && BRepCheck_Analyzer(shape.occt()).IsValid();
}

bool says_pieces(const Shape& shape) {
  for (const std::string& info : shape.infos()) {
    if (info.find("built in pieces") != std::string::npos) {
      return true;
    }
  }
  return false;
}

// Whether the shape has a note with the words, with a point as its place.
bool notes_fold(const Shape& shape, const std::string& words) {
  for (std::size_t k = 0; k < shape.notes().size(); ++k) {
    std::printf("  note: %s\n", shape.notes()[k].c_str());
    if (shape.notes()[k].find(words) != std::string::npos) {
      return shape.note_places().at(k).size() == 1 &&
             shape.note_places()[k].front().kind == Shape::NotePlace::Kind::Point;
    }
  }
  return false;
}

// Refused with the words and a point as its place.
void check_refused(const char* what, const std::function<ShapePtr()>& build, const std::string& words) {
  try {
    const ShapePtr built = build();
    std::printf("%s: built, %.6f mm3\n", what, held(*built));
    CHECK(false);
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    std::printf("%s: %s\n", what, text.c_str());
    CHECK(text.find(words) != std::string::npos);
    CHECK(text.find("\"places\":[{\"kind\":\"point\"") != std::string::npos);
  }
}

// Kept as one valid solid of positive volume, its fold noted in the words.
void check_kept(const char* what, const Shape& built, const std::string& words) {
  std::printf("%s: kept, %.6f mm3\n", what, held(built));
  CHECK(one_valid_solid(built));
  CHECK(held(built) > 0.0);
  CHECK(notes_fold(built, words));
}

// Kept so, or refused in the words with a point as its place.
void check_told(const char* what, const std::function<ShapePtr()>& build, const std::string& words) {
  ShapePtr built;
  try {
    built = build();
  } catch (const std::runtime_error&) {
    check_refused(what, build, words);
    return;
  }
  check_kept(what, *built, words);
}

void check_told(const char* what, const SweepSpec& spec, const std::string& words) {
  check_told(what, [&] { return sweep(spec); }, words);
}

// Built in one piece, of the volume.
void check_as_before(const char* what, const SweepSpec& spec, double volume) {
  const ShapePtr built = sweep(spec);
  std::printf("%s: %.6f mm3, expected %.6f, %d faces\n", what, held(*built), volume, built->face_count());
  CHECK(one_valid_solid(*built));
  CHECK(!says_pieces(*built));
  CHECK_NEAR_TOL(held(*built), volume, 1e-3);
}

// Built in pieces: less than the area along the path by what the two
// branches share, between `least` and `most`.
void check_in_pieces(const char* what, const SweepSpec& spec, double area_along, double least, double most) {
  const ShapePtr built = sweep(spec);
  const double shared = area_along - held(*built);
  std::printf("%s: %.6f mm3, %.6f mm3 less than along the path, %d faces\n", what, held(*built), shared,
              built->face_count());
  CHECK(one_valid_solid(*built));
  CHECK(says_pieces(*built));
  CHECK(shared > least && shared < most);
}

void test_past_the_center() {
  SweepSpec grown = along(quarter(), disc(5));
  grown.scale = 5.0;
  check_told("circle grown to 25 round an arc of 20", grown, std::string("the profile reaches 25\xC2\xA0mm") + kBend);
  SweepSpec tapered = along(quarter(), disc(5));
  tapered.taper = kPi / 6.0;
  // 5 + 10 pi tan 30.
  check_told("circle tapered past the center", tapered, std::string("the profile reaches 23.14\xC2\xA0mm") + kBend);
  // A bar 1 to 30 outside the bend, turned right round into it (its corner
  // reaches a little over 30 just before that).
  SweepSpec turned = along(quarter(), bar(1, -1, 29, 2));
  turned.twist = kPi;
  check_told("bar turned into the bend", turned, kBend);
}

// Valid solids of positive volume, kept with a note.
void test_kept_with_a_note() {
  // A sliver at the arc's end past its center.
  SweepSpec sliver = along(quarter(), disc(5));
  sliver.scale = 4.2;
  const ShapePtr built = sweep(sliver);
  check_kept("circle grown to 21 round an arc of 20", *built,
             std::string("the sweep passes through itself: the profile reaches 21\xC2\xA0mm") + kBend);
  // What the copies sweep over, counted as it runs: on along the path up to the
  // center, back past it. For an area A at the distance c inwards of the path,
  // grown from 1 to 5, A L (31/3 - 39 c/20) in all: below 0 from c = 5.3 on.
  // The kernel turns such a solid the right way out, and it holds as much.
  SweepSpec turned = along(quarter(), named(circle_region(-10, 0, 5)));
  turned.scale = 5.0;
  const ShapePtr far_past = sweep(turned);
  check_kept("disc inwards of the path grown to 5 times round an arc of 20", *far_past,
             std::string("the sweep passes through itself: the profile reaches 75\xC2\xA0mm") + kBend);
  const double counted = kPi * 25 * length_of(quarter()) * (31.0 / 3 - 39.0 * 10 / 20);
  CHECK_NEAR_TOL(held(*far_past), -counted, 1e-3);
}

void test_clear_of_the_center() {
  // Areas along the path: pi 16 (1 + s)^2 for s from 0 to 1.
  SweepSpec grown = along(quarter(), disc(4));
  grown.scale = 2.0;
  check_as_before("circle grown to 8 round an arc of 20", grown, kPi * 16 * 7 / 3 * length_of(quarter()));
  // The same up to 1 mm short of the center.
  grown.scale = 19.0 / 4;
  check_as_before("circle grown to 19 round an arc of 20", grown,
                  kPi * 16 * (1 + grown.scale + grown.scale * grown.scale) / 3 * length_of(quarter()));
}

// The copies of an outline of the path at the shares of its length, all alike:
// `edge` moved from the frame of the first to the others'.
detail::ProfileCopies copies_along(const detail::Spine& spine, const std::vector<double>& shares,
                                   const gp_Dir& normal, const TopoDS_Edge& outline) {
  detail::ProfileCopies copies;
  copies.spine = &spine;
  for (const double share : shares) {
    copies.stations.push_back(share * spine.length());
  }
  const gp_Dir x = spine.tangent(0.0).Crossed(gp_Dir(0, 0, 1));
  copies.frames = detail::follow_frames(spine, 0.0, x, copies.stations);
  copies.angles.assign(shares.size(), 0.0);
  copies.normal = normal;
  for (const gp_Ax3& frame : copies.frames) {
    gp_Trsf move;
    move.SetDisplacement(copies.frames.front(), frame);
    copies.edges.push_back({TopoDS::Edge(BRepBuilderAPI_Transform(outline, move, true).Shape())});
  }
  return copies;
}

void test_between_the_copies() {
  const detail::Spine spine(detail::path_wire(loop(1.0, 0.0)));
  const gp_Dir t = spine.tangent(0.0);
  // The loop bends with radius 6 in its middle, none of the copies' place.
  for (const auto& [radius, folds] : {std::pair{7.0, true}, std::pair{5.0, false}}) {
    const TopoDS_Edge outline = BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(spine.point(0.0), t), radius)).Edge();
    const std::optional<detail::BendFold> fold =
        detail::fold_in_bend(copies_along(spine, {0.0, 0.3, 0.7, 1.0}, t, outline));
    CHECK(fold.has_value() == folds);
    if (fold) {
      CHECK(fold->bend.has_value());
      if (fold->bend) {
        std::printf("loop: reach %.9f of radius %.9f\n", fold->bend->reach, fold->bend->radius);
        CHECK(std::abs(fold->bend->reach - radius) < 1e-6);
        CHECK(std::abs(fold->bend->radius - 6.0) < 1e-3);
      }
    }
  }
}

void test_leaning_profile() {
  // An ellipse in a plane leaning 45 degrees along the arc: its point x
  // towards the center lies x ahead along the path too, and the copies run
  // backwards from x = half the radius on.
  const detail::Spine spine(detail::path_wire(quarter()));
  const gp_Dir normal(1, 1, 0);
  for (const auto& [reach, folds] : {std::pair{0.6 * kRadius, true}, std::pair{0.4 * kRadius, false}}) {
    const gp_Elips ellipse(gp_Ax2(spine.point(0.0), normal, gp_Dir(-1, 1, 0)), reach * std::sqrt(2.0), 1.0);
    const std::optional<detail::BendFold> fold = detail::fold_in_bend(
        copies_along(spine, {0.0, 0.25, 0.5, 0.75, 1.0}, normal, BRepBuilderAPI_MakeEdge(ellipse).Edge()));
    CHECK(fold.has_value() == folds);
    // (It does not reach the center, and must not say so.)
    CHECK(!fold || !fold->bend.has_value());
  }
}

void test_path_across_itself() {
  // A square of side 4 turned once round and grown to 6.
  const auto spec_along = [](const Path& path) {
    SweepSpec spec = along(path, bar(-2, -2, 4, 4));
    spec.twist = 2.0 * kPi;
    spec.scale = 1.5;
    return spec;
  };
  const auto area_along = [](const Path& path) { return 16 * (1 + 1.5 + 2.25) / 3 * length_of(path); };
  const Path crossing = loop(1.0, 0.0);
  check_in_pieces("square along a path across itself", spec_along(crossing), area_along(crossing), 50, 300);
  const ShapePtr built = sweep(spec_along(crossing));
  CHECK(built->find_faces("F5:start(r1)").size() == 1 && built->find_faces("F5:end(r1)").size() == 1);
  // The branches 39 mm apart where they cross.
  const Path lifted = loop(1.0, 60.0);
  check_as_before("square along a path clear of itself", spec_along(lifted), area_along(lifted));
}

// A square of side 3 with a slot 0.4 wide and 1 deep in one side.
Region slotted() {
  Region region;
  region.name = "r1";
  region.loops.emplace_back();
  const std::vector<std::pair<double, double>> points{{-1.5, -1.5}, {1.5, -1.5}, {1.5, 1.5}, {0.2, 1.5},
                                                      {0.2, 0.5},   {-0.2, 0.5}, {-0.2, 1.5}, {-1.5, 1.5}};
  for (std::size_t i = 0; i < points.size(); ++i) {
    const auto& [x, y] = points[i];
    const auto& [to_x, to_y] = points[(i + 1) % points.size()];
    Segment side;
    side.name = "c" + std::to_string(i + 1);
    side.kind = SegmentKind::Line;
    side.start = gp_Pnt2d(x, y);
    side.end = gp_Pnt2d(to_x, to_y);
    region.loops.front().segments.push_back(side);
  }
  return region;
}

void test_closing_slot_across_itself() {
  // The slot closes about 57 mm along a path of some 600; the square grows on
  // from 3 to about 7.
  const Path path = loop(3.0, 0.0);
  SweepSpec spec = along(path, slotted());
  spec.taper = 0.2 * kPi / 180.0;
  const double t = std::tan(spec.taper);
  const double length = length_of(path);
  const double side = 3 + 2 * length * t;
  // The square's area along the path less the slot's.
  const double area_along = (side * side * side - 27) / (6 * t) - 0.2 / t * 0.2;
  check_in_pieces("slotted square along a path across itself", spec, area_along, 50, 300);
}

void test_narrowed_to_a_point() {
  for (const double twist : {0.0, kPi / 2.0}) {
    SweepSpec spec = along(quarter(), disc(25));
    spec.end_tip = gp_Pnt(0, kRadius, 0);
    spec.twist = twist;
    check_told("circle of 25 narrowed to a point round an arc of 20", spec,
                  std::string("the profile reaches 25\xC2\xA0mm") + kBend);
  }
}

void test_loft_along_the_arc() {
  for (const double radius : {25.0, 15.0}) {
    LoftSpec spec;
    spec.feature = "F5";
    LoftSection first;
    first.frame = start_of(quarter());
    first.region = disc(5);
    LoftSection last;
    last.frame.origin = gp_Pnt(0, kRadius, 0);
    last.frame.x_axis = gp_Dir(0, 1, 0);
    last.frame.y_axis = gp_Dir(0, 0, -1);
    last.region = disc(radius);
    spec.sections = {first, last};
    spec.centerline = quarter();
    const ShapePtr built = loft(spec);
    if (radius > kRadius) {
      check_kept("loft to a circle of 25 round an arc of 20", *built,
                 std::string("the loft passes through itself: a section reaches 25\xC2\xA0mm") + kBend);
    } else {
      CHECK(one_valid_solid(*built));
      CHECK(held(*built) > 0.0);
      CHECK(built->notes().empty());
    }
  }
}

// Along a line and a blend, from a circle of `radius` to one alike.
LoftSpec blended(double radius) {
  // The blend bends with a radius of 17.93 at the end circle, with 23.96 where
  // it leaves the line, and nowhere with less than 17.81.
  ModelCurve blend;
  blend.kind = ModelCurveKind::BSpline;
  blend.degree = 3;
  blend.poles = {gp_Pnt(0, -5, 0), gp_Pnt(0, -24.8, 0), gp_Pnt(-21, -50, 12.7), gp_Pnt(-21, -50, 32.5)};
  blend.knots = {0, 0, 0, 0, 1, 1, 1, 1};
  LoftSpec spec;
  spec.feature = "F5";
  LoftSection top;
  top.frame.origin = gp_Pnt(-21, -50, 32.5);
  top.frame.x_axis = gp_Dir(1, 0, 0);
  top.frame.y_axis = gp_Dir(0, 1, 0);
  top.region = disc(radius);
  LoftSection wall;
  wall.frame.origin = gp_Pnt(0, 0, 0);
  wall.frame.x_axis = gp_Dir(1, 0, 0);
  wall.frame.y_axis = gp_Dir(0, 0, 1);
  wall.region = disc(radius);
  spec.sections = {top, wall};
  spec.centerline = {{"c1", leg(gp_Pnt(0, 0, 0), gp_Pnt(0, -5, 0))}, {"c2", blend}};
  return spec;
}

void test_loft_wider_than_its_bend() {
  check_told("loft of circles of 21 along a line and a blend", [] { return loft(blended(21.0)); },
             "a section reaches 21\xC2\xA0mm towards the center of a bend of the path with radius 17.93\xC2\xA0mm");
}

void test_loft_narrower_than_its_bends() {
  const ShapePtr built = loft(blended(10.0));
  const double swept = 100.0 * kPi * length_of(blended(10.0).centerline);
  std::printf("loft of circles of 10 along a line and a blend: %.6f mm3, expected %.6f\n", held(*built), swept);
  CHECK(one_valid_solid(*built));
  CHECK_NEAR_TOL(held(*built), swept, 1e-4);
  CHECK(built->notes().empty());
}

void test_corner() {
  // Two legs of 30 meeting square, the profile turned a quarter round: its
  // copies are 3.3 mm apart, a square of 20 at one corner of the path in the
  // next one's way.
  const Path path{{"c1", leg(gp_Pnt(0, 0, 0), gp_Pnt(30, 0, 0))}, {"c2", leg(gp_Pnt(30, 0, 0), gp_Pnt(30, 30, 0))}};
  SweepSpec wide = along(path, bar(-10, -10, 20, 20));
  wide.twist = kPi / 2.0;
  check_told("wide square turned round a corner", wide, kCrosses);
  SweepSpec narrow = along(path, bar(-1, -1, 2, 2));
  narrow.twist = kPi / 2.0;
  const ShapePtr built = sweep(narrow);
  CHECK(one_valid_solid(*built) && !says_pieces(*built));
  CHECK(held(*built) > 0.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sweep_varied_folds) {
  test::guarded("past the center", test::test_past_the_center);
  test::guarded("kept with a note", test::test_kept_with_a_note);
  test::guarded("clear of the center", test::test_clear_of_the_center);
  test::guarded("between the copies", test::test_between_the_copies);
  test::guarded("leaning profile", test::test_leaning_profile);
  test::guarded("path across itself", test::test_path_across_itself);
  test::guarded("closing slot across itself", test::test_closing_slot_across_itself);
  test::guarded("narrowed to a point", test::test_narrowed_to_a_point);
  test::guarded("loft along the arc", test::test_loft_along_the_arc);
  test::guarded("loft wider than its bend", test::test_loft_wider_than_its_bend);
  test::guarded("loft narrower than its bends", test::test_loft_narrower_than_its_bends);
  test::guarded("corner", test::test_corner);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("sweep varied folds: all checks passed\n");
  return 0;
}
