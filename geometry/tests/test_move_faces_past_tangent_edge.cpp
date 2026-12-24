// SPDX-License-Identifier: MIT
// Move Face and Offset Face of a block's end past the tangent edge where the
// curved face the block stands on runs into a flat face (mitcad#5838,
// GitHub mitcad/Mitcad#1832).
//
// The wall and base (as mitcad#2742's rib on a curved wall): on the XY
// plane a flat base x 2..8, y 0..0.5, and a quarter ring about (2, 2.5)
// between the radii 2 and 2.5 from the base up to y = 2.5, extruded
// z 0..12. The ring's inner arc meets the base's top tangentially along the
// line x = 2, y = 0.5.
//
// The block stands on the inner arc: z 5..7, its foot on the arc from
// x = 0.9 to its end, its top at y = 2, its end at x = 1.6 (square to x) or
// slanted (from x = 1.6 on the arc to x = 1.5 at the top, so that a move
// along x is not along the end's normal).
//
// The end moved or offset 0.3 stays over the arc: the block's foot follows
// the arc as before. Moved or offset 1.4 it passes x = 2, over the base's
// top: the block's foot must meet the base's top there. The faces' rebuild
// and the ways that change the topology continue the arc's surface along
// it, which lifts the foot off the base's top (a gap under the block past
// x = 2); such a body is never returned (before mitcad#5838 it was). The
// block is trimmed by the body instead (mitcad#5843): its sides continued
// down until they meet the arc and the base's top, so that it follows the
// arc to x = 2 and stands on the base past it.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <exception>
#include <functional>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/carried_past.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/move_faces.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kCentreX = 2.0; // the ring's centre
constexpr double kCentreY = 2.5;
constexpr double kInner = 2.0;   // the ring's radii
constexpr double kOuter = 2.5;
constexpr double kBaseTop = 0.5;
constexpr double kWallLength = 12.0;
constexpr double kBlockLeft = 0.9; // the block's other side, x
constexpr double kBlockEnd = 1.6;  // the block's end on the arc, x
constexpr double kSlantTop = 1.5;  // the slanted end's top, x
constexpr double kBlockTop = 2.0;  // y
constexpr double kBlockLow = 5.0;  // the block's sides, z
constexpr double kBlockHigh = 7.0;
constexpr double kMiddle = 6.0;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

int solids_in(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  return solids;
}

bool inside(const Shape& shape, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), gp_Pnt(x, y, z), 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

int named_faces(const Shape& shape, const std::string& name) {
  int count = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& held : shape.face_names(f)) {
      if (held == name) {
        ++count;
        break;
      }
    }
  }
  return count;
}

// The y of the ring's inner arc at x (its lower half).
double arc_y(double x) {
  const double d = x - kCentreX;
  return kCentreY - std::sqrt(kInner * kInner - d * d);
}

// The angle on the ring of the inner arc's point at x.
double arc_angle(double x) {
  return std::atan2(arc_y(x) - kCentreY, x - kCentreX) + 2.0 * kPi;
}

// The keys of a loop of n segments c<first>..c<first + n - 1>, each between
// the one before and the one after.
std::string loop_segment(int first, int n, int i) {
  const auto curve = [first, n](int k) { return "c" + std::to_string(first + (k + n) % n); };
  return curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
}

Segment loop_line(int first, int n, int i, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = loop_segment(first, n, i);
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

// An arc about the ring's centre, counter-clockwise from `from` to `to`.
Segment loop_arc(int first, int n, int i, double radius, double from, double to) {
  Segment s;
  s.name = loop_segment(first, n, i);
  s.kind = SegmentKind::Arc;
  s.center = gp_Pnt2d(kCentreX, kCentreY);
  s.radius = radius;
  s.start_angle = from;
  s.end_angle = to;
  s.start = gp_Pnt2d(kCentreX + radius * std::cos(from), kCentreY + radius * std::sin(from));
  s.end = gp_Pnt2d(kCentreX + radius * std::cos(to), kCentreY + radius * std::sin(to));
  return s;
}

Region loop_region(std::vector<Segment> segments) {
  Region region;
  region.name = "r{";
  for (std::size_t i = 0; i < segments.size(); ++i) {
    region.name += (i == 0 ? "" : ",") + segments[i].name;
  }
  region.name += "}";
  Loop loop;
  loop.segments = std::move(segments);
  region.loops.push_back(loop);
  return region;
}

ShapePtr prism_z(const std::string& feature, Region region, double start, double end) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = {std::move(region)};
  spec.start = start;
  spec.end = end;
  return extrude(spec);
}

