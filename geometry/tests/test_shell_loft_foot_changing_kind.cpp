// SPDX-License-Identifier: MIT
// A loft of one face on a plate, its foot an outside corner on a part of an
// edge and an inside corner on the rest, shelled Rounded (mitcad#5367, the
// part the reported bodies have in common).
//
// The body: a plate 64 x 26 x 2 with corners rounded 4 (F1), a loft with
// Tangent Edges merged from the plate's whole top to a circle of radius 19.05
// at z = 20 (F2), and a cylinder of that radius 5 long on the circle (F3).
// The plate is wider than the circle along x and narrower along y, so the
// loft leaves it leaning inwards at the ends and outwards along the sides:
// along each of the plate's long edges the angle between the plate's side
// and the loft passes through none twice, and along the circle the loft meets
// the tube so four times. The geometry kernel's offset with rounded joins
// takes each edge as convex or concave for all of its length (a tube rolled
// along it, or the faces' offsets intersected), and with either a part of the
// wall was missing: refused 1 and 2 mm inside, with the plate's bottom and
// the tube's end open. The shell splits those edges where the angle passes
// through none (changing_edges.hpp), and joins them again on the outside.
//
// The loft starts at one of the outline's corners, and its twist changes with
// that corner: from the ends of the bottom line two of the pieces of the foot
// are 2.1 mm long and open to less than 3.5 degrees, which the kernel took for
// a smooth edge, and where the rim's two convex stretches are cut differs. The
// walls are asked for with the loft started at either end of that line, 1
// from the first and 2 from the next
// (port patch 5367; the lab shelled the lofts from all eight corners).
//
// Wanted: one valid closed solid with both openings clear, the wall as thick
// as asked for behind the loft and the tube, the loft's outer face with as
// many edges as before, and the shelled body itself unchanged.
//
// The same body shelled 1 and 2 mm outside (mitcad#6339,
// shell_loft_foot_changing_kind_outside): there the tube runs along the
// outside corner's part of each edge and the offsets meet along the inside
// corner's. Wanted: one valid closed solid round the body, open at both ends,
// the wall as thick as asked for outside the loft, the plate and the tube, the
// hollow the body itself, and the loft's face with as many edges as before.
// 1 mm also with the loft started at an end of the plate's short side: with
// that start and with the bottom line's the kernel's walk along the loft's and
// the tube's offsets stops 0.001 mm short of the point where they touch (the
// lab shelled the lofts from all eight corners outside too, mitcad#6339).

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;
using g::ShapePtr;

constexpr double kTubeRadius = 19.05;
constexpr double kCircleHeight = 20.0;
constexpr double kTubeTop = 25.0;

g::Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

g::Segment arc(const std::string& name, double cx, double cy, double radius, double from, double to) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Arc;
  s.center = gp_Pnt2d(cx, cy);
  s.radius = radius;
  s.start_angle = from;
  s.end_angle = to;
  return s;
}

// The plate's outline, 64 x 26 with corners of 4, counter-clockwise from its
// bottom line, its curves c<first> to c<first + 7>. The loop starts `turned`
// curves on from the bottom line.
g::Region outline(int first, int turned = 0) {
  const double hx = 32.0;
  const double hy = 13.0;
  const double r = 4.0;
  std::vector<std::string> names;
  for (int k = 0; k < 8; ++k) {
    names.push_back("c" + std::to_string(first + k));
  }
  const auto key = [&](int k) {
    return names[static_cast<std::size_t>(k)] + "[" + names[static_cast<std::size_t>((k + 7) % 8)] + "," +
           names[static_cast<std::size_t>((k + 1) % 8)] + "]";
  };
  g::Region region;
  region.loops.emplace_back();
  auto& segments = region.loops.front().segments;
  segments.push_back(line(key(0), -hx + r, -hy, hx - r, -hy));
  segments.push_back(arc(key(1), hx - r, -hy + r, r, -kPi / 2.0, 0.0));
  segments.push_back(line(key(2), hx, -hy + r, hx, hy - r));
  segments.push_back(arc(key(3), hx - r, hy - r, r, 0.0, kPi / 2.0));
  segments.push_back(line(key(4), hx - r, hy, -hx + r, hy));
  segments.push_back(arc(key(5), -hx + r, hy - r, r, kPi / 2.0, kPi));
  segments.push_back(line(key(6), -hx, hy - r, -hx, -hy + r));
  segments.push_back(arc(key(7), -hx + r, -hy + r, r, kPi, 1.5 * kPi));
  region.name = "r{";
  for (int k = 0; k < 8; ++k) {
    region.name += (k == 0 ? "" : ",") + key(k);
  }
  region.name += "}";
  std::rotate(segments.begin(), segments.begin() + turned, segments.end());
  return region;
}

