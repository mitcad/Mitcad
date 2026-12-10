// SPDX-License-Identifier: MIT
// A twisted, flaring cup shelled 2 mm inside with its top open (mitcad#3527,
// GitHub mitcad/Mitcad#1187), Sharp, Tangent Chain on.
//
// The body, as the reported design builds it: a regular hexagon 50 across
// its flats (Sketch1, F1) swept 90 mm up the z axis (Sweep1, F3), turned
// 120 degrees and scaled to 2 at the top (End Scale); its six side edges
// rounded with 4 (Fillet1, F4) and one bottom edge rounded with 2 (Fillet2,
// F5), which Tangent Chain carries round the whole bottom rim. The sweep's
// sides are lofted B-spline surfaces, so the roundings are walked B-spline
// blends tangent to them.
//
// Without Fillet2 (the report's diagnosis control) the shell failed: the
// geometry kernel's offset extends the image of each rounding's tangential
// edge, shared by the offsets of the rounding and the side, and got its
// curve on the side's offset from a projection over a sliver of its range,
// and then extended it 30 units past the faces, where the two enlarged
// offsets are no longer tangent, with a tolerance of up to 20 mm (OCCT port
// patch 3527). Now it builds: one valid closed solid, the top open (the
// middle of the top, 0.5 mm down, lies in the cavity), the floor and the
// sides 2 mm thick (a point 1 mm in lies in the wall, 3 mm in in the
// cavity), its volume between 80 % and 100 % of the kept faces' area times
// the wall, the inside of the wall named after the feature.
//
// With Fillet2 (the reported settings, and with Tangent Chain off, which
// removes the same top) the rim's rounding, 2 mm, collapses to the line of
// its centres at a 2 mm wall: the floor's offset meets the offsets of the
// sides and their roundings directly. It failed (port patch 3527, round 2:
// the rounding was not found vanishing on the twisted sides, and the
// floor's offset got no loop beside the crease the rounding is split at).
// Now it builds the same wall, checked as above, and warns that the
// rounding closes up at this wall thickness (mitcad#3984). At 1 and 1.5 mm,
// thinner than the rim's rounding, it builds too (mitcad#3984: the shell's
// split at creases no longer cuts edges at their curves' C0 knots).

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;
constexpr double kHeight = 90.0;
constexpr double kApothem = 25.0; // half the width across the flats
constexpr double kTwist = 2.0943951023931953; // 120 degrees
constexpr double kScale = 2.0;
constexpr double kWall = 2.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return std::abs(props.Mass());
}

// One valid solid whose shells are closed.
bool closed_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1 && BRepCheck_Analyzer(shape).IsValid();
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

bool holds_face_starting(const Shape& shape, const std::string& start) {
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, start.size(), start) == 0) {
        return true;
      }
    }
  }
  return false;
}

// The hexagon's corner k (k = 0 at +x, counter-clockwise by 60 degrees).
gp_Pnt2d corner(int k) {
  const double r = kApothem / std::cos(kPi / 6.0);
  const double a = k * kPi / 3.0;
  return gp_Pnt2d(r * std::cos(a), r * std::sin(a));
}

// The sketch's hexagon, its sides c1 to c6 from the corner at 60 degrees
// round counter-clockwise, as Sketch1 names them.
Region hexagon() {
  Loop loop;
  for (int i = 0; i < 6; ++i) {
    const int previous = (i + 5) % 6 + 1;
    const int next = (i + 1) % 6 + 1;
    Segment side;
    side.name = "c" + std::to_string(i + 1) + "[c" + std::to_string(previous) + ",c" + std::to_string(next) + "]";
    side.kind = SegmentKind::Line;
    side.start = corner(i + 1);
    side.end = corner(i + 2);
    loop.segments.push_back(side);
  }
  Region region;
  region.name = "r{c1[c6,c2],c2[c1,c3],c3[c2,c4],c4[c3,c5],c5[c4,c6],c6[c5,c1]}";
  region.loops.push_back(loop);
  return region;
}

// Sweep1: the hexagon up the z axis, turned and scaled.
ShapePtr swept() {
  PathCurve line;
  line.name = "F2:c2";
  line.curve.kind = ModelCurveKind::Line;
  line.curve.start = gp_Pnt(0.0, 0.0, 0.0);
  line.curve.end = gp_Pnt(0.0, 0.0, kHeight);
  SweepSpec spec;
  spec.feature = "F3";
  spec.frame = Frame();
  spec.regions = {hexagon()};
  spec.path = {line};
  spec.extent1 = 1.0;
  spec.extent2 = 1.0;
  spec.orientation = SweepOrientation::Perpendicular;
  spec.twist = kTwist;
  spec.scale = kScale;
  return sweep(spec);
}

