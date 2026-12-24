// SPDX-License-Identifier: MIT
// Drafts of a closed inner wall whose seam ends at a corner (mitcad#6375,
// the reported side milling cutter reduced): a disc of radius 50, 7 thick,
// with a round pocket of radius 35 down to z = 4 and 27 slots from the
// pocket out through the rim down to z = 5, as the teeth of the cutter
// leave them. The side plane of a slot does not go through the disc's axis
// (it leans 10 degrees against the radius), and the first slot's meets the
// pocket's wall on the wall's seam, so that the seam runs from z = 4 up to
// the corner of the wall, the slot's side and its floor. The slots and the
// pocket are of one feature, as the cutter's teeth are of the drafted wall's
// own features: taking features away does not take the corner away.
//
// The wall tilted, the corner turns round the axis (it stays on the slot's
// side plane), the seam does not. The geometry kernel's draft left the
// corner on the seam's line, and the draft was refused with "the draft
// produced an invalid shape". With the seam between two corners it builds.
//
// The volumes: the ring between the wall and the cone it becomes, less what
// of it lies in the slots (integrated here in closed form over the slots'
// strips).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepTools.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"
#include "../src/moved_seams.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 35.0;  // the pocket's radius
constexpr double kFloor = 4.0;  // the pocket's floor
constexpr double kSlot = 5.0;   // the slots' floor
constexpr double kTop = 7.0;    // the disc's top
constexpr double kWidth = 4.1;  // a slot's width
constexpr int kSlots = 27;      // 13.3 degrees apart: corners under 7 degrees apart
constexpr double kLean = 10.0 * kPi / 180.0; // the slots' lean against the radius

double volume_of(const Shape& shape) { return mass_properties(shape).volume; }

bool inside(const Shape& shape, double radius, double degrees, double z) {
  const double a = degrees * kPi / 180.0;
  BRepClass3d_SolidClassifier classifier(shape.occt(), gp_Pnt(radius * std::cos(a), radius * std::sin(a), z), 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

ShapePtr cut(const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(BooleanOp::Cut, {&target}, tool);
  if (result.pieces.size() != 1) {
    throw std::runtime_error("the cut gave " + std::to_string(result.pieces.size()) + " pieces");
  }
  return result.pieces.front().shape;
}

ShapePtr cylinder(const std::string& feature, double z, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(0, 0, z);
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

// The slot `k`: one side's plane through the wall at `k` times the pitch
// and `turned` on (with 0 the first on the wall's seam, at y = 0), leaning
// against the radius.
ShapePtr slot(int k, double turned) {
  const double turn = 2.0 * kPi * k / kSlots + turned;
  const double c = std::cos(turn + kLean);
  const double s = std::sin(turn + kLean);
  const gp_Pnt2d corner(kWall * std::cos(turn), kWall * std::sin(turn));
  const auto at = [&](double along, double across) {
    return gp_Pnt2d(corner.X() + along * c - across * s, corner.Y() + along * s + across * c);
  };
  const std::vector<gp_Pnt2d> points{at(-6, 0), at(25, 0), at(25, kWidth), at(-6, kWidth)};
  Loop loop;
  for (std::size_t i = 0; i < points.size(); ++i) {
    Segment line;
    line.name = "s" + std::to_string(k) + "x" + std::to_string(i);
    line.kind = SegmentKind::Line;
    line.start = points[i];
    line.end = points[(i + 1) % points.size()];
    loop.segments.push_back(line);
  }
  Region region;
  region.name = "r{s" + std::to_string(k) + "}";
  region.loops.push_back(loop);
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.regions = {region};
  spec.start = kSlot;
  spec.end = kTop + 1.0;
  return extrude(spec);
}

// The disc, of the wall's own feature too: a draft that fails then does not
// spend its time on taking another feature's faces away.
ShapePtr disc() {
  Segment rim;
  rim.name = "rim";
  rim.kind = SegmentKind::Circle;
  rim.radius = 50.0;
  Loop loop;
  loop.segments.push_back(rim);
  Region region;
  region.name = "r{rim}";
  region.loops.push_back(loop);
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = kTop;
  return extrude(spec);
}

// The disc with its pocket and the first `slots` slots, `turned` on.
ShapePtr made_cutter(int slots, double turned) {
  ShapePtr body = cut(*disc(), *cylinder("F2", kFloor, kWall, kTop));
  for (int k = 0; k < slots; ++k) {
    body = cut(*body, *slot(k, turned));
  }
  return body;
}

// The cutter, built once.
ShapePtr cutter() {
  static const ShapePtr body = made_cutter(kSlots, 0.0);
  return body;
}

// The body's one face on a cylinder of the wall's radius, or -1.
int wall_of(const Shape& body) {
  int found = -1;
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface surface(body.face(i));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - kWall) < 1.0e-6) {
      CHECK(found < 0);
      found = i;
    }
  }
  return found;
}

