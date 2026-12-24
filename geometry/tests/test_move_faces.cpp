// SPDX-License-Identifier: MIT
// Faces moved by a rigid motion, their neighbours following
// (move_faces.hpp, mitcad#343: the .f3d import's moved faces).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Curve.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/move_faces.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/press_pull.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/transform.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

Bnd_Box box_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  return box;
}

gp_Trsf translation(double x, double y, double z) {
  gp_Trsf t;
  t.SetTranslation(gp_Vec(x, y, z));
  return t;
}

// A rod's side moved square to its axis: its ends, planes square to the
// axis, stay where they are and follow it, so the rod moves whole.
void test_rod_side_moved_sideways() {
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 9)}, -32.5, 32.5);
  const std::string sideName = face_name("F2", "side", "c1");
  const ShapePtr moved = move_faces_rigidly("F3", *rod, {sideName}, translation(-1.8559, 0.0, -0.3614));
  CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
  CHECK_NEAR(volume_of(*moved), volume_of(*rod));
  CHECK(moved->face_count() == rod->face_count());
  CHECK(faces_named(*moved, sideName) == 1);
  double x0, y0, z0, x1, y1, z1;
  box_of(moved->occt()).Get(x0, y0, z0, x1, y1, z1);
  CHECK_NEAR_TOL(x0, -9.0 - 1.8559, 1e-7);
  CHECK_NEAR_TOL(x1, 9.0 - 1.8559, 1e-7);
  CHECK_NEAR_TOL(y0, -9.0, 1e-7);
  CHECK_NEAR_TOL(y1, 9.0, 1e-7);
  CHECK_NEAR_TOL(z0, -32.5, 1e-7);
  CHECK_NEAR_TOL(z1, 32.5, 1e-7);
}

// A block's end face pushed out along its normal, and its top tilted about
// the top's edge along x: the sides follow along their planes.
void test_block_faces_moved() {
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  // The side at x = 60.
  std::string endName;
  for (int i = 0; i < 4; ++i) {
    for (int f = 0; f < block->face_count(); ++f) {
      if (has_name(block->face_names(f), side("F2", 1, i))) {
        double x0, y0, z0, x1, y1, z1;
        box_of(block->face(f)).Get(x0, y0, z0, x1, y1, z1);
        if (std::abs(x0 - 60.0) < 1e-6 && std::abs(x1 - 60.0) < 1e-6) {
          endName = side("F2", 1, i);
        }
      }
    }
  }
  CHECK(!endName.empty());
  const ShapePtr longer = move_faces_rigidly("F3", *block, {endName}, translation(5.0, 0.0, 0.0));
  CHECK(BRepCheck_Analyzer(longer->occt()).IsValid());
  CHECK_NEAR(volume_of(*longer), 65.0 * 40.0 * 20.0);
  // (Moved along itself, a plane stays: still the same body.)
  CHECK(throws_with([&] { move_faces_rigidly("F3", *block, {endName}, gp_Trsf()); }, "moves nothing"));

  const double angle = 5.0 * kPi / 180.0;
  gp_Trsf tilt;
  tilt.SetRotation(gp_Ax1(gp_Pnt(0, 0, 20), gp_Dir(1, 0, 0)), angle);
  const ShapePtr tilted = move_faces_rigidly("F3", *block, {end_cap("F2", 1)}, tilt);
  CHECK(BRepCheck_Analyzer(tilted->occt()).IsValid());
  // The top rises by y tan(angle) towards y = 40.
  CHECK_NEAR(volume_of(*tilted), 60.0 * (20.0 * 40.0 + 0.5 * 40.0 * 40.0 * std::tan(angle)));
  CHECK(faces_named(*tilted, end_cap("F2", 1)) == 1);
}

// A boss's side moved on the block it stands on: the boss's foot moves on
// the block's top, which keeps its plane.
void test_boss_side_moved_on_a_block() {
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 10);
  const ShapePtr boss = extrude("F4", {circle(5, 20, 20, 5)}, 10, 20);
  const BooleanResult joined = boolean(BooleanOp::Join, {block.get()}, *boss);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = joined.pieces.front().shape;
  const ShapePtr moved =
      move_faces_rigidly("F5", *body, {face_name("F4", "side", "c5")}, translation(4.0, -3.0, 0.0));
  CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
  CHECK_NEAR(volume_of(*moved), volume_of(*body));
  double x0, y0, z0, x1, y1, z1;
  box_of(moved->occt()).Get(x0, y0, z0, x1, y1, z1);
  CHECK_NEAR(z1, 20.0);
  // The boss's top moved with its side.
  for (int f = 0; f < moved->face_count(); ++f) {
    if (has_name(moved->face_names(f), face_name("F4", "end", "r{c5}"))) {
      box_of(moved->face(f)).Get(x0, y0, z0, x1, y1, z1);
      CHECK_NEAR_TOL(0.5 * (x0 + x1), 24.0, 1e-7);
      CHECK_NEAR_TOL(0.5 * (y0 + y1), 17.0, 1e-7);
    }
  }
}

// The boss's top rim in the bosses below.
enum class Rim { Sharp, Chamfered, Rounded };

// A plate 60 x 40 x 10 with a boss joined on its top: `outline` extruded
// 20 up from the plate's top with `taper` (radians; negative narrows it),
// its top rim sharp, chamfered by 1 or rounded with radius 1. Null when
// the join gives more than one body.
ShapePtr boss_on_plate(const Region& outline, double taper, Rim rim) {
  const ShapePtr plate = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 10);
  ExtrudeFeatureSpec spec;
  spec.feature = "F4";
  spec.frame.origin = gp_Pnt(0, 0, 10);
  spec.regions = {outline};
  spec.side1.distance = 20;
  spec.side1.taper = taper;
  const ShapePtr boss = extrude_feature(spec);
  const BooleanResult joined = boolean(BooleanOp::Join, {plate.get()}, *boss);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return nullptr;
  }
  const ShapePtr body = joined.pieces.front().shape;
  const std::string top = face_name("F4", "end", outline.name);
  if (rim == Rim::Chamfered) {
    ChamferSet set;
    set.faces = {top};
    set.spec.distance = 1.0;
    return chamfer("F6", *body, {set});
  }
  if (rim == Rim::Rounded) {
    FilletSet set;
    set.faces = {top};
    set.radius = 1.0;
    return fillet("F6", *body, {set});
  }
  return body;
}

// The names of the boss's faces: every face above the plate's top.
std::vector<std::string> boss_faces(const Shape& body) {
  std::vector<std::string> names;
  for (int f = 0; f < body.face_count(); ++f) {
    double x0, y0, z0, x1, y1, z1;
    box_of(body.face(f)).Get(x0, y0, z0, x1, y1, z1);
    CHECK(!body.face_names(f).empty());
    if (z1 > 10.5 && !body.face_names(f).empty()) {
      names.push_back(body.face_names(f).front());
    }
  }
  return names;
}

// The middle of the box of the face named `name`.
gp_Pnt middle_of(const Shape& body, const std::string& name) {
  for (int f = 0; f < body.face_count(); ++f) {
    if (has_name(body.face_names(f), name)) {
      double x0, y0, z0, x1, y1, z1;
      box_of(body.face(f)).Get(x0, y0, z0, x1, y1, z1);
      return gp_Pnt(0.5 * (x0 + x1), 0.5 * (y0 + y1), 0.5 * (z0 + z1));
    }
  }
  CHECK(false);
  return gp_Pnt();
}

// All faces of the boss moved by (dx, dy) along the plate: one valid solid
// of the same volume and faces, the plate where it was, the boss's faces
// still found by their names and its top moved by (dx, dy).
void check_boss_slides(const char* what, const ShapePtr& body, const Region& outline, double dx, double dy) {
  std::printf("move faces: %s by (%g, %g)\n", what, dx, dy);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::vector<std::string> names = boss_faces(*body);
  CHECK(names.size() >= 2);
  const ShapePtr moved = move_faces_rigidly("F7", *body, names, translation(dx, dy, 0.0));
  CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer s(moved->occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  CHECK_NEAR(volume_of(*moved), volume_of(*body));
  CHECK(moved->face_count() == body->face_count());
  for (const std::string& name : names) {
    CHECK(faces_named(*moved, name) == 1);
  }
  double x0, y0, z0, x1, y1, z1;
  box_of(moved->occt()).Get(x0, y0, z0, x1, y1, z1);
  CHECK_NEAR(x0, 0.0);
  CHECK_NEAR(x1, 60.0);
  CHECK_NEAR(y0, 0.0);
  CHECK_NEAR(y1, 40.0);
  CHECK_NEAR(z0, 0.0);
  CHECK_NEAR(z1, 30.0);
  const std::string top = face_name("F4", "end", outline.name);
  const gp_Pnt was = middle_of(*body, top);
  const gp_Pnt now = middle_of(*moved, top);
  CHECK_NEAR(now.X(), was.X() + dx);
  CHECK_NEAR(now.Y(), was.Y() + dy);
  CHECK_NEAR(now.Z(), was.Z());
}

// A round boss of radius 6.1 tapered by -1 degree with its top rim
// chamfered by 1, all its faces (wall, chamfer, top) moved 12.4 along x,
// farther than it is wide (GitHub #714, mitcad#2543): its top circles,
// closed edges that move with their faces, came out of no length
// ("Geom2d_TrimmedCurve::U1 == U2"). The same with no taper and with a
// sharp and a rounded rim, and moved the other way, where the foot's
// circle as it was lies on the far side of its new place.
void test_round_boss_slides_along_its_plate() {
  const Region disc = circle(5, 20, 20, 6.1);
  const double taper = -kPi / 180.0;
  check_boss_slides("a tapered round boss, chamfered", boss_on_plate(disc, taper, Rim::Chamfered), disc, 12.4, 0);
  check_boss_slides("a tapered round boss, sharp", boss_on_plate(disc, taper, Rim::Sharp), disc, 12.4, 0);
  check_boss_slides("a tapered round boss, rounded", boss_on_plate(disc, taper, Rim::Rounded), disc, 12.4, 0);
  check_boss_slides("a round boss, sharp", boss_on_plate(disc, 0.0, Rim::Sharp), disc, 12.4, 0);
  check_boss_slides("a round boss, rounded", boss_on_plate(disc, 0.0, Rim::Rounded), disc, 12.4, 0);
  check_boss_slides("a tapered round boss, chamfered", boss_on_plate(disc, taper, Rim::Chamfered), disc, -12.4, 0);
}

// An outline of eight arcs of radius 3 about (cx, cy), c11 to c18
// counter-clockwise from +x, each tangent to the next, as the reported
// boss's are: the four facing along x and y bulge out about centres 4 from
// (cx, cy), the four diagonal ones curve in about centres as far out as
// makes them touch their neighbours' circles (about 8.12). Its width is
// 14; the arc facing +y reaches 7 up.
Region eight_arcs(double cx, double cy) {
  const double radius = 3.0;
  const double inner = 4.0;
  const double c45 = std::cos(kPi / 4.0);
  // (A diagonal centre lies 2 radii from its neighbours' centres.)
  const double outer = inner * c45 + std::sqrt(4.0 * radius * radius - inner * inner * c45 * c45);
  // Arc k's centre: along x and y for even k, diagonal for odd ones.
  const auto centre = [&](int k) {
    const double angle = k * kPi / 4.0;
    const double distance = k % 2 == 0 ? inner : outer;
    return gp_Pnt2d(cx + distance * std::cos(angle), cy + distance * std::sin(angle));
  };
  // The direction from centre a to centre b.
  const auto towards = [](const gp_Pnt2d& a, const gp_Pnt2d& b) { return std::atan2(b.Y() - a.Y(), b.X() - a.X()); };
  const auto curve = [](int k) { return "c" + std::to_string(11 + (k + 8) % 8); };
  Region region;
  Loop loop;
  region.name = "r{";
  for (int k = 0; k < 8; ++k) {
    const gp_Pnt2d here = centre(k);
    const gp_Pnt2d before = centre(k + 7);
    const gp_Pnt2d after = centre(k + 1);
    Segment s;
    s.name = curve(k) + "[" + curve(k - 1) + "," + curve(k + 1) + "]";
    s.kind = SegmentKind::Arc;
    s.center = here;
    s.radius = radius;
    // An arc runs counter-clockwise about its centre: one that bulges out
    // from where it touches the arc before to the arc after, one that
    // curves in the other way round.
    if (k % 2 == 0) {
      s.start_angle = towards(here, before);
      s.end_angle = towards(here, after);
    } else {
      s.start_angle = towards(here, after);
      s.end_angle = towards(here, before);
    }
    loop.segments.push_back(s);
    region.name += (k == 0 ? "" : ",") + s.name;
  }
  region.name += "}";
  region.loops.push_back(loop);
  return region;
}

// A boss of eight arcs tapered by -1 degree, its eight sides and top moved
// 8 along y (GitHub #714, mitcad#2543): the foot's arc facing +y (radius
// 3) as it was lies beyond its new circle's centre, and its new edge
// came out running the other way round the circle, the long way between
// its vertices ("move faces:" without a reason). Sharp, chamfered by 1 and
// rounded with radius 1 (the top's faces moved too), by (0, 8) and by
// (-3, 2).
void test_eight_arc_boss_slides_along_its_plate() {
  const Region outline = eight_arcs(20, 20);
  const double taper = -kPi / 180.0;
  for (const auto& [what, rim] : {std::pair<const char*, Rim>{"an eight-arc boss, sharp", Rim::Sharp},
                                  std::pair<const char*, Rim>{"an eight-arc boss, chamfered", Rim::Chamfered},
                                  std::pair<const char*, Rim>{"an eight-arc boss, rounded", Rim::Rounded}}) {
    const ShapePtr body = boss_on_plate(outline, taper, rim);
    check_boss_slides(what, body, outline, 0, 8);
    check_boss_slides(what, body, outline, -3, 2);
  }
}

// The faces of `shape` with a name that begins with `prefix`.
int faces_named_from(const Shape& shape, const std::string& prefix) {
  int count = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const NameList& names = shape.face_names(f);
    if (std::any_of(names.begin(), names.end(), [&](const std::string& n) { return n.rfind(prefix, 0) == 0; })) {
      ++count;
    }
  }
  return count;
}

