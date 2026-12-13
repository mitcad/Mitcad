// SPDX-License-Identifier: MIT
// A slot whose end touches a rounded corner's band from inside, and a
// rounding far from it (mitcad#4363, after mitcad#4111).
//
// A plate 60 by 60, 10 thick (F1), and on it a raised square 0.1 high
// (F2), x and y 5..55, its corner at (55, 55) rounded with 10 about
// (45, 45). A diagonal slot of radius 1.5 (F3) is cut from z 5 up through
// the raised square, its end's centre 8.5 from the corner's centre along
// the diagonal: the end's circle touches the corner's arc from inside at
// one point. The cut leaves the body touching itself along the vertical
// line there (z 10..10.1): the corner's band is split in two at the line,
// which the slot's end face holds inside as an internal edge.
//
// A rounding of a vertical edge of the plate at the far corner (0, 0)
// takes the edge's 2.5752 mm3 and adds one face. It ran on the body with
// the line left out of the slot's end face (mitcad#4111, for a dressup
// that reaches such a line), and the fillet's join of faces on one surface
// afterwards joined the band's two pieces into one face, far from the
// rounded edge: the line was lost. The rounding reaches no such line, so
// it works on the body as it is: the band stays in two pieces.
//
// Run with `--probe` it prints the faces' counts and the internal edges.

#include <cmath>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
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

bool g_probe = false;

constexpr double kPi = 3.14159265358979323846;
constexpr double kCorner = 10.0; // the raised square's corner radius
constexpr double kSlot = 1.5;    // the slot's radius
constexpr double kRound = 2.0;   // the far rounding's radius

Segment line(const std::string& name, const gp_Pnt2d& a, const gp_Pnt2d& b) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = a;
  s.end = b;
  return s;
}

// The arc about `center` from angle a1 counter-clockwise to a2.
Segment arc(const std::string& name, const gp_Pnt2d& center, double radius, double a1, double a2) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Arc;
  s.center = center;
  s.radius = radius;
  s.start_angle = a1;
  s.end_angle = a2;
  s.start = gp_Pnt2d(center.X() + radius * std::cos(a1), center.Y() + radius * std::sin(a1));
  s.end = gp_Pnt2d(center.X() + radius * std::cos(a2), center.Y() + radius * std::sin(a2));
  return s;
}

Region region(const std::string& name, const std::vector<Segment>& segments) {
  Region r;
  r.name = name;
  Loop loop;
  loop.segments = segments;
  r.loops.push_back(loop);
  return r;
}

ShapePtr prism(const std::string& feature, const Region& profile, double start, double end) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame = Frame();
  spec.direction = gp_Dir(0, 0, 1);
  spec.regions = {profile};
  spec.start = start;
  spec.end = end;
  return extrude(spec);
}

ShapePtr plate() {
  return prism("F1",
               region("r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}",
                      {line("c1[c4,c2]", gp_Pnt2d(0, 0), gp_Pnt2d(60, 0)),
                       line("c2[c1,c3]", gp_Pnt2d(60, 0), gp_Pnt2d(60, 60)),
                       line("c3[c2,c4]", gp_Pnt2d(60, 60), gp_Pnt2d(0, 60)),
                       line("c4[c3,c1]", gp_Pnt2d(0, 60), gp_Pnt2d(0, 0))}),
               0.0, 10.0);
}

// The raised square, its corner at (55, 55) rounded.
ShapePtr raised_square() {
  return prism("F2",
               region("r{c5[c9,c6],c6[c5,c7],c7[c6,c8],c8[c7,c9],c9[c8,c5]}",
                      {line("c5[c9,c6]", gp_Pnt2d(5, 5), gp_Pnt2d(55, 5)),
                       line("c6[c5,c7]", gp_Pnt2d(55, 5), gp_Pnt2d(55, 45)),
                       arc("c7[c6,c8]", gp_Pnt2d(45, 45), kCorner, 0.0, 0.5 * kPi),
                       line("c8[c7,c9]", gp_Pnt2d(45, 55), gp_Pnt2d(5, 55)),
                       line("c9[c8,c5]", gp_Pnt2d(5, 55), gp_Pnt2d(5, 5))}),
               10.0, 10.1);
}

// The diagonal slot, its end's circle inside the corner's arc touching it.
ShapePtr slot() {
  const double s = std::sqrt(0.5);
  const double reach = kCorner - kSlot; // the end's centre from the corner's
  const gp_Pnt2d end(45.0 + reach * s, 45.0 + reach * s);
  const gp_Pnt2d start(end.X() - 12.0 * s, end.Y() - 12.0 * s);
  // (Across the slot: (-s, s).)
  const gp_Pnt2d p1(start.X() + kSlot * s, start.Y() - kSlot * s);
  const gp_Pnt2d p2(end.X() + kSlot * s, end.Y() - kSlot * s);
  const gp_Pnt2d p4(start.X() - kSlot * s, start.Y() + kSlot * s);
  return prism("F3",
               region("r{c10[c13,c11],c11[c10,c12],c12[c11,c13],c13[c12,c10]}",
                      {line("c10[c13,c11]", p1, p2), arc("c11[c10,c12]", end, kSlot, -0.25 * kPi, 0.75 * kPi),
                       line("c12[c11,c13]", gp_Pnt2d(end.X() - kSlot * s, end.Y() + kSlot * s), p4),
                       arc("c13[c12,c10]", start, kSlot, 0.75 * kPi, 1.75 * kPi)}),
               5.0, 10.1);
}

