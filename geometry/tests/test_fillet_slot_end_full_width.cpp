// SPDX-License-Identifier: MIT
// The end of a slot rounded over its whole width from both its corners
// (mitcad#6209, three parts of a reported assembly): a slot 4 wide whose
// two inside edges at its end wall are rounded with 2. The two roundings
// touch along the middle line of the wall, which vanishes; they lie on one
// cylinder, the slot's round end. The kernel's build of both at once failed
// and the fillet was built 0.1 % smaller, two cylinders 0.004 mm apart; now
// one after the other at the exact size (groups_apart in dressup.cpp).
//
// The slot in a block, and the reported shape: a shaft of radius 5.5 with a
// flat notch 4 wide on either side, whose end wall ends at the shaft's
// round, the four edges in one fillet. The shaft's circle starts on the x
// axis, so its seam ends in the middle of the end wall of a notch on +x,
// where the two roundings touch: the kernel builds the four edges at once
// but left that wall as a face without area between two round faces. Then
// they are rounded again with the seam moved away (without_strip_at_seam).
// With the notches on the y axis no seam ends there.

#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 2.0; // half the slot's width

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props, 1e-9, true);
  return props.Mass();
}

// The region extruded from z = start to z = end, its curves c1, c2 and on.
ShapePtr extruded(const std::string& feature, Region region, double start, double end) {
  region.name = "r1";
  int curve = 0;
  for (Segment& segment : region.loops[0].segments) {
    segment.name = "c" + std::to_string(++curve);
  }
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = {std::move(region)};
  spec.start = start;
  spec.end = end;
  return extrude(spec);
}

ShapePtr cut(const ShapePtr& body, const ShapePtr& tool) {
  return boolean(BooleanOp::Cut, {body.get()}, *tool).pieces.at(0).shape;
}

// Every face of `shape`: its name, kind of surface, area and box (for a
// result with other faces than expected).
void print_faces(const Shape& shape) {
  for (int f = 0; f < shape.face_count(); ++f) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(shape.face(f), props);
    Bnd_Box box;
    BRepBndLib::Add(shape.face(f), box);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    if (!box.IsVoid()) {
      box.Get(x0, y0, z0, x1, y1, z1);
    }
    const auto& names = shape.face_names(f);
    std::printf("  face %d %s: surface kind %d, %.9g mm2, (%.6f %.6f %.6f) to (%.6f %.6f %.6f)\n", f,
                names.empty() ? "unnamed" : names.front().c_str(),
                static_cast<int>(BRepAdaptor_Surface(shape.face(f), false).GetType()), props.Mass(), x0, y0, z0, x1,
                y1, z1);
  }
}

// The names of the straight edges at height `z` along x at y = -2 or 2 whose
// middle lies at |x| of `x`: a slot's end wall across z. With `along_y` x
// and y the other way round.
std::vector<std::string> wall_edges(const Shape& body, double z, double x, bool along_y = false) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body.edge(e));
    if (curve.GetType() != GeomAbs_Line) {
      continue;
    }
    gp_Pnt a = curve.Value(curve.FirstParameter());
    gp_Pnt b = curve.Value(curve.LastParameter());
    if (along_y) {
      a = gp_Pnt(a.Y(), a.X(), a.Z());
      b = gp_Pnt(b.Y(), b.X(), b.Z());
    }
    if (std::abs(a.Z() - z) < 1e-7 && std::abs(b.Z() - z) < 1e-7 && std::abs(a.Y() - b.Y()) < 1e-7 &&
        std::abs(std::abs(a.Y()) - 2.0) < 1e-7 && std::abs(std::abs(a.X() + b.X()) / 2.0 - x) < 1e-6) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