int solids_of(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  return solids;
}

// The round boss of radius 6.1 about (20, 20) on the plate 60 x 40,
// tapered by -1 degree and chamfered by 1, all its faces moved along x
// (mitcad#2632, GitHub mitcad/Mitcad#769). 25 keeps its foot on the plate
// (to 51.1): the faces' rebuild slides it. 35 takes the foot past the
// plate's side at x = 60 (to 61.1): the plate's top would have to lose its
// boundary there, which the rebuild cannot do (it refused, "the moved faces
// would run past the boundary of a neighbouring face"); the boss moves
// whole instead and overhangs the side, one valid solid of the same volume
// whose overhang's underside is a step face of its own. 50 takes it off
// the plate (from 63.9): refused, as nothing would hold it.
void test_boss_slid_off_its_plate() {
  const Region disc = circle(5, 20, 20, 6.1);
  const ShapePtr body = boss_on_plate(disc, -kPi / 180.0, Rim::Chamfered);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::vector<std::string> names = boss_faces(*body);
  const std::string top = face_name("F4", "end", disc.name);
  for (const double dx : {25.0, 35.0}) {
    std::printf("move faces: a round boss by %g along x\n", dx);
    const ShapePtr moved = move_faces_rigidly("F7", *body, names, translation(dx, 0, 0));
    CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
    CHECK(solids_of(*moved) == 1);
    CHECK_NEAR(volume_of(*moved), volume_of(*body));
    for (const std::string& name : names) {
      CHECK(faces_named(*moved, name) == 1);
    }
    CHECK(faces_named(*moved, end_cap("F2", 1)) == 1);
    const bool overhangs = dx > 30.0;
    CHECK(faces_named_from(*moved, "F7:step(") == (overhangs ? 1 : 0));
    CHECK(moved->face_count() == body->face_count() + (overhangs ? 1 : 0));
    double x0, y0, z0, x1, y1, z1;
    box_of(moved->occt()).Get(x0, y0, z0, x1, y1, z1);
    CHECK_NEAR(x0, 0.0);
    CHECK_NEAR_TOL(x1, overhangs ? 20.0 + dx + 6.1 : 60.0, 1e-7);
    CHECK_NEAR(z0, 0.0);
    CHECK_NEAR(z1, 30.0);
    const gp_Pnt was = middle_of(*body, top);
    const gp_Pnt now = middle_of(*moved, top);
    CHECK_NEAR(now.X(), was.X() + dx);
    CHECK_NEAR(now.Y(), was.Y());
    CHECK_NEAR(now.Z(), was.Z());
  }
  CHECK(throws_with([&] { move_faces_rigidly("F7", *body, names, translation(50, 0, 0)); },
                    "would no longer meet the rest of the body"));
}

// A round pocket of radius 5 and depth 5 about (50, 20) in the plate 60 x
// 40 x 10, its wall and floor moved along x (mitcad#2632): 8 takes it past
// the plate's side at x = 60 (to 63), where it opens the side as a notch:
// one valid solid, the plate less the part of the pocket within it. 20
// takes it off the plate (from 65): refused.
void test_pocket_moved_over_the_side() {
  const ShapePtr plate = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 10);
  const ShapePtr tool = extrude("F3", {circle(5, 50, 20, 5)}, 5, 10);
  const BooleanResult cut = boolean(BooleanOp::Cut, {plate.get()}, *tool);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = cut.pieces.front().shape;
  // The pocket's wall and floor: the faces from x = 45 on that lie below
  // the plate's top.
  std::vector<std::string> names;
  for (int f = 0; f < body->face_count(); ++f) {
    double x0, y0, z0, x1, y1, z1;
    box_of(body->face(f)).Get(x0, y0, z0, x1, y1, z1);
    if (x0 > 44.0 && z0 > 4.0 && !body->face_names(f).empty()) {
      names.push_back(body->face_names(f).front());
    }
  }
  CHECK(names.size() == 2);
  if (names.size() != 2) {
    return;
  }
  CHECK_NEAR(volume_of(*body), 60.0 * 40.0 * 10.0 - kPi * 25.0 * 5.0);
  const ShapePtr moved = move_faces_rigidly("F7", *body, names, translation(8, 0, 0));
  CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
  CHECK(solids_of(*moved) == 1);
  // The circle's segment past x = 60, its centre 2 from that side.
  const double outside = 25.0 * std::acos(2.0 / 5.0) - 2.0 * std::sqrt(21.0);
  CHECK_NEAR(volume_of(*moved), 60.0 * 40.0 * 10.0 - (kPi * 25.0 - outside) * 5.0);
  for (const std::string& name : names) {
    CHECK(faces_named(*moved, name) == 1);
  }
  double x0, y0, z0, x1, y1, z1;
  box_of(moved->occt()).Get(x0, y0, z0, x1, y1, z1);
  CHECK_NEAR(x1, 60.0);
  CHECK_NEAR(z1, 10.0);
  CHECK(throws_with([&] { move_faces_rigidly("F7", *body, names, translation(20, 0, 0)); },
                    "would no longer meet the rest of the body"));
}

// A block on the plate 60 x 40 x 10: x from 10, y 15..25, z 10..20, its end
// at x = 30 an arc through (30, 15) and (30, 25) bulging out along +x
// (c2[c1,c3]): about a centre 5 behind its ends (x = 25, radius 5 sqrt 2,
// meeting the sides at 45 degrees) or a half circle about (30, 20), tangent
// to the sides.
ShapePtr arc_ended_block(bool tangent) {
  const double x0 = 10.0, xe = 30.0, y0 = 15.0, y1 = 25.0, ym = 20.0;
  const double xc = tangent ? xe : xe - 5.0;
  const auto name = [](int i) {
    const auto curve = [](int k) { return "c" + std::to_string((k + 4) % 4 + 1); };
    return curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
  };
  const auto line = [&](int i, double ax, double ay, double bx, double by) {
    Segment s;
    s.name = name(i);
    s.kind = SegmentKind::Line;
    s.start = gp_Pnt2d(ax, ay);
    s.end = gp_Pnt2d(bx, by);
    return s;
  };
  Segment arc;
  arc.name = name(1);
  arc.kind = SegmentKind::Arc;
  arc.center = gp_Pnt2d(xc, ym);
  arc.radius = std::hypot(xe - xc, y0 - ym);
  arc.start_angle = std::atan2(y0 - ym, xe - xc);
  arc.end_angle = std::atan2(y1 - ym, xe - xc);
  arc.start = gp_Pnt2d(xe, y0);
  arc.end = gp_Pnt2d(xe, y1);
  Loop loop;
  loop.segments = {line(0, x0, y0, xe, y0), arc, line(2, xe, y1, x0, y1), line(3, x0, y1, x0, y0)};
  Region region;
  region.name = "r{" + name(0) + "," + name(1) + "," + name(2) + "," + name(3) + "}";
  region.loops.push_back(loop);
  const ShapePtr plate = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 10);
  const ShapePtr block = extrude("F4", {region}, 10, 20);
  const BooleanResult joined = boolean(BooleanOp::Join, {plate.get()}, *block);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return nullptr;
  }
  return joined.pieces.front().shape;
}

