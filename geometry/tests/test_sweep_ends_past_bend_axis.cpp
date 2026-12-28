// SPDX-License-Identifier: MIT
// The end faces of sweeps and pipes along one circular arc whose profile
// reaches past the arc's axis (mitcad#7053). Such a profile is cut along the
// axis and each side turned about it; the edge the cut leaves on the axis
// stays put and bounds both ends of a side, and both got the start's name.
//
// - A rectangle that reaches 1 mm past the axis of an arc of radius 30,
//   turned 225, 270 and 315 degrees: one face in the start plane named as
//   the start and one in the end plane named as the end. Its volume (by
//   Pappus: the far side's turn, and the near side's turn behind it where
//   the far side leaves it out) and its number of faces are those of the two
//   sides turned and fused here with OCCT's own operations.
// - The names from before each end had its own: the two faces also carry the
//   numbers both had under the start's name, `was_start(r1)#0` and `#1` in
//   the order of their centers, and no edge is named after those.
// - A quarter of a turn followed by a leg, and one after a leg: the far side
//   turns back into the leg, so the arc's cap at the joint shows there, 1 mm
//   wide. It was a piece of the end the arc lies at. The end keeps the number
//   it had beside it, by which saved designs name it, and the cap has the
//   other number under the former name alone.
// - A round pipe and a hollow one, whose ends can be several faces: every
//   face named as an end lies in that end's plane, and no number of an end's
//   piece is one from before.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"

namespace test {
namespace {

/// How many faces of `shape` bear `name` (test_main.cpp's helper is not in this
/// program).
int faces_bearing(const mitcad::geometry::Shape& shape, const std::string& name) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const auto names = shape.face_names(i);
    count += std::find(names.begin(), names.end(), name) != names.end() ? 1 : 0;
  }
  return count;
}

using namespace mitcad::geometry;

constexpr double kRadius = 30.0; // the arc's, and the profile's reach away from the axis
constexpr double kPast = 1.0;    // the profile's reach past the axis
constexpr double kWidth = 10.0;  // the profile's width along the axis

// An arc about Z in the XY plane, counter-clockwise from `first` to `last`.
ModelCurve arc(double radius, double first, double last) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Conic;
  curve.center = gp_Pnt(0, 0, 0);
  curve.normal = gp_Dir(0, 0, 1);
  curve.x_axis = gp_Dir(1, 0, 0);
  curve.major = curve.minor = radius;
  curve.first = first;
  curve.last = last;
  return curve;
}

ModelCurve leg(const gp_Pnt& a, const gp_Pnt& b) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Line;
  curve.start = a;
  curve.end = b;
  return curve;
}

// A sweep of the rectangle in the XZ plane from `kPast` past the axis (Z) to
// `kRadius` away from it, along the path, which has an end at (kRadius, 0, 0).
SweepSpec block_sweep(Path path) {
  SweepSpec spec;
  spec.feature = "F3";
  spec.frame.origin = gp_Pnt(0, 0, 0);
  spec.frame.x_axis = gp_Dir(0, 0, 1);
  spec.frame.y_axis = gp_Dir(1, 0, 0);
  const std::vector<gp_Pnt2d> corners{gp_Pnt2d(-kWidth / 2, -kPast), gp_Pnt2d(kWidth / 2, -kPast),
                                      gp_Pnt2d(kWidth / 2, kRadius), gp_Pnt2d(-kWidth / 2, kRadius)};
  Region region;
  region.name = "r1";
  region.loops.emplace_back();
  for (std::size_t i = 0; i < corners.size(); ++i) {
    Segment side;
    side.kind = SegmentKind::Line;
    side.start = corners[i];
    side.end = corners[(i + 1) % corners.size()];
    side.name = "c" + std::to_string(i + 1);
    region.loops.front().segments.push_back(side);
  }
  spec.regions = {region};
  spec.path = std::move(path);
  return spec;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

gp_Pnt center_of(const Shape& shape, int face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.face(face), props);
  return props.CentreOfMass();
}

double area_of(const Shape& shape, int face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.face(face), props);
  return props.Mass();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int found = 0;
  for (TopExp_Explorer e(shape, kind); e.More(); e.Next()) {
    ++found;
  }
  return found;
}

// The rectangle from `from` to `to` away from the axis (X; both sides of 0
// allowed), turned about the axis by `angle`.
TopoDS_Shape turned_side(double from, double to, double angle) {
  BRepBuilderAPI_MakePolygon polygon;
  polygon.Add(gp_Pnt(from, 0, -kWidth / 2));
  polygon.Add(gp_Pnt(to, 0, -kWidth / 2));
  polygon.Add(gp_Pnt(to, 0, kWidth / 2));
  polygon.Add(gp_Pnt(from, 0, kWidth / 2));
  polygon.Close();
  return BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face(),
                               gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), angle)
      .Shape();
}