// Rounds `edges` of `body` with half the slot's width: at the exact size,
// without a note, adding `added`, with `ends` faces of that radius.
void check_round_ends(const char* label, const ShapePtr& body, const std::vector<std::string>& edges, double added,
                      int ends) {
  CHECK(static_cast<int>(edges.size()) == 2 * ends);
  const double before = volume_of(*body);
  FilletSet set;
  set.radius = kRadius;
  set.edges = edges;
  const ShapePtr made = fillet("F9", *body, {set});
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  int round = 0;
  for (int f = 0; f < made->face_count(); ++f) {
    const BRepAdaptor_Surface surface(made->face(f), false);
    if (surface.GetType() == GeomAbs_Cylinder && surface.Cylinder().Radius() < 0.75 * 5.5) {
      CHECK_NEAR_TOL(surface.Cylinder().Radius(), kRadius, 1e-9);
      ++round;
    }
  }
  std::string notes;
  for (const std::string& note : made->notes()) {
    notes += (notes.empty() ? "" : "; ") + note;
  }
  std::printf("%s: %.9f mm3 added (%.9f expected), %d faces, %d of the slot's radius, notes: %s\n", label,
              volume_of(*made) - before, added, made->face_count(), round, notes.c_str());
  CHECK(made->notes().empty());
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  CHECK_NEAR_TOL(volume_of(*made) - before, added, 1e-6);
  CHECK(round == ends);
  // Each end wall is gone, its place taken by one round face.
  CHECK(made->face_count() == body->face_count());
  if (round != ends || made->face_count() != body->face_count()) {
    std::printf("%s: %d faces before, after:\n", label, body->face_count());
    print_faces(*made);
  }
}

// A block 20 x 20 x 40 with a slot 4 wide, open at x = 10 and at the top.
void test_slot_in_a_block() {
  const ShapePtr block = extruded("F1", rectangle_region(-10, -10, 20, 20), 0.0, 40.0);
  const ShapePtr body = cut(block, extruded("F2", rectangle_region(4, -2, 10, 4), 10.0, 50.0));
  check_round_ends("block", body, wall_edges(*body, 10.0, 7.0), 6.0 * (8.0 - 2.0 * kPi), 1);
}

// The shaft, its notches from |x| = 3 out, or with `along_y` from |y| = 3.
void check_notches_in_a_shaft(bool along_y) {
  const ShapePtr shaft = extruded("F1", circle_region(0, 0, 5.5), 0.0, 30.0);
  const auto notch = [along_y](double from) {
    return along_y ? rectangle_region(-2, from, 4, 7) : rectangle_region(from, -2, 7, 4);
  };
  const ShapePtr one = cut(shaft, extruded("F2", notch(3.0), 10.0, 40.0));
  const ShapePtr body = cut(one, extruded("F3", notch(-10.0), 10.0, 40.0));
  // What one end adds: over the slot's width, the height of the round end
  // below its flat times how far the shaft goes on past the notch's floor
  // (y = 2 sin t, by Simpson's rule).
  const auto part = [](double t) {
    const double y = 2.0 * std::sin(t);
    const double c = 2.0 * std::cos(t);
    return (2.0 - c) * (std::sqrt(5.5 * 5.5 - y * y) - 3.0) * c;
  };
  const int n = 2000;
  const double h = kPi / n;
  double sum = part(-kPi / 2.0) + part(kPi / 2.0);
  for (int k = 1; k < n; ++k) {
    sum += (k % 2 != 0 ? 4.0 : 2.0) * part(-kPi / 2.0 + k * h);
  }
  const double added = 2.0 * sum * h / 3.0;
  const std::vector<std::string> edges =
      wall_edges(*body, 10.0, (3.0 + std::sqrt(5.5 * 5.5 - 4.0)) / 2.0, along_y);
  check_round_ends(along_y ? "shaft, notches on y" : "shaft, notches on x", body, edges, added, 2);
  // As the imports ask for it.
  const ContactLineRidesScope rides;
  check_round_ends(along_y ? "shaft, notches on y, on the contact lines" : "shaft, notches on x, on the contact lines",
                   body, edges, added, 2);
}

void test_notches_over_the_seam() { check_notches_in_a_shaft(false); }

void test_notches_beside_the_seam() { check_notches_in_a_shaft(true); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_slot_end_full_width) {
  test::guarded("test_slot_in_a_block", test::test_slot_in_a_block);
  test::guarded("test_notches_over_the_seam", test::test_notches_over_the_seam);
  test::guarded("test_notches_beside_the_seam", test::test_notches_beside_the_seam);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all tests passed\n");
  return 0;
}