// The block's arc end moved alone along +x (mitcad#2632, GitHub
// mitcad/Mitcad#769, reduced from the reported design): the sides, the top
// and the plate's top follow it along their planes, and the block grows by
// the distance times its section, 10 x 10. The arc that meets the sides at
// an angle failed once moved further than its centre lies behind its ends
// (5 here; 4.897 in the reported design, which the report gives as about
// 5): a corner's vertex on the side's edge, which stays, went to where the
// moved arc's circle crosses that edge's line on the far side ("an edge of
// a moved face does not reach its vertices"). The tangent half circle's
// circle touches the line once and moved as far as the plate reaches.
// Both before the arc's tip would pass the plate's side at x = 60. Past it
// (mitcad#2667, the report's second case), with the tip at 62: the plate's
// top would have to lose its boundary there, which the faces' rebuild
// cannot do, and an end moved alone is no feature that can move whole
// (both refused before). The block is stretched instead: its arc end moved
// in the block alone, the block joined to the plate again, one valid solid
// grown by the distance times its section, the arc's tip at 62, and the
// part of the block's foot past the plate's side the overhang's underside,
// a step face of its own named after the arc.
void test_arc_end_moved_out() {
  for (const bool tangent : {false, true}) {
    const ShapePtr body = arc_ended_block(tangent);
    CHECK(body != nullptr);
    if (!body) {
      return;
    }
    const std::string end = face_name("F4", "side", "c2[c1,c3]");
    CHECK(faces_named(*body, end) == 1);
    const double tip = tangent ? 35.0 : 25.0 + 5.0 * std::sqrt(2.0);
    for (const double dx : {4.9, 5.1, 7.0, 12.0, 20.0}) {
      std::printf("move faces: an arc end%s by %g along x\n", tangent ? ", tangent" : "", dx);
      const ShapePtr moved = move_faces_rigidly("F5", *body, {end}, translation(dx, 0, 0));
      CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
      CHECK(solids_of(*moved) == 1);
      CHECK(moved->face_count() == body->face_count());
      CHECK(faces_named(*moved, end) == 1);
      CHECK_NEAR(volume_of(*moved), volume_of(*body) + dx * 10.0 * 10.0);
      double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
      for (int f = 0; f < moved->face_count(); ++f) {
        if (has_name(moved->face_names(f), end)) {
          box_of(moved->face(f)).Get(x0, y0, z0, x1, y1, z1);
        }
      }
      CHECK_NEAR_TOL(x1, tip + dx, 1e-7);
    }
    const double past = 62.0 - tip;
    std::printf("move faces: an arc end%s by %g along x, past the plate's side\n", tangent ? ", tangent" : "", past);
    const ShapePtr moved = move_faces_rigidly("F5", *body, {end}, translation(past, 0, 0));
    CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
    CHECK(solids_of(*moved) == 1);
    CHECK(faces_named(*moved, end) == 1);
    CHECK(faces_named(*moved, end_cap("F2", 1)) == 1);
    CHECK(faces_named_from(*moved, "F5:step(" + end) == 1);
    CHECK(moved->face_count() == body->face_count() + 1);
    CHECK_NEAR(volume_of(*moved), volume_of(*body) + past * 10.0 * 10.0);
    double x0, y0, z0, x1, y1, z1;
    box_of(moved->occt()).Get(x0, y0, z0, x1, y1, z1);
    CHECK_NEAR(x0, 0.0);
    CHECK_NEAR_TOL(x1, 62.0, 1e-7);
    CHECK_NEAR(z0, 0.0);
    CHECK_NEAR(z1, 20.0);
  }
}

// A round boss of radius 6.1 about (20, 20) on the plate 60 x 40, tapered
// by -1 degree, its top rim sharp, its wall alone moved along x (mitcad#2667,
// GitHub mitcad/Mitcad#769: a single curved face moved past the edge of the
// face it stands on); its top follows it along its plane. 25 keeps the
// foot on the plate (to 51.1): the faces' rebuild. 35 takes the foot past
// the plate's side (to 61.1): the plate's top cannot follow and the wall
// alone bounds no feature that moves whole (refused before); the boss is
// stretched (here: carried, as its top follows the wall) and overhangs the
// side, one valid solid of the same volume, the overhang's underside a
// step face named after the wall. 50 takes the foot off the plate (from
// 63.9): refused, as nothing would hold the boss.
void test_single_wall_moved_off_its_plate() {
  const Region disc = circle(5, 20, 20, 6.1);
  const ShapePtr body = boss_on_plate(disc, -kPi / 180.0, Rim::Sharp);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string wall = face_name("F4", "side", "c5");
  const std::string top = face_name("F4", "end", disc.name);
  CHECK(faces_named(*body, wall) == 1);
  CHECK(faces_named(*body, top) == 1);
  for (const double dx : {25.0, 35.0}) {
    std::printf("move faces: a round boss's wall alone by %g along x\n", dx);
    const ShapePtr moved = move_faces_rigidly("F7", *body, {wall}, translation(dx, 0, 0));
    CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
    CHECK(solids_of(*moved) == 1);
    CHECK_NEAR(volume_of(*moved), volume_of(*body));
    CHECK(faces_named(*moved, wall) == 1);
    CHECK(faces_named(*moved, top) == 1);
    CHECK(faces_named(*moved, end_cap("F2", 1)) == 1);
    const bool overhangs = dx > 30.0;
    CHECK(faces_named_from(*moved, "F7:step(" + wall) == (overhangs ? 1 : 0));
    CHECK(moved->face_count() == body->face_count() + (overhangs ? 1 : 0));
    double x0, y0, z0, x1, y1, z1;
    box_of(moved->occt()).Get(x0, y0, z0, x1, y1, z1);
    CHECK_NEAR(x0, 0.0);
    CHECK_NEAR_TOL(x1, overhangs ? 20.0 + dx + 6.1 : 60.0, 1e-7);
    CHECK_NEAR(z1, 30.0);
    const gp_Pnt was = middle_of(*body, top);
    const gp_Pnt now = middle_of(*moved, top);
    CHECK_NEAR(now.X(), was.X() + dx);
    CHECK_NEAR(now.Y(), was.Y());
    CHECK_NEAR(now.Z(), was.Z());
  }
  CHECK(throws_with([&] { move_faces_rigidly("F7", *body, {wall}, translation(50, 0, 0)); },
                    "would no longer meet the rest of the body"));
}

// A motion that would change the body's faces is refused.
void test_moves_that_change_the_faces() {
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  // (The top pushed down past the bottom.)
  CHECK(throws_with([&] { move_faces_rigidly("F3", *block, {end_cap("F2", 1)}, translation(0, 0, -30)); }, ""));
  gp_Trsf scale;
  scale.SetScale(gp_Pnt(0, 0, 0), 2.0);
  CHECK(throws_with([&] { move_faces_rigidly("F3", *block, {end_cap("F2", 1)}, scale); }, "rigid"));
}

// mitcad#2547: a filleted boss moved whole on the block it stands on.

// Segment i (0..7) of a rounded rectangle, c1..c8 in a ring.
std::string rounded_segment(int i) {
  const auto curve = [](int k) { return "c" + std::to_string((k + 8) % 8 + 1); };
  return curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
}

// A rectangle 2a by 2b about (cx, cy) with corners of radius r,
// counter-clockwise: the bottom line c1, its corner arc c2, the right line
// c3 and so on.
Region rounded_rectangle(double cx, double cy, double a, double b, double r) {
  const auto line = [](int i, double x0, double y0, double x1, double y1) {
    Segment s;
    s.name = rounded_segment(i);
    s.kind = SegmentKind::Line;
    s.start = gp_Pnt2d(x0, y0);
    s.end = gp_Pnt2d(x1, y1);
    return s;
  };
  const auto arc = [r](int i, double x, double y, double from) {
    Segment s;
    s.name = rounded_segment(i);
    s.kind = SegmentKind::Arc;
    s.center = gp_Pnt2d(x, y);
    s.radius = r;
    s.start_angle = from;
    s.end_angle = from + 0.5 * kPi;
    s.start = gp_Pnt2d(x + r * std::cos(from), y + r * std::sin(from));
    s.end = gp_Pnt2d(x + r * std::cos(from + 0.5 * kPi), y + r * std::sin(from + 0.5 * kPi));
    return s;
  };
  const double x0 = cx - a, x1 = cx + a, y0 = cy - b, y1 = cy + b;
  Loop loop;
  loop.segments = {line(0, x0 + r, y0, x1 - r, y0), arc(1, x1 - r, y0 + r, 1.5 * kPi),
                   line(2, x1, y0 + r, x1, y1 - r), arc(3, x1 - r, y1 - r, 0.0),
                   line(4, x1 - r, y1, x0 + r, y1), arc(5, x0 + r, y1 - r, 0.5 * kPi),
                   line(6, x0, y1 - r, x0, y0 + r), arc(7, x0 + r, y0 + r, kPi)};
  Region region;
  region.name = "r{";
  for (int i = 0; i < 8; ++i) {
    region.name += (i == 0 ? "" : ",") + rounded_segment(i);
  }
  region.name += "}";
  region.loops.push_back(loop);
  return region;
}

// The body and the faces of its boss (each by a name of its own).
struct Boss {
  ShapePtr body;
  std::vector<std::string> faces;
};

// A block 60 x 40 x 10; on its top a rectangle 16 x 10 about (30, 20) with
// corners of radius 2, extruded 10 with a taper of -1 degree; the boss's
// top edges filleted with radius 1. The boss: 8 sides, its top and 8
// fillets, the 17 faces a whole boss's move selects.
Boss filleted_boss() {
  Boss boss;
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 10);
  ExtrudeFeatureSpec spec;
  spec.feature = "F4";
  spec.frame.origin = gp_Pnt(0, 0, 10);
  const Region outline = rounded_rectangle(30, 20, 8, 5, 2);
  spec.regions = {outline};
  spec.side1.distance = 10.0;
  spec.side1.taper = -kPi / 180.0;
  const ShapePtr tapered = extrude_feature(spec);
  const BooleanResult joined = boolean(BooleanOp::Join, {block.get()}, *tapered);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return boss;
  }
  const std::string top = face_name("F4", "end", outline.name);
  std::vector<std::string> rims;
  for (int i = 0; i < 8; ++i) {
    rims.push_back(edge(top, face_name("F4", "side", rounded_segment(i))));
  }
  boss.body = fillet("F5", *joined.pieces.front().shape, rims, 1.0);
  for (int f = 0; f < boss.body->face_count(); ++f) {
    double x0, y0, z0, x1, y1, z1;
    box_of(boss.body->face(f)).Get(x0, y0, z0, x1, y1, z1);
    if (z1 > 10.5 && !boss.body->face_names(f).empty()) {
      boss.faces.push_back(boss.body->face_names(f).front());
    }
  }
  return boss;
}

int solids_in(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The box about the faces carrying any of `names`.
Bnd_Box box_of_faces(const Shape& shape, const std::vector<std::string>& names) {
  Bnd_Box box;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : names) {
      if (has_name(shape.face_names(f), name)) {
        BRepBndLib::AddOptimal(shape.face(f), box, false, false);
        break;
      }
    }
  }
  return box;
}

void check_same_box(const Bnd_Box& a, const Bnd_Box& b) {
  double a0, a1, a2, a3, a4, a5, b0, b1, b2, b3, b4, b5;
  a.Get(a0, a1, a2, a3, a4, a5);
  b.Get(b0, b1, b2, b3, b4, b5);
  CHECK_NEAR_TOL(a0, b0, 1e-6);
  CHECK_NEAR_TOL(a1, b1, 1e-6);
  CHECK_NEAR_TOL(a2, b2, 1e-6);
  CHECK_NEAR_TOL(a3, b3, 1e-6);
  CHECK_NEAR_TOL(a4, b4, 1e-6);
  CHECK_NEAR_TOL(a5, b5, 1e-6);
}

// One valid solid with every face of the boss there once by its name.
void check_boss_moved(const Boss& boss, const Shape& moved) {
  CHECK(BRepCheck_Analyzer(moved.occt()).IsValid());
  CHECK(solids_in(moved) == 1);
  CHECK(moved.face_count() == boss.body->face_count());
  for (const std::string& name : boss.faces) {
    CHECK(faces_named(moved, name) == 1);
  }
  CHECK(faces_named(moved, end_cap("F2", 1)) == 1);
}

// The motion applied once, and in `steps` equal steps one after the
// other, each on the result of the step before.
ShapePtr moved_in_steps(const Boss& boss, const gp_Trsf& step, int steps) {
  ShapePtr shape = boss.body;
  for (int i = 0; i < steps; ++i) {
    shape = move_faces_rigidly("F6", *shape, boss.faces, step);
  }
  return shape;
}