g::Region circle(const std::string& name, double radius) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Circle;
  s.center = gp_Pnt2d(0.0, 0.0);
  s.radius = radius;
  g::Region region;
  region.loops.push_back(g::Loop{{s}});
  region.name = "r{" + name + "}";
  return region;
}

ShapePtr joined(const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const g::BooleanResult result = g::boolean(g::BooleanOp::Join, {target.get()}, *tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// The body (see the top), its loft started `turned` curves on from the start
// of the plate's bottom line, or null.
ShapePtr lofted_body(int turned) {
  g::ExtrudeSpec plate;
  plate.feature = "F1";
  plate.regions = {outline(1)};
  plate.start = 0.0;
  plate.end = 2.0;
  g::LoftSpec loft;
  loft.feature = "F2";
  g::LoftSection start;
  start.frame.origin = gp_Pnt(0.0, 0.0, 2.0);
  start.region = outline(11, turned);
  g::LoftSection end;
  end.frame.origin = gp_Pnt(0.0, 0.0, kCircleHeight);
  end.region = circle("c21", kTubeRadius);
  loft.sections = {start, end};
  loft.merge_tangent = true;
  g::PrimitiveSpec tube;
  tube.feature = "F3";
  tube.frame.origin = gp_Pnt(0.0, 0.0, kCircleHeight);
  tube.kind = g::PrimitiveKind::Cylinder;
  tube.a = kTubeRadius;
  tube.c = kTubeTop - kCircleHeight;
  const ShapePtr body = joined(joined(g::extrude(plate), g::loft(loft)), g::primitive(tube));
  CHECK(body != nullptr);
  if (body) {
    CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  }
  return body;
}

// The area of a face of the body (the loft's side, found again in the wall).
double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props, 1e-6);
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

int edges_of(const TopoDS_Shape& face) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(face, TopAbs_EDGE, edges);
  return edges.Extent();
}

// The index of the loft's side: the body's only spline face, or -1.
int loft_side(const g::Shape& body) {
  int found = -1;
  int count = 0;
  for (int f = 0; f < body.face_count(); ++f) {
    if (BRepAdaptor_Surface(body.face(f), false).GetType() == GeomAbs_BSplineSurface) {
      found = f;
      ++count;
    }
  }
  CHECK(count == 1);
  return count == 1 ? found : -1;
}

// The index of the face with the name in `shape`, or -1.
int face_named(const g::Shape& shape, const std::string& name) {
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& held : shape.face_names(f)) {
      if (held == name) {
        return f;
      }
    }
  }
  return -1;
}

TopAbs_State state_of(const TopoDS_Shape& solid, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(solid, point, 1e-7);
  return classifier.State();
}

// The wall behind the loft's side: from points of it well between the plate
// and the circle (no other face nearer than the wall), nine tenths of the
// wall inwards (or outwards, for a wall outside) is in the wall and eleven
// tenths past it.
void check_thickness(const char* label, const g::Shape& body, const TopoDS_Face& side, const TopoDS_Shape& result,
                     double wall, bool outwards = false) {
  const BRepAdaptor_Surface surface(side);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(side, u0, u1, v0, v1);
  int checked = 0;
  int wrong = 0;
  constexpr int kAround = 24;
  constexpr int kAlong = 8;
  for (int i = 0; i < kAround; ++i) {
    for (int j = 1; j < kAlong; ++j) {
      BRepLProp_SLProps at(surface, u0 + (u1 - u0) * i / kAround, v0 + (v1 - v0) * j / kAlong, 1, 1.0e-9);
      if (at.Value().Z() < 8.0 || at.Value().Z() > 14.0 || !at.IsNormalDefined()) {
        continue;
      }
      gp_Vec inwards(at.Normal());
      if (state_of(body.occt(), at.Value().Translated(inwards * 0.01)) != TopAbs_IN) {
        inwards.Reverse();
      }
      if (outwards) {
        inwards.Reverse();
      }
      ++checked;
      const TopAbs_State within = state_of(result, at.Value().Translated(inwards * (0.9 * wall)));
      const TopAbs_State past = state_of(result, at.Value().Translated(inwards * (1.1 * wall)));
      if (within != TopAbs_IN || past != TopAbs_OUT) {
        ++wrong;
        std::printf("%s: at (%.3f, %.3f, %.3f) the wall is not as thick as asked for\n", label, at.Value().X(),
                    at.Value().Y(), at.Value().Z());
      }
    }
  }
  CHECK(checked >= kAround);
  CHECK(wrong == 0);
}