// The names of the body's edges whose ends lie at z = `z0` and z = `z1`.
std::vector<std::string> edges_between(const Shape& body, double z0, double z1) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    TopoDS_Vertex a;
    TopoDS_Vertex b;
    TopExp::Vertices(edge, a, b);
    if (a.IsNull() || b.IsNull()) {
      continue;
    }
    const double za = BRep_Tool::Pnt(a).Z();
    const double zb = BRep_Tool::Pnt(b).Z();
    if ((std::abs(za - z0) < 1e-6 && std::abs(zb - z1) < 1e-6) ||
        (std::abs(za - z1) < 1e-6 && std::abs(zb - z0) < 1e-6)) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

// The name of the bottom edge of side c5 (between the corners at 300 and 0
// degrees) at z = 0; empty where there is none.
std::string bottom_edge_of_c5(const Shape& body) {
  const gp_Pnt2d a = corner(5);
  const gp_Pnt2d b = corner(6);
  // (The sweep's edges are B-spline curves, not lines: the edge whose
  // points all lie at z = 0 on the side's line.)
  const gp_Vec along(gp_Pnt(a.X(), a.Y(), 0.0), gp_Pnt(b.X(), b.Y(), 0.0));
  const auto off_line = [&](const gp_Pnt& p) {
    const gp_Vec to(gp_Pnt(a.X(), a.Y(), 0.0), p);
    return to.Crossed(along).Magnitude() / along.Magnitude();
  };
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    bool on_side = true;
    for (int i = 0; i <= 8 && on_side; ++i) {
      const gp_Pnt p =
          curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 8.0);
      on_side = std::abs(p.Z()) < 1e-6 && off_line(p) < 1e-3;
    }
    if (on_side) {
      return body.edge_name(e);
    }
  }
  return {};
}

// The body up to Fillet1, and with Fillet2 when `rim` is set; null where a
// step fails.
ShapePtr cup(bool rim) {
  ShapePtr body;
  try {
    body = swept();
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the sweep failed: %s\n", error.what());
  }
  CHECK(body != nullptr);
  if (!body) {
    return nullptr;
  }
  const std::vector<std::string> sides = edges_between(*body, 0.0, kHeight);
  CHECK(sides.size() == 6);
  if (sides.size() != 6) {
    return nullptr;
  }
  try {
    body = fillet("F4", *body, sides, 4.0);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "Fillet1 failed: %s\n", error.what());
    CHECK(false);
    return nullptr;
  }
  if (!rim) {
    return body;
  }
  const std::string bottom = bottom_edge_of_c5(*body);
  CHECK(!bottom.empty());
  if (bottom.empty()) {
    return nullptr;
  }
  FilletSet set;
  set.edges = {bottom};
  set.radius = 2.0;
  set.tangent_chain = true;
  try {
    body = fillet("F5", *body, {set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "Fillet2 failed: %s\n", error.what());
    CHECK(false);
    return nullptr;
  }
  CHECK(closed_solid(body->occt()));
  return body;
}

// The name of the top (Sweep1's end cap); empty where there is none.
std::string top_of(const Shape& body) {
  for (int f = 0; f < body.face_count(); ++f) {
    for (const std::string& name : body.face_names(f)) {
      if (name.compare(0, 7, "F3:end(") == 0) {
        return name;
      }
    }
  }
  return {};
}

// The area of the faces of `body` but `open`.
double kept_area(const Shape& body, const std::string& open) {
  double area = 0.0;
  for (int f = 0; f < body.face_count(); ++f) {
    const NameList& names = body.face_names(f);
    if (!names.empty() && names.front() == open) {
      continue;
    }
    area += area_of(body.face(f));
  }
  return area;
}

// Whether a person's message holds a geometry kernel's own text.
bool kernel_text(const std::string& said) {
  for (const char* word : {"Geom_", "Standard_", "BRep", "OSD_", "parameters out of range"}) {
    if (said.find(word) != std::string::npos) {
      return true;
    }
  }
  return false;
}

// Whether a note of the shape holds `text`.
bool noted(const Shape& shape, const std::string& text) {
  for (const std::string& note : shape.notes()) {
    if (note.find(text) != std::string::npos) {
      return true;
    }
  }
  return false;
}