// Moved on the block further than its corners' radius: the foot of a
// corner, a circle on the block's top, now has its centre past where the
// corner was. (A boss moved more than about its corners' radius failed.)
void test_filleted_boss_moved_past_its_corners() {
  const Boss boss = filleted_boss();
  CHECK(boss.faces.size() == 17);
  if (boss.faces.size() != 17) {
    return;
  }
  const double before = volume_of(*boss.body);
  for (const gp_Vec& shift :
       {gp_Vec(0, 4.5, 0), gp_Vec(0, -4.5, 0), gp_Vec(5, 0, 0), gp_Vec(-5, 0, 0), gp_Vec(6, -5, 0)}) {
    gp_Trsf motion;
    motion.SetTranslation(shift);
    const ShapePtr moved = move_faces_rigidly("F6", *boss.body, boss.faces, motion);
    check_boss_moved(boss, *moved);
    CHECK_NEAR(volume_of(*moved), before);
    Bnd_Box expected = box_of_faces(*boss.body, boss.faces);
    expected = expected.Transformed(motion);
    check_same_box(box_of_faces(*moved, boss.faces), expected);
  }
  // In one step as in three each under the corners' radius.
  gp_Trsf third;
  third.SetTranslation(gp_Vec(0, 1.5, 0));
  gp_Trsf whole;
  whole.SetTranslation(gp_Vec(0, 4.5, 0));
  const ShapePtr staged = moved_in_steps(boss, third, 3);
  const ShapePtr once = moved_in_steps(boss, whole, 1);
  check_boss_moved(boss, *staged);
  check_boss_moved(boss, *once);
  CHECK_NEAR(volume_of(*once), volume_of(*staged));
  check_same_box(box_of_faces(*once, boss.faces), box_of_faces(*staged, boss.faces));
}

// A copy of the body whose edges hold curves bounded to the edge.
ShapePtr with_bounded_curves(const Shape& body) {
  BRepBuilderAPI_Copy copy(body.occt());
  const TopoDS_Shape own = copy.Shape();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(own, TopAbs_EDGE, edges);
  const BRep_Builder builder;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge edge = TopoDS::Edge(edges(i));
    TopLoc_Location location;
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
    const occ::handle<Geom_Curve> own_ends = new Geom_TrimmedCurve(curve, first, last);
    builder.UpdateEdge(edge, own_ends, location, BRep_Tool::Tolerance(edge));
  }
  std::vector<Shape::NamedFace> named;
  for (int f = 0; f < body.face_count(); ++f) {
    named.push_back({copy.ModifiedShape(body.face(f)), body.face_names(f)});
  }
  return std::make_shared<Shape>(own, named);
}

// A plate standing askew, its rounded end moved out: the end face with the
// two roundings beside it, which only touch the sides that stay, and the
// other way the sides alone, slid along themselves, which touch the
// roundings that stay (mitcad#6194: "a vertex of a moved face leaves its
// edge" and "a vertex of the moved faces has no place on the moved
// surfaces"). `bounded`: each edge holds a curve that ends where the edge
// ends, as the edges the face merge after a boolean makes of several do.
void check_rounded_end_and_sides_slid(bool bounded) {
  const Region outline = rounded_rectangle(30, 20, 20, 12, 3);
  const double angle = 23.7 * kPi / 180.0;
  gp_Trsf askew;
  askew.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0.1, 0.2, 1.0)), angle);
  Affine map;
  for (int r = 0; r < 3; ++r) {
    for (int c = 0; c < 3; ++c) {
      map.linear[static_cast<std::size_t>(r)][static_cast<std::size_t>(c)] = askew.Value(r + 1, c + 1);
    }
  }
  ShapePtr plate = transform_shape(*extrude("F2", {outline}, 0, 7), map);
  if (bounded) {
    plate = with_bounded_curves(*plate);
  }
  const double before = volume_of(*plate);
  // The faces by where they lie on the plate as it was drawn: the end at
  // x = 50 with its two roundings, and the sides y = 8 and y = 32.
  std::vector<std::string> end;
  std::vector<std::string> sides;
  for (int f = 0; f < plate->face_count(); ++f) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(plate->face(f), props);
    const gp_Pnt at = props.CentreOfMass().Transformed(askew.Inverted());
    if (at.Z() < 1.0 || at.Z() > 6.0) {
      continue;
    }
    if (at.X() > 47.0) {
      end.push_back(plate->face_names(f).front());
    } else if (std::abs(at.X() - 30.0) < 1.0) {
      sides.push_back(plate->face_names(f).front());
    }
  }
  CHECK(end.size() == 3);
  CHECK(sides.size() == 2);
  if (end.size() != 3 || sides.size() != 2) {
    return;
  }
  gp_Trsf out;
  out.SetTranslation(gp_Vec(10, 0, 0).Transformed(askew));
  const ShapePtr longer = move_faces_rigidly("F3", *plate, end, out);
  CHECK(BRepCheck_Analyzer(longer->occt()).IsValid());
  CHECK(longer->face_count() == plate->face_count());
  CHECK_NEAR_TOL(volume_of(*longer), before + 10.0 * 24.0 * 7.0, 1e-5);
  const ShapePtr same = move_faces_rigidly("F3", *plate, sides, out);
  CHECK(BRepCheck_Analyzer(same->occt()).IsValid());
  CHECK(same->face_count() == plate->face_count());
  CHECK_NEAR_TOL(volume_of(*same), before, 1e-5);
  // Every edge lies within the ends of its curve, also where it grew.
  for (const ShapePtr& body : {longer, same}) {
    for (int e = 0; e < body->edge_count(); ++e) {
      double first = 0.0, last = 0.0;
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(TopoDS::Edge(body->edge(e)), first, last);
      CHECK(!curve.IsNull());
      if (!curve.IsNull() && !curve->IsPeriodic()) {
        CHECK(first >= curve->FirstParameter() - 1e-9);
        CHECK(last <= curve->LastParameter() + 1e-9);
      }
    }
  }
}

void test_rounded_end_and_sides_slid() { check_rounded_end_and_sides_slid(false); }

void test_rounded_end_and_sides_with_bounded_curves_slid() { check_rounded_end_and_sides_slid(true); }

// Turned on the block about an upright axis beside it, and tilted about a
// level axis through its middle: in one step as in small ones.
void test_filleted_boss_turned() {
  const Boss boss = filleted_boss();
  CHECK(boss.faces.size() == 17);
  if (boss.faces.size() != 17) {
    return;
  }
  const double before = volume_of(*boss.body);
  const gp_Ax1 upright(gp_Pnt(30, 5, 10), gp_Dir(0, 0, 1));
  gp_Trsf step;
  step.SetRotation(upright, 6.0 * kPi / 180.0);
  gp_Trsf whole;
  whole.SetRotation(upright, 30.0 * kPi / 180.0);
  const ShapePtr staged = moved_in_steps(boss, step, 5);
  const ShapePtr once = moved_in_steps(boss, whole, 1);
  check_boss_moved(boss, *staged);
  check_boss_moved(boss, *once);
  CHECK_NEAR(volume_of(*once), before);
  CHECK_NEAR(volume_of(*staged), before);
  check_same_box(box_of_faces(*once, boss.faces), box_of_faces(*staged, boss.faces));
  // The boss's top, about (30, 20), turned 30 degrees about (30, 5).
  const std::string top = face_name("F4", "end", rounded_rectangle(30, 20, 8, 5, 2).name);
  for (int f = 0; f < once->face_count(); ++f) {
    if (has_name(once->face_names(f), top)) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(once->face(f), props);
      CHECK_NEAR_TOL(props.CentreOfMass().X(), 30.0 - 15.0 * std::sin(kPi / 6.0), 1e-6);
      CHECK_NEAR_TOL(props.CentreOfMass().Y(), 5.0 + 15.0 * std::cos(kPi / 6.0), 1e-6);
      CHECK_NEAR_TOL(props.CentreOfMass().Z(), 20.0, 1e-6);
    }
  }

  const gp_Ax1 level(gp_Pnt(30, 20, 15), gp_Dir(1, 0, 0));
  gp_Trsf tiltStep;
  tiltStep.SetRotation(level, 7.0 * kPi / 180.0);
  gp_Trsf tilt;
  tilt.SetRotation(level, 35.0 * kPi / 180.0);
  const ShapePtr tiltedStaged = moved_in_steps(boss, tiltStep, 5);
  const ShapePtr tilted = moved_in_steps(boss, tilt, 1);
  check_boss_moved(boss, *tiltedStaged);
  check_boss_moved(boss, *tilted);
  CHECK_NEAR(volume_of(*tilted), volume_of(*tiltedStaged));
  check_same_box(box_of_faces(*tilted, boss.faces), box_of_faces(*tiltedStaged, boss.faces));
}

// Moved over the side of the block (mitcad#2632): 20 along y takes the
// foot (y 15..25) 5 past the block's side at y = 40. The block's top would
// have to hold the foot past its own edge, which the faces' rebuild cannot
// do (it refused, "the moved faces would reach past the edge of a face
// around them"): the boss moves whole and overhangs the side, one valid
// solid of the same volume, every face of the boss there once, the
// overhang's underside a step face. 40 along y takes it off the block:
// refused, as nothing would hold it.
void test_filleted_boss_moved_off_its_block() {
  const Boss boss = filleted_boss();
  CHECK(boss.faces.size() == 17);
  if (boss.faces.size() != 17) {
    return;
  }
  gp_Trsf motion;
  motion.SetTranslation(gp_Vec(0, 20, 0));
  const ShapePtr moved = move_faces_rigidly("F6", *boss.body, boss.faces, motion);
  CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
  CHECK(solids_in(*moved) == 1);
  CHECK_NEAR(volume_of(*moved), volume_of(*boss.body));
  for (const std::string& name : boss.faces) {
    CHECK(faces_named(*moved, name) == 1);
  }
  CHECK(faces_named(*moved, end_cap("F2", 1)) == 1);
  CHECK(faces_named_from(*moved, "F6:step(") == 1);
  CHECK(moved->face_count() == boss.body->face_count() + 1);
  Bnd_Box expected = box_of_faces(*boss.body, boss.faces);
  expected = expected.Transformed(motion);
  check_same_box(box_of_faces(*moved, boss.faces), expected);
  gp_Trsf off;
  off.SetTranslation(gp_Vec(0, 40, 0));
  CHECK(throws_with([&] { move_faces_rigidly("F6", *boss.body, boss.faces, off); },
                    "would no longer meet the rest of the body"));
}

// A raised block on a base (mitcad#2548, GitHub mitcad/Mitcad#731): the
// base x 0..60, y 0..40, z 0..10; the block x 10..30, y 15..25, z 10..25
// joined on its top. Its end at x = 10 faces the base's side at x = 0.
struct Step {
  ShapePtr body;
  std::string end;  // the block's end at x = 10
  std::string side; // the base's side at x = 0
  std::string far;  // the base's side at x = 60
};

// The name of the face of `shape` that lies in the plane x = `x` and
// reaches z = `z`.
std::string face_at_x(const Shape& shape, double x, double z) {
  for (int f = 0; f < shape.face_count(); ++f) {
    double x0, y0, z0, x1, y1, z1;
    box_of(shape.face(f)).Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(x0 - x) < 1e-6 && std::abs(x1 - x) < 1e-6 && z0 <= z + 1e-6 && z1 >= z - 1e-6 &&
        !shape.face_names(f).empty()) {
      return shape.face_names(f).front();
    }
  }
  return {};
}