// The Rounded shell `wall` inside, its wall `volume`: from a mesh of the same
// wall within 0.001 of it. (The kernel's own integrals of these faces, plain
// or to 1e-6, are up to 16 % off; the volume here is measured as the
// application reports it.)
void check_rounded(double wall, double volume, int turned = 0) {
  const ShapePtr body = lofted_body(turned);
  if (!body) {
    return;
  }
  const int side = loft_side(*body);
  if (side < 0) {
    return;
  }
  char label[64];
  std::snprintf(label, sizeof label, "rounded %g mm, start %d", wall, turned);
  const int edges_before = body->edge_count();
  const int side_edges = edges_of(body->face(side));
  g::ShellSpec spec;
  spec.faces = {g::face_name("F1", "start", outline(1).name), "F3:top"};
  spec.inside = wall;
  spec.rounded = true;
  spec.tangent_chain = true;
  const g::detail::ShellTraceCapture trace;
  ShapePtr result;
  try {
    result = g::shell("F4", *body, spec);
  } catch (const std::exception& failure) {
    std::printf("%s: %s\n", label, failure.what());
  }
  const bool whole = result && closed_solid(result->occt());
  CHECK(whole);
  if (!whole) {
    for (const std::string& said : trace.lines()) {
      std::printf("%s trace: %s\n", label, said.c_str());
    }
    std::fflush(stdout);
    return;
  }
  const TopoDS_Shape& shelled = result->occt();
  const double made = g::volume(*result);
  std::printf("%s: wall %.4f mm3, %d faces, %d edges\n", label, made, result->face_count(), result->edge_count());
  CHECK_NEAR_TOL(made, volume, 0.005);
  // Open at both ends, hollow between them, the tube's wall solid.
  CHECK(state_of(shelled, gp_Pnt(0.0, 0.0, 0.1)) == TopAbs_OUT);
  CHECK(state_of(shelled, gp_Pnt(0.0, 0.0, 12.0)) == TopAbs_OUT);
  CHECK(state_of(shelled, gp_Pnt(0.0, 0.0, kTubeTop - 0.1)) == TopAbs_OUT);
  CHECK(state_of(shelled, gp_Pnt(kTubeRadius - 0.9 * wall, 0.0, 24.0)) == TopAbs_IN);
  CHECK(state_of(shelled, gp_Pnt(kTubeRadius - 1.1 * wall, 0.0, 24.0)) == TopAbs_OUT);
  check_thickness(label, *body, body->face(side), shelled, wall);
  // The outside as it was: the loft's side with its edges whole again.
  const int outside = face_named(*result, body->face_names(side).front());
  CHECK(outside >= 0);
  if (outside >= 0) {
    std::printf("%s: the loft's side has %d edges, %d before\n", label, edges_of(result->face(outside)), side_edges);
    CHECK(edges_of(result->face(outside)) == side_edges);
  }
  // The inside named after the shell, and the shelled body unchanged.
  bool inside_named = false;
  for (int f = 0; f < result->face_count(); ++f) {
    for (const std::string& name : result->face_names(f)) {
      inside_named = inside_named || name.compare(0, 10, "F4:offset(") == 0;
    }
  }
  CHECK(inside_named);
  CHECK(body->edge_count() == edges_before);
  CHECK(edges_of(body->occt()) == edges_before);
}

void test_rounded_1() { check_rounded(1.0, 3691.67); }
void test_rounded_2_from_the_next_corner() { check_rounded(2.0, 7187.91, 1); }