struct Cradle {
  ShapePtr body;
  std::string end; // the block's end
  std::string arc; // the wall's inner arc, the face around the end
  std::string tangent; // the arc's tangent edge with the base's top
};

// The block's profile: c11 its foot on the arc out to x = end_x, c12 its end
// (from there to x = top_end at the top), c13 its top, c14 its other side.
Region block_region(double end_x, double top_end) {
  return loop_region({loop_arc(11, 4, 0, kInner, arc_angle(kBlockLeft), arc_angle(end_x)),
                      loop_line(11, 4, 1, end_x, arc_y(end_x), top_end, kBlockTop),
                      loop_line(11, 4, 2, top_end, kBlockTop, kBlockLeft, kBlockTop),
                      loop_line(11, 4, 3, kBlockLeft, kBlockTop, kBlockLeft, arc_y(kBlockLeft))});
}

// The name of the edge between the faces named `a` and `b`, empty where
// there is not one such edge.
std::string edge_between(const Shape& body, const std::string& a, const std::string& b) {
  const std::vector<int> as = body.matching_faces(a);
  const std::vector<int> bs = body.matching_faces(b);
  if (as.size() != 1 || bs.size() != 1) {
    return {};
  }
  std::string found;
  int count = 0;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> faces = body.edge_faces(e);
    if ((faces[0] == as[0] && faces[1] == bs[0]) || (faces[0] == bs[0] && faces[1] == as[0])) {
      found = body.edge_name(e);
      ++count;
    }
  }
  return count == 1 ? found : std::string();
}

// The wall and base with the block on the arc; the end square to x, or
// slanted.
std::optional<Cradle> make_cradle(bool slanted) {
  // c1 the base's underside, c2 its end, c3 its top, c4 the wall's inner
  // arc, c5 the wall's top, c6 its outer arc.
  const Region wall = loop_region(
      {loop_line(1, 6, 0, kCentreX, 0.0, 8.0, 0.0), loop_line(1, 6, 1, 8.0, 0.0, 8.0, kBaseTop),
       loop_line(1, 6, 2, 8.0, kBaseTop, kCentreX, kBaseTop), loop_arc(1, 6, 3, kInner, kPi, 1.5 * kPi),
       loop_line(1, 6, 4, kCentreX - kInner, kCentreY, kCentreX - kOuter, kCentreY),
       loop_arc(1, 6, 5, kOuter, kPi, 1.5 * kPi)});
  const ShapePtr base = prism_z("F2", wall, 0.0, kWallLength);
  const double top_end = slanted ? kSlantTop : kBlockEnd;
  const ShapePtr blocked = prism_z("F4", block_region(kBlockEnd, top_end), kBlockLow, kBlockHigh);
  const BooleanResult joined = boolean(BooleanOp::Join, {base.get()}, *blocked);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return std::nullopt;
  }
  Cradle result;
  result.body = joined.pieces.front().shape;
  result.end = face_name("F4", "side", loop_segment(11, 4, 1));
  CHECK(named_faces(*result.body, result.end) == 1);
  result.arc = face_name("F2", "side", loop_segment(1, 6, 3));
  CHECK(named_faces(*result.body, result.arc) == 1);
  result.tangent = edge_between(*result.body, result.arc, face_name("F2", "side", loop_segment(1, 6, 2)));
  CHECK(!result.tangent.empty());
  CHECK(BRepCheck_Analyzer(result.body->occt()).IsValid());
  // The block on the arc, the base's top bare.
  CHECK(inside(*result.body, 1.2, 1.5, kMiddle));
  CHECK(!inside(*result.body, 2.5, kBaseTop + 0.02, kMiddle));
  return result;
}