// The most faces that meet at an end of the face's seam (two on a plain
// rim), 0 without a seam.
std::size_t faces_at_seam_ends(const Shape& body, int face) {
  std::size_t most = 0;
  for (TopExp_Explorer e(body.face(face), TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    if (!BRepTools::IsReallyClosed(edge, body.face(face))) {
      continue;
    }
    for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
      most = std::max(most, body.vertex_faces(body.vertex_index(v.Current())).size());
    }
  }
  return most;
}

// The area between the circles of radius kWall and `radius` in the slots.
double slots_area(double radius, int slots) {
  const double low = -kWall * std::sin(kLean);
  const double high = low + kWidth;
  const auto half = [](double r, double o) {
    return 0.5 * (o * std::sqrt(r * r - o * o) + r * r * std::asin(o / r));
  };
  return slots * (half(radius, high) - half(radius, low) - half(kWall, high) + half(kWall, low));
}

// What a draft of the wall takes away between the heights `from` and `to`,
// its radius kWall at `hinge` and growing by `slope` per height away from
// it, on a body with `slots` slots.
double taken(double hinge, double slope, double from, double to, int slots = kSlots) {
  constexpr int kSteps = 2000; // even, Simpson
  // (The slots begin at a step: the two parts are integrated apart.)
  const auto part = [&](double a, double b, bool in_slots) {
    if (!(b > a)) {
      return 0.0;
    }
    double sum = 0.0;
    for (int i = 0; i <= kSteps; ++i) {
      const double z = a + (b - a) * i / kSteps;
      const double radius = kWall + slope * std::abs(z - hinge);
      const double area = kPi * (radius * radius - kWall * kWall) - (in_slots ? slots_area(radius, slots) : 0.0);
      sum += area * (i == 0 || i == kSteps ? 1.0 : i % 2 == 1 ? 4.0 : 2.0);
    }
    return sum * (b - a) / kSteps / 3.0;
  };
  return part(from, std::min(to, kSlot), false) + part(std::max(from, kSlot), to, true);
}

DraftSpec about(double z, double degrees, const std::string& face) {
  DraftSpec spec;
  spec.faces = {face};
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1)));
  spec.angle = degrees * kPi / 180.0;
  return spec;
}

// The same wall with its seam clear of every corner, on a body with a third
// of the slots: the kernel's draft as it is, no seam moved.
void test_seam_clear_of_the_corners() {
  constexpr int kFew = 9;
  // The first slot from 3 degrees past the seam on, the last ones far from
  // it.
  const ShapePtr body = made_cutter(kFew, 3.0 * kPi / 180.0);
  const int wall = wall_of(*body);
  CHECK(wall >= 0);
  if (wall < 0) {
    return;
  }
  CHECK(faces_at_seam_ends(*body, wall) == 2);
  CHECK(detail::seams_at_corners(*body, {wall}).faces.empty());
  const double before = volume_of(*body);
  const ShapePtr result = draft("F9", *body, about(kFloor, 45, body->face_names(wall).front()));
  const double expected = taken(kFloor, 1.0, kFloor, kTop, kFew);
  std::printf("  seam clear: %.4f taken away, %.4f expected\n", before - volume_of(*result), expected);
  CHECK(std::abs(before - volume_of(*result) - expected) < 1.0e-3 * expected);
}

// The seam moved off the corner by itself: the same body, every face under
// its number, the seam's ends inside edges now.
void test_seam_moved_off_the_corner() {
  const ShapePtr body = cutter();
  const int wall = wall_of(*body);
  CHECK(wall >= 0);
  if (wall < 0) {
    return;
  }
  const detail::CorneredSeams cornered = detail::seams_at_corners(*body, {wall});
  CHECK(cornered.faces.size() == 1);
  std::string said;
  const ShapePtr moved = detail::seams_moved_off_corners(*body, cornered.faces, &said);
  std::printf("  the seam: %s\n", said.c_str());
  CHECK(moved != nullptr);
  if (!moved) {
    return;
  }
  CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
  CHECK(moved->face_count() == body->face_count());
  CHECK(wall_of(*moved) == wall);
  CHECK(faces_at_seam_ends(*moved, wall) == 2);
  CHECK_NEAR(volume_of(*moved), volume_of(*body));
  // Every face under its number: the join of the rim's edges at the old
  // seam's end rebuilds the shell in an order of its own.
  int elsewhere = 0;
  for (int i = 0; i < body->face_count() && i < moved->face_count(); ++i) {
    const NameList& names = body->face_names(i);
    elsewhere += !names.empty() && face_matches(moved->face_names(i), names.front()) ? 0 : 1;
  }
  CHECK(elsewhere == 0);
  // The draft of the moved body, its own failure where it has one.
  const ShapePtr result = draft("F9", *moved, about(kFloor, 45, moved->face_names(wall).front()));
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
}