// Every face with the name `cap` or a piece of it is flat and lies in the
// plane through `at` square to `normal`; returns those faces.
std::vector<int> check_in_plane(const Shape& shape, const std::string& cap, const gp_Pnt& at, const gp_Dir& normal,
                                const char* what) {
  const std::vector<int> faces = shape.find_faces(cap);
  std::printf("%s: %s on %zu face(s)\n", what, cap.c_str(), faces.size());
  CHECK(!faces.empty());
  for (const int face : faces) {
    const BRepAdaptor_Surface surface(shape.face(face));
    const gp_Pnt center = center_of(shape, face);
    const double off = std::abs(gp_Vec(at, center).Dot(gp_Vec(normal)));
    std::printf("  center (%.6f, %.6f, %.6f), %.3g mm off the plane\n", center.X(), center.Y(), center.Z(), off);
    CHECK(surface.GetType() == GeomAbs_Plane);
    CHECK(off < 1e-6);
    if (surface.GetType() == GeomAbs_Plane) {
      CHECK(surface.Plane().Axis().Direction().IsParallel(normal, 1e-6));
    }
  }
  return faces;
}

// The direction along an arc about Z at `angle`: the normal of the plane of
// the profile turned there.
gp_Dir along(double angle) { return gp_Dir(-std::sin(angle), std::cos(angle), 0); }

const gp_Pnt kAxis(0, 0, 0);

// Both ends named in their planes, no face as both.
void check_ends(const Shape& shape, const std::string& start, const gp_Dir& start_normal, const std::string& end,
                const gp_Dir& end_normal, const char* what) {
  const std::vector<int> starts = check_in_plane(shape, start, kAxis, start_normal, what);
  const std::vector<int> ends = check_in_plane(shape, end, kAxis, end_normal, what);
  for (const int face : starts) {
    CHECK(std::find(ends.begin(), ends.end(), face) == ends.end());
  }
}

void test_past_half_a_turn() {
  for (const double degrees : {225.0, 270.0, 315.0}) {
    const double angle = degrees * kPi / 180.0;
    const std::string what = "arc of " + std::to_string(static_cast<int>(degrees)) + " degrees";
    const ShapePtr swept = sweep(block_sweep({{"c9", arc(kRadius, 0.0, angle)}}));

    // Unchanged: the solid of the two sides turned.
    BRepAlgoAPI_Fuse fuse(turned_side(0.0, kRadius, angle), turned_side(-kPast, 0.0, angle));
    CHECK(fuse.IsDone() && !fuse.HasErrors());
    const double volume = volume_of(swept->occt());
    const double expected = kWidth / 2 * (kRadius * kRadius * angle + kPast * kPast * (2 * kPi - angle));
    std::printf("%s: %d faces, the sides fused %d, %.9f mm3, expected %.9f\n", what.c_str(), swept->face_count(),
                count(fuse.Shape(), TopAbs_FACE), volume, expected);
    CHECK(BRepCheck_Analyzer(swept->occt()).IsValid());
    CHECK(count(swept->occt(), TopAbs_SOLID) == 1);
    CHECK_NEAR_TOL(volume, expected, 1e-6);
    CHECK(swept->face_count() == count(fuse.Shape(), TopAbs_FACE));

    check_ends(*swept, "F3:start(r1)", along(0.0), "F3:end(r1)", along(angle), what.c_str());
    const std::vector<int> start = swept->find_faces("F3:start(r1)");
    const std::vector<int> end = swept->find_faces("F3:end(r1)");
    CHECK(start.size() == 1 && end.size() == 1);
    CHECK(faces_bearing(*swept, "F3:start(r1)") == 1 && faces_bearing(*swept, "F3:end(r1)") == 1);

    // The end's center lies before the start's in X, so the end was #0.
    CHECK(swept->find_faces("F3:was_start(r1)#0") == end);
    CHECK(swept->find_faces("F3:was_start(r1)#1") == start);
    CHECK(swept->find_faces("F3:was_start(r1)").size() == 2);
    for (int i = 0; i < swept->edge_count(); ++i) {
      CHECK(swept->edge_name(i).find("was_") == std::string::npos);
    }
  }
}