// The Rounded shell `wall` outside, its wall `volume`, from a mesh as
// check_rounded's; the loft started as lofted_body's.
void check_rounded_outside(double wall, double volume, int turned = 0) {
  const ShapePtr body = lofted_body(turned);
  if (!body) {
    return;
  }
  const int side = loft_side(*body);
  if (side < 0) {
    return;
  }
  char label[64];
  std::snprintf(label, sizeof label, "outside %g mm, start %d", wall, turned);
  const int edges_before = body->edge_count();
  const int side_edges = edges_of(body->face(side));
  g::ShellSpec spec;
  spec.faces = {g::face_name("F1", "start", outline(1).name), "F3:top"};
  spec.outside = wall;
  spec.rounded = true;
  spec.tangent_chain = true;
  const g::detail::ShellTraceCapture trace;
  ShapePtr result;
  try {
    result = g::shell("F4", *body, spec);
  } catch (const std::exception& failure) {
    std::printf("%s: %s\n", label, failure.what());
  }
  const bool whole = result && closed_solid(result->occt());
  CHECK(whole);
  if (!whole) {
    for (const std::string& said : trace.lines()) {
      std::printf("%s trace: %s\n", label, said.c_str());
    }
    std::fflush(stdout);
    return;
  }
  const TopoDS_Shape& shelled = result->occt();
  const double made = g::volume(*result);
  std::printf("%s: wall %.4f mm3, %d faces, %d edges\n", label, made, result->face_count(), result->edge_count());
  CHECK_NEAR_TOL(made, volume, 0.005);
  // The body itself is the hollow, open at both ends.
  CHECK(state_of(shelled, gp_Pnt(0.0, 0.0, 0.1)) == TopAbs_OUT);
  CHECK(state_of(shelled, gp_Pnt(0.0, 0.0, 12.0)) == TopAbs_OUT);
  CHECK(state_of(shelled, gp_Pnt(0.0, 0.0, kTubeTop - 0.1)) == TopAbs_OUT);
  CHECK(state_of(shelled, gp_Pnt(kTubeRadius - 0.1, 0.0, 24.0)) == TopAbs_OUT);
  // Round the tube and beside the plate the wall is as thick as asked for,
  // and it ends in the planes of the removed faces.
  CHECK(state_of(shelled, gp_Pnt(kTubeRadius + 0.9 * wall, 0.0, 24.0)) == TopAbs_IN);
  CHECK(state_of(shelled, gp_Pnt(kTubeRadius + 1.1 * wall, 0.0, 24.0)) == TopAbs_OUT);
  CHECK(state_of(shelled, gp_Pnt(0.0, 13.0 + 0.9 * wall, 0.5)) == TopAbs_IN);
  CHECK(state_of(shelled, gp_Pnt(0.0, 13.0 + 1.1 * wall, 0.5)) == TopAbs_OUT);
  CHECK(state_of(shelled, gp_Pnt(32.0 + 0.9 * wall, 0.0, 0.5)) == TopAbs_IN);
  CHECK(state_of(shelled, gp_Pnt(32.0 + 1.1 * wall, 0.0, 0.5)) == TopAbs_OUT);
  CHECK(state_of(shelled, gp_Pnt(kTubeRadius + 0.5 * wall, 0.0, kTubeTop + 0.1)) == TopAbs_OUT);
  CHECK(state_of(shelled, gp_Pnt(32.0 + 0.5 * wall, 0.0, -0.1)) == TopAbs_OUT);
  check_thickness(label, *body, body->face(side), shelled, wall, true);
  // The wall's inside is the body's surface: the loft's side with its edges
  // whole again.
  const TopoDS_Face loft = body->face(side);
  bool kept = false;
  for (int f = 0; f < result->face_count(); ++f) {
    if (BRepAdaptor_Surface(result->face(f), false).GetType() == GeomAbs_BSplineSurface &&
        std::abs(area_of(result->face(f)) - area_of(loft)) < 1.0e-3) {
      kept = true;
      std::printf("%s: the loft's side has %d edges, %d before\n", label, edges_of(result->face(f)), side_edges);
      CHECK(edges_of(result->face(f)) == side_edges);
    }
  }
  CHECK(kept);
  // The shelled body unchanged.
  CHECK(body->edge_count() == edges_before);
  CHECK(edges_of(body->occt()) == edges_before);
}

void test_outside_1() { check_rounded_outside(1.0, 3878.78); }
void test_outside_2() { check_rounded_outside(2.0, 7951.65); }
void test_outside_1_from_the_short_side() { check_rounded_outside(1.0, 3882.63, 6); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_loft_foot_changing_kind) {
  mitcad::geometry::catch_occt_crashes();
  test::guarded("test_rounded_1", test::test_rounded_1);
  test::guarded("test_rounded_2_from_the_next_corner", test::test_rounded_2_from_the_next_corner);
  if (test::failures == 0) {
    std::puts("test_shell_loft_foot_changing_kind: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}

MITCAD_BUNDLED_TEST(shell_loft_foot_changing_kind_outside) {
  mitcad::geometry::catch_occt_crashes();
  test::guarded("test_outside_1", test::test_outside_1);
  test::guarded("test_outside_2", test::test_outside_2);
  test::guarded("test_outside_1_from_the_short_side", test::test_outside_1_from_the_short_side);
  if (test::failures == 0) {
    std::puts("test_shell_loft_foot_changing_kind_outside: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