void test_wall_with_its_seam_at_a_corner() {
  const ShapePtr body = cutter();
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const int wall = wall_of(*body);
  CHECK(wall >= 0);
  if (wall < 0) {
    return;
  }
  // The case: the seam ends where the wall, a slot's side and its floor
  // meet.
  CHECK(faces_at_seam_ends(*body, wall) >= 3);
  const std::string name = body->face_names(wall).front();
  const double before = volume_of(*body);

  // One side, 45 degrees about the pocket's floor, as the cutter's.
  const ShapePtr result = draft("F9", *body, about(kFloor, 45, name));
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  const double expected = taken(kFloor, 1.0, kFloor, kTop);
  std::printf("  one side: %.4f taken away, %.4f expected\n", before - volume_of(*result), expected);
  CHECK(std::abs(before - volume_of(*result) - expected) < 1.0e-3 * expected);
  // Every face kept, the wall under its name, a cone now.
  CHECK(result->face_count() == body->face_count());
  const std::vector<int> cone = result->find_faces(name);
  CHECK(cone.size() == 1);
  if (cone.size() == 1) {
    const BRepAdaptor_Surface surface(result->face(cone.front()));
    CHECK(surface.GetType() == GeomAbs_Cone);
    if (surface.GetType() == GeomAbs_Cone) {
      CHECK(std::abs(std::abs(surface.Cone().SemiAngle()) - 0.25 * kPi) < 1.0e-9);
    }
  }
  for (int i = 0; i < body->face_count(); ++i) {
    const NameList& names = body->face_names(i);
    CHECK(!names.empty() && result->find_faces(names.front()).size() == 1);
  }
  // In a tooth (between the slots' angles 6.8 and 13.3 degrees), 1.5 above
  // the floor: the wall runs at 36.5 now.
  CHECK(inside(*body, 36.0, 10.0, kFloor + 1.5));
  CHECK(!inside(*result, 36.0, 10.0, kFloor + 1.5));
  CHECK(inside(*result, 37.0, 10.0, kFloor + 1.5));
  // The body drafted is as it was.
  CHECK_NEAR(volume_of(*body), before);

  // Both sides of a plane across the seam below the corner: the half above
  // the plane holds the corner.
  DraftSpec both = about(4.5, 20, name);
  both.angle2 = both.angle;
  const ShapePtr sides = draft("F9", *body, both);
  CHECK(BRepCheck_Analyzer(sides->occt()).IsValid());
  const double slope = std::tan(both.angle);
  const double two = taken(4.5, slope, kFloor, 4.5) + taken(4.5, slope, 4.5, kTop);
  std::printf("  both sides: %.4f taken away, %.4f expected\n", before - volume_of(*sides), two);
  CHECK(std::abs(before - volume_of(*sides) - two) < 1.0e-3 * two);
}

// A tilt that runs the wall out past the disc's rim cannot keep the body's
// edges: refused in words, on the face.
void test_refused_in_words_on_the_face() {
  const ShapePtr body = cutter();
  const int wall = wall_of(*body);
  CHECK(wall >= 0);
  if (wall < 0) {
    return;
  }
  const std::string name = body->face_names(wall).front();
  std::string said;
  try {
    const ShapePtr result = draft("F9", *body, about(kFloor, 86, name));
    std::printf("  built: %.4f\n", volume_of(*result));
  } catch (const std::exception& error) {
    said = error.what();
  }
  std::printf("  refused: %s\n", said.c_str());
  CHECK(said.rfind("draft failed", 0) == 0);
  CHECK(said.find("invalid shape") == std::string::npos);
  CHECK(said.find("\"places\":[{\"kind\":\"face\",\"name\":\"") != std::string::npos);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_seam_at_corner) {
  test::guarded("wall with its seam clear of the corners", test::test_seam_clear_of_the_corners);
  test::guarded("seam moved off the corner", test::test_seam_moved_off_the_corner);
  test::guarded("wall with its seam at a corner", test::test_wall_with_its_seam_at_a_corner);
  test::guarded("refused in words on the face", test::test_refused_in_words_on_the_face);
  if (test::failures == 0) {
    std::puts("test_draft_seam_at_corner: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