gp_Trsf along_x(double dx) {
  gp_Trsf t;
  t.SetTranslation(gp_Vec(dx, 0.0, 0.0));
  return t;
}

// The block's section from its end at x = kBlockEnd out to x = `to` (square
// to x), between the arc and the block's top (Simpson's rule).
double section_out_to(double to) {
  const int n = 2000;
  const double h = (to - kBlockEnd) / n;
  double sum = 0.0;
  for (int i = 0; i <= n; ++i) {
    const double x = kBlockEnd + i * h;
    const double f = kBlockTop - arc_y(x);
    sum += f * (i == 0 || i == n ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0));
  }
  return sum * h / 3.0;
}

// Short of the tangent edge: one valid solid, the end by its name, the block
// grown out to `end_x` (on the arc, at the middle of its height) and no
// further, its foot on the arc.
void check_short(const Cradle& cradle, const Shape& moved, double end_x) {
  CHECK(BRepCheck_Analyzer(moved.occt()).IsValid());
  CHECK(solids_in(moved) == 1);
  CHECK(named_faces(moved, cradle.end) == 1);
  const double y = 0.5 * (arc_y(end_x) + kBlockTop);
  CHECK(inside(moved, end_x - 0.05, y, kMiddle));
  CHECK(!inside(moved, end_x + 0.05, y, kMiddle));
  CHECK(!inside(moved, end_x - 0.05, y, kBlockHigh + 0.05));
  CHECK(!inside(moved, 2.5, kBaseTop + 0.02, kMiddle));
}

// The block's end (square, or slanted) at the height y, moved `shift`
// along x: on the line from (kBlockEnd, arc_y(kBlockEnd)) to the end's top,
// continued below it.
double end_x_at(bool slanted, double y, double shift) {
  const double foot = arc_y(kBlockEnd);
  const double top = slanted ? kSlantTop : kBlockEnd;
  return kBlockEnd + (y - foot) * (top - kBlockEnd) / (kBlockTop - foot) + shift;
}

// How far along x the end moves when offset by `distance` along its normal.
double offset_shift(bool slanted, double distance) {
  const double foot = arc_y(kBlockEnd);
  const double top = slanted ? kSlantTop : kBlockEnd;
  return distance * std::hypot(kBlockTop - foot, top - kBlockEnd) / (kBlockTop - foot);
}

// The x of the ring's inner arc at the height y (its left half).
double arc_x(double y) {
  const double d = kCentreY - y;
  return kCentreX - std::sqrt(std::max(0.0, kInner * kInner - d * d));
}

// The block's section added where its end moves `shift` along x and its
// foot meets the arc before x = 2 and the base's top after it: between the
// end as it was and as it is, above the arc and the base (Simpson's rule).
double section_added(bool slanted, double shift) {
  const int n = 200000;
  const double h = (kBlockTop - kBaseTop) / n;
  double sum = 0.0;
  for (int i = 0; i <= n; ++i) {
    const double y = kBaseTop + i * h;
    const double from = std::max(end_x_at(slanted, y, 0.0), y >= kCentreY ? kCentreX : arc_x(y));
    const double f = std::max(0.0, end_x_at(slanted, y, shift) - from);
    sum += f * (i == 0 || i == n ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0));
  }
  return sum * h / 3.0;
}