std::optional<Step> step_body() {
  const ShapePtr base = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 10);
  const ShapePtr block = extrude("F4", {rectangle(5, 10, 15, 20, 10)}, 10, 25);
  const BooleanResult joined = boolean(BooleanOp::Join, {base.get()}, *block);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return std::nullopt;
  }
  Step step;
  step.body = joined.pieces.front().shape;
  step.end = face_at_x(*step.body, 10.0, 20.0);
  step.side = face_at_x(*step.body, 0.0, 5.0);
  step.far = face_at_x(*step.body, 60.0, 5.0);
  CHECK(!step.end.empty() && !step.side.empty() && !step.far.empty());
  if (step.end.empty() || step.side.empty() || step.far.empty()) {
    return std::nullopt;
  }
  return step;
}

// The block `length` long along x from its far end at x = 30: one valid
// solid of the base's and the block's volumes, the block's end named and
// at x = 30 - length, the base's far side as it was. Past the base's side
// (length > 30), the overhang's underside is a step face of its own.
void check_step(const Step& step, const Shape& moved, double length, const std::string& feature) {
  CHECK(BRepCheck_Analyzer(moved.occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(moved.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  CHECK_NEAR(volume_of(moved), 60.0 * 40.0 * 10.0 + length * 10.0 * 15.0);
  CHECK(faces_named(moved, step.end) == 1);
  CHECK(faces_named(moved, step.side) == 1);
  CHECK(faces_named(moved, step.far) == 1);
  for (int f = 0; f < moved.face_count(); ++f) {
    double x0, y0, z0, x1, y1, z1;
    box_of(moved.face(f)).Get(x0, y0, z0, x1, y1, z1);
    if (has_name(moved.face_names(f), step.end)) {
      CHECK_NEAR_TOL(x0, 30.0 - length, 1e-9);
      CHECK_NEAR_TOL(x1, 30.0 - length, 1e-9);
      CHECK_NEAR_TOL(z1, 25.0, 1e-9);
    }
    if (has_name(moved.face_names(f), step.far)) {
      CHECK_NEAR_TOL(x0, 60.0, 1e-9);
      CHECK_NEAR_TOL(x1, 60.0, 1e-9);
      CHECK_NEAR_TOL(z0, 0.0, 1e-9);
      CHECK_NEAR_TOL(z1, 10.0, 1e-9);
      CHECK_NEAR_TOL(y1 - y0, 40.0, 1e-9);
    }
  }
  const std::string underside = face_name(feature, "step", step.end);
  CHECK(faces_named(moved, underside) == (length > 30.0 + 1e-6 ? 1 : 0));
}

// The block's end moved along -x up to the base's side and past it
// (mitcad#2548): short of the side the faces' rebuild keeps the body's
// faces; flush with it and past it the base's top loses its boundary there,
// and the region the end sweeps is added. A distance within 1e-6 mm of
// flush, either way, ends flush (the design's own coordinates rounded in
// their last digits).
void test_end_moved_across_a_step() {
  const std::optional<Step> step = step_body();
  if (!step) {
    return;
  }
  const auto moved = [&](double dx) { return move_faces_rigidly("F6", *step->body, {step->end}, translation(dx, 0, 0)); };
  check_step(*step, *moved(-9.999), 29.999, "F6");
  check_step(*step, *moved(-10.0), 30.0, "F6");
  check_step(*step, *moved(-10.0000004), 30.0, "F6");
  check_step(*step, *moved(-9.9999996), 30.0, "F6");
  check_step(*step, *moved(-10.001), 30.001, "F6");
  check_step(*step, *moved(-14.0), 34.0, "F6");
  // Flush, the end and the base's side are one face holding both names.
  const ShapePtr flush = moved(-10.0);
  for (int f = 0; f < flush->face_count(); ++f) {
    if (has_name(flush->face_names(f), step->end)) {
      CHECK(has_name(flush->face_names(f), step->side));
    }
  }
  // Back from the overhang to where it was: the original volume.
  const ShapePtr out = moved(-14.0);
  const ShapePtr back = move_faces_rigidly("F7", *out, {step->end}, translation(14.0, 0, 0));
  check_step(*step, *back, 20.0, "F7");
}

// Offset Face and Press Pull (Straight, Along the walls) of the same end by
// the same distances along its outward normal (mitcad#2548).
void test_end_offset_and_pulled_across_a_step() {
  const std::optional<Step> step = step_body();
  if (!step) {
    return;
  }
  for (const double distance : {9.999, 10.0, 10.0000004, 10.001, 14.0}) {
    const double length = std::abs(distance - 10.0) < 1e-6 ? 30.0 : 20.0 + distance;
    check_step(*step, *offset_faces("F6", *step->body, {step->end}, distance), length, "F6");
    for (const PressPullRun run : {PressPullRun::Straight, PressPullRun::Along}) {
      PressPullSpec spec;
      spec.feature = "F6";
      spec.faces = {step->end};
      spec.run = run;
      spec.distance = distance;
      const ShapePtr pulled = press_pull(*step->body, spec);
      CHECK(BRepCheck_Analyzer(pulled->occt()).IsValid());
      CHECK_NEAR(volume_of(*pulled), 60.0 * 40.0 * 10.0 + length * 10.0 * 15.0);
      double x0, y0, z0, x1, y1, z1;
      box_of(pulled->occt()).Get(x0, y0, z0, x1, y1, z1);
      CHECK_NEAR_TOL(x0, std::min(0.0, 30.0 - length), 1e-9);
      CHECK_NEAR_TOL(x1, 60.0, 1e-9);
    }
  }
}

// mitcad#2742 (GitHub mitcad/Mitcad#817): a rib joined to a curved wall
// and the flat base the wall rises from, its free end moved into the wall.
//
// The wall and base: on the XY plane a flat base x 2..8, y 0..0.5, and a
// quarter ring about (2, 2.5) between the radii 2 and 2.5 from the base up
// to y = 2.5, extruded z 0..12. The rib: z 5.8..6.2, on the base's top
// (y = 0.5) up to y = 2.2, from its free end at x = 5 to the inner side of
// the wall (to the arc of radius 2, as an extrusion up to the next face
// ends it), the arc meeting the base's top tangentially.
constexpr double kWallX = 2.0;     // the ring's centre
constexpr double kWallY = 2.5;
constexpr double kInner = 2.0;     // the ring's radii
constexpr double kOuter = 2.5;
constexpr double kBaseTop = 0.5;
constexpr double kRibTop = 2.2;
constexpr double kRibEnd = 5.0;    // the rib's free end, x
constexpr double kRibLow = 5.8;    // the rib's sides, z
constexpr double kRibHigh = 6.2;
constexpr double kWallLength = 12.0;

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
  s.center = gp_Pnt2d(kWallX, kWallY);
  s.radius = radius;
  s.start_angle = from;
  s.end_angle = to;
  s.start = gp_Pnt2d(kWallX + radius * std::cos(from), kWallY + radius * std::sin(from));
  s.end = gp_Pnt2d(kWallX + radius * std::cos(to), kWallY + radius * std::sin(to));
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

// The x of the wall's inner side at height y (on its arc).
double inner_side(double y) {
  const double t = y - kWallY;
  return kWallX - std::sqrt(kInner * kInner - t * t);
}

// The rib's section between the wall's inner side and x = `end`: the
// region x >= inner_side(y), x <= end, y from the base's top to the rib's
// top (the integral of end - inner_side(y) where that is positive).
double rib_section(double end) {
  const double r2 = kInner * kInner;
  const auto antiderivative = [r2](double y) {
    const double t = y - kWallY;
    return 0.5 * (t * std::sqrt(std::max(0.0, r2 - t * t)) +
                  r2 * std::asin(std::max(-1.0, std::min(1.0, t / kInner))));
  };
  double low = kBaseTop;
  if (end < kWallX) {
    const double d = kWallX - end;
    low = std::max(low, kWallY - std::sqrt(r2 - d * d));
  }
  return (end - kWallX) * (kRibTop - low) + antiderivative(kRibTop) - antiderivative(low);
}

// The wall and base without the rib: the base 6 x 0.5 and the quarter ring.
double wall_volume() {
  return kWallLength * (6.0 * kBaseTop + 0.25 * kPi * (kOuter * kOuter - kInner * kInner));
}

struct RibOnWall {
  ShapePtr body;
  std::string end;   // the rib's free end, x = kRibEnd
  std::string inner; // the wall's inner side
  std::string outer; // the wall's outer side
  std::string top;   // the base's top
};

std::optional<RibOnWall> rib_on_wall() {
  // c1 the base's underside, c2 its end, c3 its top, c4 the wall's inner
  // arc, c5 the wall's top, c6 its outer arc.
  const Region wall = loop_region(
      {loop_line(1, 6, 0, kWallX, 0.0, 8.0, 0.0), loop_line(1, 6, 1, 8.0, 0.0, 8.0, kBaseTop),
       loop_line(1, 6, 2, 8.0, kBaseTop, kWallX, kBaseTop), loop_arc(1, 6, 3, kInner, kPi, 1.5 * kPi),
       loop_line(1, 6, 4, kWallX - kInner, kWallY, kWallX - kOuter, kWallY),
       loop_arc(1, 6, 5, kOuter, kPi, 1.5 * kPi)});
  const ShapePtr base = extrude("F2", {wall}, 0.0, kWallLength);
  // c11 the rib's underside on the base's top, c12 its free end, c13 its
  // top, c14 the arc where it meets the wall.
  const double meets = inner_side(kRibTop);
  const double from = kPi + std::atan2(kWallY - kRibTop, kWallX - meets);
  const Region rib = loop_region(
      {loop_line(11, 4, 0, kWallX, kBaseTop, kRibEnd, kBaseTop),
       loop_line(11, 4, 1, kRibEnd, kBaseTop, kRibEnd, kRibTop),
       loop_line(11, 4, 2, kRibEnd, kRibTop, meets, kRibTop), loop_arc(11, 4, 3, kInner, from, 1.5 * kPi)});
  const ShapePtr ribbed = extrude("F4", {rib}, kRibLow, kRibHigh);
  const BooleanResult joined = boolean(BooleanOp::Join, {base.get()}, *ribbed);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return std::nullopt;
  }
  RibOnWall result;
  result.body = joined.pieces.front().shape;
  result.end = face_name("F4", "side", loop_segment(11, 4, 1));
  result.inner = face_name("F2", "side", loop_segment(1, 6, 3));
  result.outer = face_name("F2", "side", loop_segment(1, 6, 5));
  result.top = face_name("F2", "side", loop_segment(1, 6, 2));
  CHECK(faces_named(*result.body, result.end) == 1);
  CHECK_NEAR(volume_of(*result.body),
             wall_volume() + (kRibHigh - kRibLow) * rib_section(kRibEnd));
  return result;
}

bool inside(const Shape& shape, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), gp_Pnt(x, y, z), 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

// The rib's end where it was moved to (`end`, x): one valid solid, the wall
// and the base whole beside the rib and within its foot, the rib cut back to
// `end` where it reaches past it, the end at x = `end` by its name, the
// wall's sides and the base's top by theirs.
void check_rib_trimmed(const RibOnWall& rib, const Shape& moved, double end) {
  CHECK(BRepCheck_Analyzer(moved.occt()).IsValid());
  CHECK(solids_in(moved) == 1);
  CHECK_NEAR(volume_of(moved), wall_volume() + (kRibHigh - kRibLow) * rib_section(end));
  const double mid = 0.5 * (kRibLow + kRibHigh);
  // The wall within the rib's foot, low down where the end passed into it
  // and through it: material, not a slot.
  CHECK(inside(moved, 1.2, 0.3, mid));
  CHECK(inside(moved, 0.9, 0.6, mid));
  CHECK(inside(moved, 0.55, 1.0, mid));
  // The base under the rib, and the wall beside the rib.
  CHECK(inside(moved, 4.0, 0.25, mid));
  CHECK(inside(moved, 1.2, 0.3, 3.0));
  // The rib past its new end is gone; before it, where the wall's inner
  // side lies short of the end, it stays.
  const double gone = 0.5 * (end + kRibEnd);
  CHECK(!inside(moved, gone, 1.5, mid));
  CHECK(!inside(moved, gone, 0.6, mid));
  CHECK(inside(moved, 0.5 * (inner_side(2.0) + end), 2.0, mid));
  CHECK(faces_named(moved, rib.inner) == 1);
  CHECK(faces_named(moved, rib.outer) == 1);
  CHECK(faces_named(moved, rib.top) == 1);
  CHECK(faces_named(moved, rib.end) == 1);
  for (int f = 0; f < moved.face_count(); ++f) {
    if (has_name(moved.face_names(f), rib.end)) {
      double x0, y0, z0, x1, y1, z1;
      box_of(moved.face(f)).Get(x0, y0, z0, x1, y1, z1);
      CHECK_NEAR_TOL(x0, end, 1e-7);
      CHECK_NEAR_TOL(x1, end, 1e-7);
      CHECK_NEAR_TOL(y1, kRibTop, 1e-7);
    }
  }
}

// Move Face (Free Move along -x) and Offset Face (by the signed distance
// along the end's normal) of the rib's end: 4.2 into the wall (to x = 0.8,
// the end inside the wall's thickness near the base) and 4.7 (to x = 0.3,
// through the wall's outer side near the base, as reported). The rib ends
// at the wall where the end passes into it; before mitcad#2742 the region
// the end swept was cut whole and took a slot out of the wall.
void test_rib_end_moved_into_a_curved_wall() {
  const std::optional<RibOnWall> rib = rib_on_wall();
  if (!rib) {
    return;
  }
  for (const double distance : {4.2, 4.7}) {
    std::printf("move faces: a rib's end %g into the curved wall it joins\n", distance);
    const double end = kRibEnd - distance;
    check_rib_trimmed(*rib, *move_faces_rigidly("F6", *rib->body, {rib->end}, translation(-distance, 0, 0)), end);
    check_rib_trimmed(*rib, *offset_faces("F6", *rib->body, {rib->end}, -distance), end);
  }
  // Short of the wall the end moves as before.
  check_rib_trimmed(*rib, *move_faces_rigidly("F6", *rib->body, {rib->end}, translation(-1.0, 0, 0)),
                    kRibEnd - 1.0);
}

// mitcad#5887 (GitHub mitcad/Mitcad#1833): a boss standing on a concave
// curved face, moved whole over the flat beside it, which lies lower.
//
// The wall and base of the rib's case above (the base x 2..8, y 0..0.5, the
// quarter ring about (2, 2.5) between the radii 2 and 2.5, z 0..12), and on
// the ring's inner side a round boss as an extrusion up to the next face
// makes it: a circle of radius 0.3 about x = 1, z = 6 on the plane y = 3,
// extruded down (-y) 2.5 to y = 0.5 with a taper of 2 degrees (widening
// downwards), its end inside the ring's material, joined. The ring's inner
// side runs from y = 1.06 to 0.60 under the boss's foot.
constexpr double kBossTaper = 2.0 * kPi / 180.0;

ShapePtr curved_wall() {
  const Region wall = loop_region(
      {loop_line(1, 6, 0, kWallX, 0.0, 8.0, 0.0), loop_line(1, 6, 1, 8.0, 0.0, 8.0, kBaseTop),
       loop_line(1, 6, 2, 8.0, kBaseTop, kWallX, kBaseTop), loop_arc(1, 6, 3, kInner, kPi, 1.5 * kPi),
       loop_line(1, 6, 4, kWallX - kInner, kWallY, kWallX - kOuter, kWallY),
       loop_arc(1, 6, 5, kOuter, kPi, 1.5 * kPi)});
  return extrude("F2", {wall}, 0.0, kWallLength);
}

// A round feature on the curved wall: `outline` (in x, z) extruded down
// (-y) from y = `from` by `distance` with `taper`, joined to the wall or cut
// from it. Null when that does not give one body.
ShapePtr on_curved_wall(const Shape& wall, const std::string& feature, const Region& outline, double from,
                        double distance, double taper, BooleanOp op) {
  ExtrudeFeatureSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(0, from, 0);
  spec.frame.x_axis = gp_Dir(1, 0, 0);
  spec.frame.y_axis = gp_Dir(0, 0, 1);
  spec.direction = gp_Dir(0, -1, 0);
  spec.regions = {outline};
  spec.side1.distance = distance;
  spec.side1.taper = taper;
  const ShapePtr tool = extrude_feature(spec);
  const BooleanResult result = boolean(op, {&wall}, *tool);
  CHECK(result.pieces.size() == 1);
  if (result.pieces.size() != 1) {
    return nullptr;
  }
  return result.pieces.front().shape;
}

// The names of the faces of `body` whose boxes lie within the given box.
std::vector<std::string> faces_within(const Shape& body, double x0, double y0, double x1, double y1) {
  std::vector<std::string> names;
  for (int f = 0; f < body.face_count(); ++f) {
    double a0, b0, c0, a1, b1, c1;
    box_of(body.face(f)).Get(a0, b0, c0, a1, b1, c1);
    if (a0 > x0 && b0 > y0 && a1 < x1 && b1 < y1 && !body.face_names(f).empty()) {
      names.push_back(body.face_names(f).front());
    }
  }
  return names;
}

int shells_in(const Shape& shape) {
  int shells = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SHELL); s.More(); s.Next()) {
    ++shells;
  }
  return shells;
}