// The wall checked where it is built (`thickness` inside, the shell's
// result returned); where the shell refuses and must_build is not set, its
// message checked to be in words (null returned, `refusal` set to it).
ShapePtr check_wall(const char* label, const Shape& body, bool tangent_chain, bool must_build,
                    double thickness = kWall, std::string* refusal = nullptr) {
  const std::string top = top_of(body);
  CHECK(!top.empty());
  if (top.empty()) {
    return nullptr;
  }
  ShellSpec spec;
  spec.faces = {top};
  spec.inside = thickness;
  spec.rounded = false;
  spec.tangent_chain = tangent_chain;
  ShapePtr result;
  try {
    result = shell("F6", body, spec);
  } catch (const std::exception& error) {
    const std::string said = error_message(error.what());
    std::fprintf(stderr, "%s: the shell failed: %s\n", label, error.what());
    CHECK(!must_build);
    CHECK(!said.empty());
    CHECK(!kernel_text(said));
    if (refusal) {
      *refusal = said;
    }
    return nullptr;
  }
  CHECK(result != nullptr);
  if (!result) {
    return nullptr;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(closed_solid(wall));
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", label, note.c_str());
  }
  // The top open, the floor as thick as the wall (a point half the wall up
  // in it, one and a half the wall up in the cavity).
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, kHeight - 0.5)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, kHeight / 2.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, thickness / 2.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, thickness * 1.5)));
  // Half way up, the middle of side c1 (turned 60 degrees, scaled 1.5):
  // its flat 37.5 from the axis at 150 degrees; half the wall in lies in
  // the wall, one and a half the wall in in the cavity.
  const double half_twist = kTwist / 2.0;
  const double flat = kApothem * (1.0 + (kScale - 1.0) / 2.0);
  const double angle = kPi / 2.0 + half_twist;
  const auto at = [&](double from_axis) {
    return gp_Pnt(from_axis * std::cos(angle), from_axis * std::sin(angle), kHeight / 2.0);
  };
  CHECK(in_solid(wall, at(flat - thickness / 2.0)));
  CHECK(!in_solid(wall, at(flat - thickness * 1.5)));
  CHECK(!in_solid(wall, at(flat + 1.0)));
  const double volume = volume_of(wall);
  const double outside = kept_area(body, top) * thickness;
  std::printf("%s: wall %.6f, kept area times the wall %.6f\n", label, volume, outside);
  CHECK(volume > 0.8 * outside);
  CHECK(volume < outside);
  CHECK(holds_face_starting(*result, "F6:offset("));
  // The outside keeps the body's names, the top is gone.
  CHECK(holds_face_starting(*result, "F3:side(c1[c6,c2])"));
  CHECK(!holds_face_starting(*result, top));
  return result;
}

// The reported settings: Fillet2 there, Tangent Chain on. The rim's
// rounding (2 mm) closes up at the 2 mm wall: the warning says so in
// words, not that the inside of the wall runs past faces too small or too
// tightly curved to follow (mitcad#3984).
void test_reported_cup_shelled_sharp_with_its_top_open() {
  const ShapePtr body = cup(true);
  if (!body) {
    return;
  }
  const ShapePtr result = check_wall("reported", *body, true, true);
  if (result) {
    CHECK(noted(*result, "closes up at this wall thickness, which is not less than its radius"));
    CHECK(!noted(*result, "too small or too tightly curved"));
  }
}

// The reported cup at walls thinner than its rim's rounding (mitcad#3984):
// 1 mm (and 1.5) gave an invalid solid. The shell's split at creases cut
// the edges at their curves' C0 knots as well as the faces: the edge
// between the rim's rounding and a side's rounding came out in pieces each
// half the last, and the geometry kernel's offset met there in a cluster
// of tiny edges. Split at the surfaces' creases alone, the wall is built
// and checked as above; the rounding keeps an inside of its own, so no
// warning says it closes up.
void test_reported_cup_thinner_than_its_rim_rounding() {
  const ShapePtr body = cup(true);
  if (!body) {
    return;
  }
  for (const double thickness : {1.0, 1.5}) {
    char label[48];
    std::snprintf(label, sizeof label, "reported at %g mm", thickness);
    const ShapePtr result = check_wall(label, *body, true, true, thickness);
    if (result) {
      CHECK(!noted(*result, "closes up"));
      CHECK(!noted(*result, "too small or too tightly curved"));
    }
  }
}

// The controls: Tangent Chain off (the top alone was removed either way),
// and the body without Fillet2.
void test_controls() {
  const ShapePtr body = cup(true);
  if (body) {
    check_wall("tangent chain off", *body, false, true);
  }
  const ShapePtr without_rim = cup(false);
  if (without_rim) {
    check_wall("without Fillet2", *without_rim, true, true);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_twisted_sweep) {
  test::guarded("test_reported_cup_shelled_sharp_with_its_top_open",
                test::test_reported_cup_shelled_sharp_with_its_top_open);
  test::guarded("test_reported_cup_thinner_than_its_rim_rounding",
                test::test_reported_cup_thinner_than_its_rim_rounding);
  test::guarded("test_controls", test::test_controls);
  if (test::failures == 0) {
    std::puts("test_shell_twisted_sweep: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