// The refusal of a face carried past the smooth edge (mitcad#6048): in the
// words a person reads (detail::kCarriedPast, a template of the model's
// messages), the arc around the block's end and the arc's tangent edge with
// the base's top as its places, their names only in its last line.
void check_carried_refusal(const Cradle& cradle, const std::string& text) {
  CHECK(error_message(text) == detail::kCarriedPast);
  const std::size_t tail = text.find(kPlacedTail);
  CHECK(tail != std::string::npos);
  if (tail == std::string::npos) {
    return;
  }
  const std::string placed = text.substr(tail);
  CHECK(placed.find("{\"kind\":\"face\",\"name\":" + json_text(cradle.arc) + "}") != std::string::npos);
  CHECK(placed.find("{\"kind\":\"edge\",\"name\":" + json_text(cradle.tangent) + "}") != std::string::npos);
  CHECK(error_message(text).find(cradle.arc) == std::string::npos);
}

// Past the tangent edge (mitcad#5843; refused in words by mitcad#5838):
// one valid solid, the end by its name and no step face under it, the
// block meeting the base's top past x = 2 (no gap between the block's foot
// and the base under the end) and following the arc before it, never the
// block's foot lifted off the base along the arc's surface; its volume the
// body's and the section between the end as it was and as it is. `shift`
// is how far the end moves along x.
void check_past(const char* what, const Cradle& cradle, bool slanted, double shift, double volume,
                const std::function<ShapePtr()>& move) {
  ShapePtr moved;
  try {
    moved = move();
  } catch (const std::exception& error) {
    std::printf("%s: refused: %s\n", what, error.what());
    CHECK(false);
    return;
  }
  std::printf("%s: built\n", what);
  CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
  CHECK(solids_in(*moved) == 1);
  CHECK(named_faces(*moved, cradle.end) == 1);
  CHECK(named_faces(*moved, face_name("F6", "step", cradle.end)) == 0);
  // Just above the base's top at x = 2.5 (below the arc's surface carried
  // on, 0.06 above the base there): the block's material.
  CHECK(inside(*moved, 2.5, kBaseTop + 0.02, kMiddle));
  CHECK(inside(*moved, 2.1, kBaseTop + 0.001, kMiddle));
  // Over the arc before the tangent edge, just above it.
  CHECK(inside(*moved, 1.9, arc_y(1.9) + 0.02, kMiddle));
  // Up to the moved end, just above the base, and no further.
  const double end = end_x_at(slanted, kBaseTop + 0.02, shift);
  CHECK(inside(*moved, end - 0.05, kBaseTop + 0.02, kMiddle));
  CHECK(!inside(*moved, end + 0.05, kBaseTop + 0.02, kMiddle));
  // Not above the block's top, nor beside the block, where the base's top
  // is bare.
  CHECK(!inside(*moved, 2.5, kBlockTop + 0.02, kMiddle));
  CHECK(!inside(*moved, 2.5, kBaseTop + 0.02, 3.0));
  CHECK(!inside(*moved, 2.5, kBaseTop + 0.02, kBlockHigh + 0.02));
  CHECK_NEAR(volume_of(*moved), volume + (kBlockHigh - kBlockLow) * section_added(slanted, shift));
}

void test_square_end_past_the_tangent_edge() {
  const std::optional<Cradle> square = make_cradle(false);
  if (!square) {
    return;
  }
  const double volume = volume_of(*square->body);
  // Short of the tangent edge, out and in: as before.
  const ShapePtr out = move_faces_rigidly("F6", *square->body, {square->end}, along_x(0.3));
  check_short(*square, *out, kBlockEnd + 0.3);
  CHECK_NEAR(volume_of(*out), volume + (kBlockHigh - kBlockLow) * section_out_to(kBlockEnd + 0.3));
  const ShapePtr offset = offset_faces("F6", *square->body, {square->end}, 0.3);
  check_short(*square, *offset, kBlockEnd + 0.3);
  CHECK_NEAR(volume_of(*offset), volume + (kBlockHigh - kBlockLow) * section_out_to(kBlockEnd + 0.3));
  const ShapePtr in = move_faces_rigidly("F6", *square->body, {square->end}, along_x(-0.3));
  check_short(*square, *in, kBlockEnd - 0.3);
  // Past it, along the end's normal: the block trimmed by the arc and the
  // base (mitcad#5843).
  check_past("move faces: a square end past the tangent edge", *square, false, 1.4, volume,
             [&] { return move_faces_rigidly("F6", *square->body, {square->end}, along_x(1.4)); });
  check_past("offset faces: a square end past the tangent edge", *square, false, offset_shift(false, 1.4), volume,
             [&] { return offset_faces("F6", *square->body, {square->end}, 1.4); });
  // The section the square end adds out to x = 3: over the arc to x = 2,
  // then the block's full height above the base.
  CHECK_NEAR(section_added(false, 1.4),
             section_out_to(kCentreX) + (kBlockEnd + 1.4 - kCentreX) * (kBlockTop - kBaseTop));
}