// The boss's wall and top moved 1.6 along +x, its foot (x 2.21..2.99) over
// the flat base, whose top (y = 0.5) lies below the moved foot (from y =
// 0.60 up): the boss no longer touches the body, which was refused ("would
// no longer meet the rest of the body"). Its tapered wall now runs on down
// to the base's top, as an extrusion up to the next face ends it: one valid
// solid, the wall and base plus the cone frustum from y = 3 down to 0.5, the
// boss's wall and top found by their names, the wall reaching y = 0.5, the
// ring's inner side whole again where the boss stood. Along the ring's axis
// (z) and towards the wall (-x, the foot sinking into the ring) the boss
// moves as before; carried past the end of the body (z + 20) it would meet
// no face of it: refused as before.
void test_boss_moved_off_a_curved_face() {
  const ShapePtr wall = curved_wall();
  const ShapePtr body = on_curved_wall(*wall, "F4", circle(11, 1.0, 6.0, 0.3), 3.0, 2.5, kBossTaper, BooleanOp::Join);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  // The boss's wall and top: the faces reaching above the ring's top (y =
  // 2.5).
  std::vector<std::string> boss;
  for (int f = 0; f < body->face_count(); ++f) {
    double x0, y0, z0, x1, y1, z1;
    box_of(body->face(f)).Get(x0, y0, z0, x1, y1, z1);
    if (y1 > 2.75 && !body->face_names(f).empty()) {
      boss.push_back(body->face_names(f).front());
    }
  }
  CHECK(boss.size() == 2);
  if (boss.size() != 2) {
    return;
  }
  const std::string inner = face_name("F2", "side", loop_segment(1, 6, 3));
  const std::string flat = face_name("F2", "side", loop_segment(1, 6, 2));

  std::printf("move faces: a boss on a curved face moved onto the flat beside it\n");
  const ShapePtr moved = move_faces_rigidly("F7", *body, boss, translation(1.6, 0, 0));
  CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
  CHECK(solids_of(*moved) == 1);
  const double top_radius = 0.3;
  const double foot_radius = 0.3 + 2.5 * std::tan(kBossTaper);
  const double frustum =
      kPi * 2.5 / 3.0 * (top_radius * top_radius + top_radius * foot_radius + foot_radius * foot_radius);
  CHECK_NEAR(volume_of(*moved), wall_volume() + frustum);
  for (const std::string& name : boss) {
    CHECK(faces_named(*moved, name) == 1);
  }
  CHECK(faces_named(*moved, inner) == 1);
  CHECK(faces_named(*moved, flat) == 1);
  CHECK(faces_named_from(*moved, "F7:step(") == 0);
  for (int f = 0; f < moved->face_count(); ++f) {
    double x0, y0, z0, x1, y1, z1;
    box_of(moved->face(f)).Get(x0, y0, z0, x1, y1, z1);
    if (has_name(moved->face_names(f), boss.front()) || has_name(moved->face_names(f), boss.back())) {
      CHECK_NEAR_TOL(y1, 3.0, 1e-7);
      CHECK_NEAR_TOL(0.5 * (x0 + x1), 2.6, 1e-7);
      CHECK_NEAR_TOL(0.5 * (z0 + z1), 6.0, 1e-7);
      if (y0 < 2.9) {
        // The wall, down to the base's top.
        CHECK_NEAR_TOL(y0, kBaseTop, 1e-7);
      }
    }
  }
  CHECK(inside(*moved, 2.6, 0.55, 6.0));
  CHECK(inside(*moved, 2.6, 2.9, 6.0));
  CHECK(!inside(*moved, 1.0, 1.5, 6.0));
  CHECK(inside(*moved, 1.0, 0.6, 6.0));

  std::printf("move faces: a boss on a curved face moved along it\n");
  const ShapePtr along = move_faces_rigidly("F7", *body, boss, translation(0, 0, 2.0));
  CHECK(BRepCheck_Analyzer(along->occt()).IsValid());
  CHECK(solids_of(*along) == 1);
  CHECK_NEAR(volume_of(*along), volume_of(*body));
  CHECK(along->face_count() == body->face_count());
  for (const std::string& name : boss) {
    CHECK(faces_named(*along, name) == 1);
  }

  std::printf("move faces: a boss on a curved face moved towards the wall\n");
  const ShapePtr sunk = move_faces_rigidly("F7", *body, boss, translation(-0.3, 0, 0));
  CHECK(BRepCheck_Analyzer(sunk->occt()).IsValid());
  CHECK(solids_of(*sunk) == 1);
  for (const std::string& name : boss) {
    CHECK(faces_named(*sunk, name) == 1);
  }

  CHECK(throws_with([&] { move_faces_rigidly("F7", *body, boss, translation(0, 0, 20.0)); },
                    "would no longer meet the rest of the body"));
  CHECK(throws_with([&] { move_faces_rigidly("F7", *body, boss, translation(8.0, 0, 0)); },
                    "would no longer meet the rest of the body"));
}