ShapePtr only_piece(const BooleanResult& result) {
  CHECK(result.pieces.size() == 1);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

ShapePtr slotted_body() {
  const ShapePtr base = plate();
  const ShapePtr raised = raised_square();
  const ShapePtr joined = only_piece(boolean(BooleanOp::Join, {base.get()}, *raised));
  if (!joined) {
    return nullptr;
  }
  const ShapePtr tool = slot();
  return only_piece(boolean(BooleanOp::Cut, {joined.get()}, *tool));
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

bool closed_solid(const TopoDS_Shape& shape) {
  if (shape.IsNull() || count(shape, TopAbs_SOLID) != 1) {
    return false;
  }
  for (TopExp_Explorer shell(shape, TopAbs_SHELL); shell.More(); shell.Next()) {
    if (!BRep_Tool::IsClosed(shell.Current())) {
      return false;
    }
  }
  return BRepCheck_Analyzer(shape).IsValid();
}

// The faces on the corner's cylinder (radius 10 about (45, 45)): the band.
int band_faces(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()), false);
    if (surface.GetType() != GeomAbs_Cylinder) {
      continue;
    }
    const gp_Cylinder cylinder = surface.Cylinder();
    const gp_Pnt axis = cylinder.Location();
    if (std::abs(cylinder.Radius() - kCorner) < 1e-6 && std::hypot(axis.X() - 45.0, axis.Y() - 45.0) < 1e-6) {
      ++n;
    }
  }
  return n;
}

// Internal edges (occurrences) of the shape's faces.
int internal_edges(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      if (e.Current().Orientation() == TopAbs_INTERNAL) {
        ++n;
        if (g_probe) {
          const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
          const gp_Pnt a = curve.Value(curve.FirstParameter());
          const gp_Pnt b = curve.Value(curve.LastParameter());
          std::printf("  internal edge (%.4f, %.4f, %.4f) - (%.4f, %.4f, %.4f)\n", a.X(), a.Y(), a.Z(), b.X(), b.Y(),
                      b.Z());
        }
      }
    }
  }
  return n;
}

// The body's straight edge from a to b (either way), by name; empty for
// none.
std::string edge_between(const Shape& body, const gp_Pnt& a, const gp_Pnt& b) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body.edge(e));
    if (curve.GetType() != GeomAbs_Line) {
      continue;
    }
    const gp_Pnt p = curve.Value(curve.FirstParameter());
    const gp_Pnt q = curve.Value(curve.LastParameter());
    if ((p.Distance(a) < 1e-6 && q.Distance(b) < 1e-6) || (p.Distance(b) < 1e-6 && q.Distance(a) < 1e-6)) {
      return body.edge_name(e);
    }
  }
  return {};
}

void probe(const char* what, const TopoDS_Shape& shape) {
  if (g_probe) {
    std::printf("%s: closed valid solid %d, faces %d, band faces %d, volume %.6f\n", what,
                closed_solid(shape) ? 1 : 0, count(shape, TopAbs_FACE), band_faces(shape), volume_of(shape));
    internal_edges(shape);
  }
}

// The cut: the band in two pieces at the slot's end, the line between them
// inside the slot's end face.
void test_slot_end_splits_the_band() {
  const ShapePtr body = slotted_body();
  if (!body) {
    return;
  }
  probe("slotted", body->occt());
  CHECK(closed_solid(body->occt()));
  CHECK(band_faces(body->occt()) == 2);
  CHECK(internal_edges(body->occt()) >= 1);
}

// The far rounding: one face more, the band as it was.
void test_far_rounding_keeps_the_band_split() {
  const ShapePtr body = slotted_body();
  if (!body) {
    return;
  }
  const TopoDS_Shape& before = body->occt();
  const std::string edge = edge_between(*body, gp_Pnt(0, 0, 0), gp_Pnt(0, 0, 10));
  CHECK(!edge.empty());
  if (edge.empty()) {
    return;
  }
  FilletSet set;
  set.edges = {edge};
  set.radius = kRound;
  try {
    const ShapePtr rounded = fillet("F4", *body, {set});
    const TopoDS_Shape& after = rounded->occt();
    probe("rounded", after);
    CHECK(closed_solid(after));
    CHECK(count(after, TopAbs_FACE) == count(before, TopAbs_FACE) + 1);
    CHECK(band_faces(after) == band_faces(before));
    CHECK(internal_edges(after) == internal_edges(before));
    // (A convex corner's rounding: kRound^2 (1 - pi/4) 10.)
    const double taken = volume_of(before) - volume_of(after);
    CHECK(std::abs(taken - kRound * kRound * (1.0 - 0.25 * kPi) * 10.0) < 1e-4);
  } catch (const std::exception& error) {
    std::printf("the far rounding failed: %s\n", error.what());
    CHECK(false);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(fillet_touching_slot_end) {
  for (int i = 1; i < argc; ++i) {
    if (std::strcmp(argv[i], "--probe") == 0) {
      test::g_probe = true;
    }
  }
  test::guarded("test_slot_end_splits_the_band", test::test_slot_end_splits_the_band);
  test::guarded("test_far_rounding_keeps_the_band_split", test::test_far_rounding_keeps_the_band_split);
  if (test::failures == 0) {
    std::puts("test_fillet_touching_slot_end: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