// The sweep's end at the arc, one face of `area` in the plane through `at`
// square to `normal`, is the former `cap`#1, and the arc's cap at the joint,
// 1 x 10 mm in the plane through `joint` square to `joint_normal`, was #0.
void check_joint_cap(const Shape& shape, const std::string& cap, const std::string& was, const gp_Pnt& at,
                     const gp_Dir& normal, double area, const gp_Pnt& joint, const gp_Dir& joint_normal,
                     const char* what) {
  const std::vector<int> ends = check_in_plane(shape, cap, at, normal, what);
  const std::vector<int> joints = check_in_plane(shape, was, joint, joint_normal, what);
  CHECK(ends.size() == 1 && joints.size() == 1);
  CHECK(shape.find_faces(cap + "#1") == ends && shape.find_faces(was + "#0") == joints);
  CHECK(shape.find_faces(cap + "#0").empty());
  if (ends.size() == 1 && joints.size() == 1) {
    CHECK(ends != joints);
    CHECK_NEAR_TOL(area_of(shape, ends.front()), area, 1e-6);
    CHECK_NEAR_TOL(area_of(shape, joints.front()), kPast * kWidth, 1e-6);
  }
}

void test_arc_and_leg() {
  // 40 mm of the whole profile, and the near side's quarter of a turn; the
  // far side's lies in the leg.
  const double volume = kWidth * (kRadius * kRadius * kPi / 4 + (kRadius + kPast) * 40);
  // A quarter of a turn, then 40 mm on.
  const ShapePtr swept = sweep(block_sweep(
      {{"c9", arc(kRadius, 0.0, kPi / 2)}, {"c10", leg(gp_Pnt(0, kRadius, 0), gp_Pnt(-40, kRadius, 0))}}));
  CHECK(count(swept->occt(), TopAbs_SOLID) == 1);
  CHECK_NEAR_TOL(volume_of(swept->occt()), volume, 1e-6);
  const char* first = "quarter of a turn and a leg";
  check_joint_cap(*swept, "F3:start(r1)", "F3:was_start(r1)", kAxis, gp_Dir(0, 1, 0), kRadius * kWidth, kAxis,
                  gp_Dir(1, 0, 0), first);
  check_in_plane(*swept, "F3:end(r1)", gp_Pnt(-40, 0, 0), gp_Dir(1, 0, 0), first);
  CHECK(faces_bearing(*swept, "F3:end(r1)") == 1);
  CHECK(swept->find_faces("F3:was_end(r1)").empty());

  // 40 mm, then a quarter of a turn: the end is the arc's.
  const gp_Pnt center(0, 40, 0);
  ModelCurve bend = arc(kRadius, 0.0, kPi / 2);
  bend.center = center;
  const ShapePtr after =
      sweep(block_sweep({{"c9", leg(gp_Pnt(kRadius, 0, 0), gp_Pnt(kRadius, 40, 0))}, {"c10", bend}}));
  CHECK(count(after->occt(), TopAbs_SOLID) == 1);
  CHECK_NEAR_TOL(volume_of(after->occt()), volume, 1e-6);
  const char* last = "a leg and a quarter of a turn";
  check_joint_cap(*after, "F3:end(r1)", "F3:was_end(r1)", center, gp_Dir(1, 0, 0), kRadius * kWidth, center,
                  gp_Dir(0, 1, 0), last);
  check_in_plane(*after, "F3:start(r1)", kAxis, gp_Dir(0, 1, 0), last);
  CHECK(faces_bearing(*after, "F3:start(r1)") == 1);
  CHECK(after->find_faces("F3:was_start(r1)").empty());
}

void test_pipes() {
  for (const double thickness : {0.0, 1.0}) {
    const char* what = thickness > 0.0 ? "hollow pipe" : "round pipe";
    PipeSpec spec;
    spec.feature = "F2";
    spec.path = {{"c1", arc(3, 0.0, 1.5 * kPi)}};
    spec.section = PipeSection::Circular;
    spec.size = 10;
    spec.thickness = thickness;
    ShapePtr built;
    try {
      built = pipe(spec);
    } catch (const std::exception& error) {
      std::printf("%s: not built: %s\n", what, error.what());
      CHECK(thickness > 0.0); // the round one builds (geometry.pipe_folds)
      continue;
    }
    check_ends(*built, "F2:start", along(0.0), "F2:end", along(1.5 * kPi), what);
    const std::size_t before = built->find_faces("F2:was_start").size();
    CHECK(before == built->find_faces("F2:start").size() + built->find_faces("F2:end").size());
    for (std::size_t k = 0; k < before; ++k) {
      CHECK(built->find_faces("F2:was_start#" + std::to_string(k)).size() == 1);
      CHECK(built->find_faces("F2:start#" + std::to_string(k)).empty());
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sweep_ends_past_bend_axis) {
  test::guarded("past half a turn", test::test_past_half_a_turn);
  test::guarded("an arc and a leg", test::test_arc_and_leg);
  test::guarded("pipes", test::test_pipes);
  if (test::failures == 0) {
    std::puts("test_sweep_ends_past_bend_axis: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