// A round pocket of radius 0.2 in the base's top beside the curved wall (x
// 2.6, z 6, its floor at y = 0.2), its wall and floor moved 1.2 along -x,
// across the edge where the base's top meets the ring's inner side, under
// that side (x 1.2..1.6), which lies higher (from y = 0.54 up) than the
// pocket's opening as it was (y = 0.5): moved as it was, the pocket closed
// inside the body as a hollow. Its wall now runs on up to the ring's inner
// side, so that the pocket opens there: one valid solid with no hollow
// inside, the pocket's wall and floor found by their names, the floor
// where it was moved to (y = 0.2), the base under it and the base's top
// whole again where the pocket was.
void test_pocket_moved_under_a_curved_face() {
  const ShapePtr wall = curved_wall();
  const ShapePtr body = on_curved_wall(*wall, "F5", circle(21, 2.6, 6.0, 0.2), 0.8, 0.6, 0.0, BooleanOp::Cut);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::vector<std::string> names = faces_within(*body, 2.3, 0.1, 2.9, 0.55);
  CHECK(names.size() == 2);
  if (names.size() != 2) {
    return;
  }
  std::printf("move faces: a pocket moved under a curved face that lies higher\n");
  const ShapePtr moved = move_faces_rigidly("F7", *body, names, translation(-1.2, 0, 0));
  CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
  CHECK(solids_of(*moved) == 1);
  CHECK(shells_in(*moved) == 1);
  for (const std::string& name : names) {
    CHECK(faces_named(*moved, name) == 1);
  }
  CHECK(moved->face_count() == wall->face_count() + 2);
  // Open from the floor up to the ring's inner side (y = 0.59 at x = 1.4).
  CHECK(!inside(*moved, 1.4, 0.35, 6.0));
  CHECK(!inside(*moved, 1.4, 0.55, 6.0));
  CHECK(inside(*moved, 1.4, 0.13, 6.0));
  CHECK(inside(*moved, 2.6, 0.35, 6.0));
  CHECK(volume_of(*moved) < wall_volume() - kPi * 0.04 * 0.3);
}

// mitcad#5934: the cases mitcad#5887 left out.

// The names of the faces of `body` that carry a name beginning with
// `prefix` (each face's first such name).
std::vector<std::string> names_from(const Shape& body, const std::string& prefix) {
  std::vector<std::string> names;
  for (int f = 0; f < body.face_count(); ++f) {
    for (const std::string& name : body.face_names(f)) {
      if (name.rfind(prefix, 0) == 0) {
        names.push_back(name);
        break;
      }
    }
  }
  return names;
}

// A moved pocket never leaves a closed void. A round dimple, the ball of
// radius 2 about (30, 20, 10) cut from the plate 60 x 40 x 10 (a
// hemisphere, its spherical face the only face of the pocket), moved 1
// down: the ball, continued whole (a sphere continues as itself), still
// reaches above the plate's top, so the pocket opens there: one valid solid
// with no hollow, the cap of the ball below the top (height 3, 9 pi) cut
// away. Moved 5 down the ball (z 3..7) lies wholly inside the plate: no
// continuation can open it, and the move is refused with its reason (the
// plate was kept with the hollow sealed inside it).
void test_pocket_sealed_inside_the_body() {
  const ShapePtr plate = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 10);
  PrimitiveSpec spec;
  spec.feature = "F3";
  spec.frame.origin = gp_Pnt(30, 20, 10);
  spec.kind = PrimitiveKind::Sphere;
  spec.a = 2.0;
  const ShapePtr ball = primitive(spec);
  const BooleanResult cut = boolean(BooleanOp::Cut, {plate.get()}, *ball);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = cut.pieces.front().shape;
  const std::vector<std::string> names = names_from(*body, "F3:");
  CHECK(names.size() == 1);
  if (names.size() != 1) {
    return;
  }
  CHECK_NEAR(volume_of(*body), 24000.0 - 16.0 * kPi / 3.0);

  std::printf("move faces: a round dimple moved 1 down, still reaching the top\n");
  const ShapePtr deeper = move_faces_rigidly("F7", *body, names, translation(0, 0, -1));
  CHECK(BRepCheck_Analyzer(deeper->occt()).IsValid());
  CHECK(solids_of(*deeper) == 1);
  CHECK(shells_in(*deeper) == 1);
  CHECK(faces_named(*deeper, names.front()) == 1);
  CHECK_NEAR_TOL(volume_of(*deeper), 24000.0 - 9.0 * kPi, 1e-6);
  CHECK(!inside(*deeper, 30, 20, 9.5));
  CHECK(!inside(*deeper, 30, 20, 7.2));
  CHECK(inside(*deeper, 30, 20, 6.8));

  std::printf("move faces: a round dimple moved 5 down, wholly inside the plate\n");
  CHECK(throws_with([&] { move_faces_rigidly("F7", *body, names, translation(0, 0, -5)); },
                    "the moved pocket would close inside the body"));
}

// A boss whose continued walls meet the body over part of its foot only is
// joined there, the part past the body's edge ending where the faces its
// walls meet, continued, end it (the overhang's underside, a step face).
//
// The round boss of radius 5 about (30, 20) on the plate 60 x 40 x 10 (z
// 10..30), moved 30 along x and lifted 2: its foot (z 12) floats over the
// plate with half of it past the plate's side at x = 60. Its wall now runs
// down to the plate's top (z 10) all round: one valid solid, the plate and
// the cylinder z 10..32 about (60, 20), the half past the side ending on
// the plate's top's plane. Moved 60 along x the wall meets no face of the
// plate: refused as before.
//
// The boss on the curved wall (mitcad#5887 above), moved 1.6 along x over
// the flat base and 6 along z, so that half of its foot hangs past the
// end of the body (z = 12): its wall runs down to the base's top (y = 0.5)
// all round, the half past the end ending on that top's plane. (Before,
// both were refused: the continued wall ran on past the body.)
void test_boss_moved_half_past_an_edge() {
  {
    const Region disc = circle(5, 30, 20, 5);
    const ShapePtr body = boss_on_plate(disc, 0.0, Rim::Sharp);
    CHECK(body != nullptr);
    if (!body) {
      return;
    }
    const std::vector<std::string> names = boss_faces(*body);
    CHECK(names.size() == 2);
    const std::string wall = face_name("F4", "side", "c5");
    std::printf("move faces: a round boss lifted and moved half over the plate's side\n");
    const ShapePtr moved = move_faces_rigidly("F7", *body, names, translation(30, 0, 2));
    CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
    CHECK(solids_of(*moved) == 1);
    CHECK(shells_in(*moved) == 1);
    CHECK_NEAR_TOL(volume_of(*moved), 24000.0 + kPi * 25.0 * 22.0, 1e-6);
    for (const std::string& name : names) {
      CHECK(faces_named(*moved, name) == 1);
    }
    CHECK(faces_named(*moved, end_cap("F2", 1)) == 1);
    CHECK(faces_named_from(*moved, "F7:step(") == 1);
    CHECK(moved->face_count() == body->face_count() + 1);
    double x0, y0, z0, x1, y1, z1;
    box_of(moved->occt()).Get(x0, y0, z0, x1, y1, z1);
    CHECK_NEAR_TOL(x0, 0.0, 1e-7);
    CHECK_NEAR_TOL(x1, 65.0, 1e-7);
    CHECK_NEAR_TOL(z0, 0.0, 1e-7);
    CHECK_NEAR_TOL(z1, 32.0, 1e-7);
    for (int f = 0; f < moved->face_count(); ++f) {
      if (has_name(moved->face_names(f), wall)) {
        box_of(moved->face(f)).Get(x0, y0, z0, x1, y1, z1);
        CHECK_NEAR_TOL(z0, 10.0, 1e-7);
        CHECK_NEAR_TOL(z1, 32.0, 1e-7);
      }
    }
    CHECK(inside(*moved, 58, 20, 11));
    CHECK(inside(*moved, 62, 20, 11));
    CHECK(!inside(*moved, 62, 20, 9));
    CHECK(inside(*moved, 58, 20, 9));
    CHECK(throws_with([&] { move_faces_rigidly("F7", *body, names, translation(60, 0, 2)); },
                      "would no longer meet the rest of the body"));
  }
  {
    const ShapePtr wall = curved_wall();
    const ShapePtr body =
        on_curved_wall(*wall, "F4", circle(11, 1.0, 6.0, 0.3), 3.0, 2.5, kBossTaper, BooleanOp::Join);
    CHECK(body != nullptr);
    if (!body) {
      return;
    }
    std::vector<std::string> boss;
    for (int f = 0; f < body->face_count(); ++f) {
      double x0, y0, z0, x1, y1, z1;
      box_of(body->face(f)).Get(x0, y0, z0, x1, y1, z1);
      if (y1 > 2.75 && !body->face_names(f).empty()) {
        boss.push_back(body->face_names(f).front());
      }
    }
    CHECK(boss.size() == 2);
    if (boss.size() != 2) {
      return;
    }
    std::printf("move faces: a boss on a curved face moved half past the end of the body\n");
    const ShapePtr moved = move_faces_rigidly("F7", *body, boss, translation(1.6, 0, 6.0));
    CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
    CHECK(solids_of(*moved) == 1);
    CHECK(shells_in(*moved) == 1);
    const double top_radius = 0.3;
    const double foot_radius = 0.3 + 2.5 * std::tan(kBossTaper);
    const double frustum =
        kPi * 2.5 / 3.0 * (top_radius * top_radius + top_radius * foot_radius + foot_radius * foot_radius);
    CHECK_NEAR(volume_of(*moved), wall_volume() + frustum);
    for (const std::string& name : boss) {
      CHECK(faces_named(*moved, name) == 1);
    }
    CHECK(faces_named_from(*moved, "F7:step(") == 1);
    CHECK(moved->face_count() == body->face_count() + 1);
    for (int f = 0; f < moved->face_count(); ++f) {
      double x0, y0, z0, x1, y1, z1;
      box_of(moved->face(f)).Get(x0, y0, z0, x1, y1, z1);
      if (has_name(moved->face_names(f), boss.front()) || has_name(moved->face_names(f), boss.back())) {
        CHECK_NEAR_TOL(y1, 3.0, 1e-7);
        CHECK_NEAR_TOL(0.5 * (z0 + z1), 12.0, 1e-7);
        if (y0 < 2.9) {
          CHECK_NEAR_TOL(y0, kBaseTop, 1e-7);
        }
      }
    }
    CHECK(inside(*moved, 2.6, 0.55, 11.8));
    CHECK(inside(*moved, 2.6, 0.55, 12.2));
    CHECK(!inside(*moved, 2.6, 0.45, 12.2));
    CHECK(inside(*moved, 2.6, 0.45, 11.8));
  }
}

// The box of the faces of `shape` carrying a name beginning with `prefix`.
Bnd_Box box_of_faces_from(const Shape& shape, const std::string& prefix) {
  Bnd_Box box;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.rfind(prefix, 0) == 0) {
        BRepBndLib::AddOptimal(shape.face(f), box, false, false);
        break;
      }
    }
  }
  return box;
}