void test_slanted_end_past_the_tangent_edge() {
  const std::optional<Cradle> slanted = make_cradle(true);
  if (!slanted) {
    return;
  }
  // Short of the tangent edge: as before (the end's foot on the arc at
  // x = 1.9, moved along x; offset along its normal, which leans 4 degrees
  // off x, its foot near x = 1.9).
  const ShapePtr out = move_faces_rigidly("F6", *slanted->body, {slanted->end}, along_x(0.3));
  check_short(*slanted, *out, kBlockEnd + 0.3 - 0.05);
  const ShapePtr offset = offset_faces("F6", *slanted->body, {slanted->end}, 0.3);
  check_short(*slanted, *offset, kBlockEnd + 0.23);
  // Past it, off the end's normal (moved along x) and along it (offset):
  // the block trimmed by the arc and the base (mitcad#5843).
  const double volume = volume_of(*slanted->body);
  check_past("move faces: a slanted end past the tangent edge", *slanted, true, 1.4, volume,
             [&] { return move_faces_rigidly("F6", *slanted->body, {slanted->end}, along_x(1.4)); });
  check_past("offset faces: a slanted end past the tangent edge", *slanted, true, offset_shift(true, 1.4), volume,
             [&] { return offset_faces("F6", *slanted->body, {slanted->end}, 1.4); });
}

// The check every way's body passes (detail::require_not_carried_past,
// mitcad#6048), on the body the faces' rebuild gave the square end moved
// past the tangent edge before mitcad#5838: the block carried on along the
// arc's surface out to x = 3, its foot rising off the base's top past x = 2
// (the block alone, as each way's body is checked only for its faces on
// the arc's surface). Refused with the arc and its tangent edge as places,
// whichever way builds the moved block now; the block carried only to
// x = 1.9, short of the edge, passes.
void test_carried_past_refusal_places() {
  const std::optional<Cradle> square = make_cradle(false);
  if (!square) {
    return;
  }
  const std::vector<int> end = square->body->matching_faces(square->end);
  CHECK(end.size() == 1);
  if (end.size() != 1) {
    return;
  }
  const ShapePtr carried = prism_z("F4", block_region(3.0, 3.0), kBlockLow, kBlockHigh);
  bool refused = false;
  try {
    detail::require_not_carried_past(*square->body, end, carried->occt());
  } catch (const detail::CarriedPast& error) {
    refused = true;
    check_carried_refusal(*square, error.what());
  }
  CHECK(refused);
  const ShapePtr short_of = prism_z("F4", block_region(kBlockEnd + 0.3, kBlockEnd + 0.3), kBlockLow, kBlockHigh);
  bool passed = true;
  try {
    detail::require_not_carried_past(*square->body, end, short_of->occt());
  } catch (const detail::CarriedPast& error) {
    std::printf("the block short of the tangent edge refused: %s\n", error.what());
    passed = false;
  }
  CHECK(passed);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(move_faces_past_tangent_edge) {
  test::guarded("test_square_end_past_the_tangent_edge", test::test_square_end_past_the_tangent_edge);
  test::guarded("test_slanted_end_past_the_tangent_edge", test::test_slanted_end_past_the_tangent_edge);
  test::guarded("test_carried_past_refusal_places", test::test_carried_past_refusal_places);
  if (test::failures == 0) {
    std::puts("test_move_faces_past_tangent_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