// A boss with a rounded foot that floats free after the move (mitcad#5941).
// The rounding's faces, continued past their edges, would flare out with
// the face they met and bound no column: the boss is continued from its
// faces without the rounding, its wall down to the body, and its foot is
// rounded again where the wall meets the body, with the radius read from
// the rounding's face. (Before, the move was refused: "their rounded faces
// cannot be continued down to it".)
//
// The round boss on the plate (above), its foot rounded with radius 1 (a
// torus), lifted 2: one valid solid with no hollow, the cylinder now z 10..32
// (50 pi more than the body), the rounding again a ring of radius 1 at the
// plate's top (z 10..11, out to radius 6), carrying the rounding's name, the
// wall from z 11 up. The boss on the curved wall, its foot rounded with
// radius 0.1, carried 1.6 along x over the flat base (as in mitcad#5887's
// case, where the rounding's lowest point, y 0.57, stays above the base's
// top): its tapered wall runs down to the base's top (y = 0.5), rounded
// there with radius 0.1: the rounding's faces from y 0.5 up to about 0.6,
// material in the corner beside the wall's foot, none where the rounding's
// hollow is.
void test_rounded_foot_floating() {
  {
    const ShapePtr sharp = boss_on_plate(circle(5, 30, 20, 5), 0.0, Rim::Sharp);
    CHECK(sharp != nullptr);
    if (!sharp) {
      return;
    }
    const ShapePtr body = fillet("F6", *sharp, {edge(face_name("F4", "side", "c5"), end_cap("F2", 1))}, 1.0);
    CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
    const std::vector<std::string> names = boss_faces(*body);
    CHECK(names.size() == 3);
    const std::vector<std::string> rounding = names_from(*body, "F6:");
    CHECK(!rounding.empty());
    std::printf("move faces: a round boss with a rounded foot lifted off the plate\n");
    const ShapePtr moved = move_faces_rigidly("F7", *body, names, translation(0, 0, 2));
    CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
    CHECK(solids_of(*moved) == 1);
    CHECK(shells_in(*moved) == 1);
    CHECK_NEAR_TOL(volume_of(*moved), volume_of(*body) + kPi * 25.0 * 2.0, 1e-6);
    for (const std::string& name : names) {
      CHECK(faces_named(*moved, name) >= 1);
    }
    CHECK(faces_named(*moved, end_cap("F2", 1)) == 1);
    CHECK(faces_named_from(*moved, "F7:step(") == 0);
    double x0, y0, z0, x1, y1, z1;
    box_of_faces_from(*moved, "F6:").Get(x0, y0, z0, x1, y1, z1);
    CHECK(std::abs(z0 - 10.0) < 1e-4);
    CHECK(std::abs(z1 - 11.0) < 1e-4);
    CHECK(std::abs(x0 - 24.0) < 1e-4);
    CHECK(std::abs(x1 - 36.0) < 1e-4);
    const std::string wall = face_name("F4", "side", "c5");
    for (int f = 0; f < moved->face_count(); ++f) {
      if (has_name(moved->face_names(f), wall)) {
        box_of(moved->face(f)).Get(x0, y0, z0, x1, y1, z1);
        CHECK(std::abs(z0 - 11.0) < 1e-4);
        CHECK(std::abs(z1 - 32.0) < 1e-4);
      }
    }
    // The column under the old foot, the rounding's material and its hollow.
    CHECK(inside(*moved, 30, 20, 11));
    CHECK(inside(*moved, 35.1, 20, 10.05));
    CHECK(!inside(*moved, 35.9, 20, 10.9));
    CHECK(!inside(*moved, 35.5, 20, 12.5));
  }
  {
    const ShapePtr wall = curved_wall();
    const ShapePtr sharp =
        on_curved_wall(*wall, "F4", circle(11, 1.0, 6.0, 0.3), 3.0, 2.5, kBossTaper, BooleanOp::Join);
    CHECK(sharp != nullptr);
    if (!sharp) {
      return;
    }
    const std::string inner = face_name("F2", "side", loop_segment(1, 6, 3));
    const ShapePtr body = fillet("F6", *sharp, {edge(face_name("F4", "side", "c11"), inner)}, 0.1);
    CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
    std::vector<std::string> boss = names_from(*body, "F6:");
    CHECK(!boss.empty());
    for (int f = 0; f < body->face_count(); ++f) {
      double x0, y0, z0, x1, y1, z1;
      box_of(body->face(f)).Get(x0, y0, z0, x1, y1, z1);
      if (y1 > 2.75 && !body->face_names(f).empty()) {
        boss.push_back(body->face_names(f).front());
      }
    }
    CHECK(boss.size() >= 3);
    std::printf("move faces: a boss with a rounded foot carried off a curved face\n");
    const ShapePtr moved = move_faces_rigidly("F7", *body, boss, translation(1.6, 0, 0));
    CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
    CHECK(solids_of(*moved) == 1);
    CHECK(shells_in(*moved) == 1);
    for (const std::string& name : boss) {
      CHECK(faces_named(*moved, name) >= 1);
    }
    CHECK(faces_named(*moved, inner) == 1);
    CHECK(faces_named_from(*moved, "F7:step(") == 0);
    const double top_radius = 0.3;
    const double foot_radius = 0.3 + 2.5 * std::tan(kBossTaper);
    const double frustum =
        kPi * 2.5 / 3.0 * (top_radius * top_radius + top_radius * foot_radius + foot_radius * foot_radius);
    // The frustum down to the base's top and the ring of the rounding
    // (cross-section 0.01 (1 - pi / 4) round a radius of about 0.41).
    CHECK(volume_of(*moved) > wall_volume() + frustum);
    CHECK(volume_of(*moved) < wall_volume() + frustum + 0.01);
    double x0, y0, z0, x1, y1, z1;
    box_of_faces_from(*moved, "F6:").Get(x0, y0, z0, x1, y1, z1);
    CHECK(std::abs(y0 - kBaseTop) < 1e-4);
    CHECK(y1 > kBaseTop + 0.09 && y1 < kBaseTop + 0.11);
    CHECK(std::abs(0.5 * (x0 + x1) - 2.6) < 1e-4);
    CHECK(std::abs(0.5 * (z0 + z1) - 6.0) < 1e-4);
    // The column under the old foot, the rounding's material beside the
    // wall's foot (the wall there 0.387 from the axis) and its hollow.
    CHECK(inside(*moved, 2.6, 0.55, 6.0));
    CHECK(inside(*moved, 2.6 + foot_radius + 0.01, kBaseTop + 0.005, 6.0));
    CHECK(!inside(*moved, 2.6 + foot_radius + 0.09, kBaseTop + 0.09, 6.0));
    CHECK(!inside(*moved, 1.0, 1.5, 6.0));
  }
}

// A floating boss with rounded straight top edges (mitcad#5941). The
// roundings' cylinders, continued along their axes, would run as tubes
// across the whole space; the column is built from the boss's faces
// without them and the roundings are kept as they are.
//
// A boss 10 x 10 at (25..35, 15..25) on the plate, 20 high, its top rim
// rounded with radius 1 (four cylinders), lifted 2: one valid solid with no
// hollow, 200 more than the body (the square column z 10..12), every face
// of the boss there once by its name, its walls from the plate's top (z 10)
// up to the roundings (z 31), the top at z 32, no step face; the rounded
// edge's corner stays rounded. The round boss with its top rim rounded (a
// torus) lifted 2 the same way: 50 pi more.
void test_rounded_top_floating() {
  {
    const ShapePtr body = boss_on_plate(rectangle(5, 25, 15, 10, 10), 0.0, Rim::Rounded);
    CHECK(body != nullptr);
    if (!body) {
      return;
    }
    CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
    const std::vector<std::string> names = boss_faces(*body);
    CHECK(names.size() >= 9);
    std::printf("move faces: a square boss with rounded top edges lifted off the plate\n");
    const ShapePtr moved = move_faces_rigidly("F7", *body, names, translation(0, 0, 2));
    CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
    CHECK(solids_of(*moved) == 1);
    CHECK(shells_in(*moved) == 1);
    CHECK_NEAR_TOL(volume_of(*moved), volume_of(*body) + 200.0, 1e-6);
    for (const std::string& name : names) {
      CHECK(faces_named(*moved, name) == 1);
    }
    CHECK(faces_named(*moved, end_cap("F2", 1)) == 1);
    CHECK(faces_named_from(*moved, "F7:step(") == 0);
    CHECK(moved->face_count() == body->face_count());
    double x0, y0, z0, x1, y1, z1;
    box_of(moved->occt()).Get(x0, y0, z0, x1, y1, z1);
    CHECK(std::abs(z1 - 32.0) < 1e-4);
    for (int f = 0; f < moved->face_count(); ++f) {
      for (const std::string& name : names) {
        if (!has_name(moved->face_names(f), name)) {
          continue;
        }
        box_of(moved->face(f)).Get(x0, y0, z0, x1, y1, z1);
        if (z1 - z0 > 15.0) {
          // A wall, down to the plate's top.
          CHECK(std::abs(z0 - 10.0) < 1e-4);
          CHECK(std::abs(z1 - 31.0) < 1e-4);
        }
      }
    }
    CHECK(inside(*moved, 30, 20, 11));
    CHECK(inside(*moved, 30, 15.5, 31.5));
    CHECK(!inside(*moved, 30, 15.05, 31.95));
    CHECK(!inside(*moved, 34.95, 20, 31.95));
  }
  {
    const ShapePtr body = boss_on_plate(circle(5, 30, 20, 5), 0.0, Rim::Rounded);
    CHECK(body != nullptr);
    if (!body) {
      return;
    }
    const std::vector<std::string> names = boss_faces(*body);
    CHECK(names.size() == 3);
    std::printf("move faces: a round boss with a rounded top rim lifted off the plate\n");
    const ShapePtr moved = move_faces_rigidly("F7", *body, names, translation(0, 0, 2));
    CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
    CHECK(solids_of(*moved) == 1);
    CHECK(shells_in(*moved) == 1);
    CHECK_NEAR_TOL(volume_of(*moved), volume_of(*body) + kPi * 25.0 * 2.0, 1e-6);
    for (const std::string& name : names) {
      CHECK(faces_named(*moved, name) == 1);
    }
    CHECK(faces_named_from(*moved, "F7:step(") == 0);
    CHECK(inside(*moved, 30, 20, 11));
    CHECK(!inside(*moved, 34.95, 20, 31.95));
  }
}

} // namespace

void move_faces_tests() {
  guarded("test_rod_side_moved_sideways", test_rod_side_moved_sideways);
  guarded("test_block_faces_moved", test_block_faces_moved);
  guarded("test_boss_side_moved_on_a_block", test_boss_side_moved_on_a_block);
  guarded("test_moves_that_change_the_faces", test_moves_that_change_the_faces);
  guarded("test_filleted_boss_moved_past_its_corners", test_filleted_boss_moved_past_its_corners);
  guarded("test_rounded_end_and_sides_slid", test_rounded_end_and_sides_slid);
  guarded("test_rounded_end_and_sides_with_bounded_curves_slid",
          test_rounded_end_and_sides_with_bounded_curves_slid);
  guarded("test_filleted_boss_turned", test_filleted_boss_turned);
  guarded("test_filleted_boss_moved_off_its_block", test_filleted_boss_moved_off_its_block);
  guarded("test_end_moved_across_a_step", test_end_moved_across_a_step);
  guarded("test_end_offset_and_pulled_across_a_step", test_end_offset_and_pulled_across_a_step);
  guarded("test_round_boss_slides_along_its_plate", test_round_boss_slides_along_its_plate);
  guarded("test_eight_arc_boss_slides_along_its_plate", test_eight_arc_boss_slides_along_its_plate);
  guarded("test_boss_slid_off_its_plate", test_boss_slid_off_its_plate);
  guarded("test_pocket_moved_over_the_side", test_pocket_moved_over_the_side);
  guarded("test_arc_end_moved_out", test_arc_end_moved_out);
  guarded("test_single_wall_moved_off_its_plate", test_single_wall_moved_off_its_plate);
  guarded("test_rib_end_moved_into_a_curved_wall", test_rib_end_moved_into_a_curved_wall);
  guarded("test_boss_moved_off_a_curved_face", test_boss_moved_off_a_curved_face);
  guarded("test_pocket_moved_under_a_curved_face", test_pocket_moved_under_a_curved_face);
  guarded("test_pocket_sealed_inside_the_body", test_pocket_sealed_inside_the_body);
  guarded("test_boss_moved_half_past_an_edge", test_boss_moved_half_past_an_edge);
  guarded("test_rounded_foot_floating", test_rounded_foot_floating);
  guarded("test_rounded_top_floating", test_rounded_top_floating);
}

} // namespace test
