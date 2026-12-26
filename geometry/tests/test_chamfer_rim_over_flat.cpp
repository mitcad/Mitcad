// SPDX-License-Identifier: MIT
// A shaft's end bevelled deeper than the flat in it (mitcad#6219, two parts
// of a reported assembly): MitCad's chamfer of the rim's arcs on both sides
// of the flat and of the whole circle at the shaft's other end, in one
// feature. The bevel goes on over the flat as one cone (port patch 6219;
// its own test is geometry.port.6219), and the pieces the side's seam parts
// are joined into one face.
//
// The shaft is a revolution about y, as the reported parts have it: radius
// 15, 780 long, a centre hole, a keyway 10 wide and 5 deep on -x and a flat
// 1.5 deep on -z; the seam lies on +x, in the longer arc. The body wanted is
// the same shaft revolved with its ends bevelled and cut by the same tools.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/revolve.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kShaftRadius = 15.0;
constexpr double kShaftLength = 780.0;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props, 1e-9, true);
  return props.Mass();
}

// The polygon through `corners` turned about the y axis.
ShapePtr turned(const std::string& feature, const std::vector<gp_Pnt2d>& corners) {
  Region region;
  region.name = "r1";
  region.loops.emplace_back();
  for (std::size_t i = 0; i < corners.size(); ++i) {
    Segment line;
    line.name = "c" + std::to_string(i + 1);
    line.start = corners[i];
    line.end = corners[(i + 1) % corners.size()];
    region.loops.front().segments.push_back(line);
  }
  RevolveSpec spec;
  spec.feature = feature;
  spec.regions = {std::move(region)};
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0));
  spec.angle1 = 2.0 * kPi;
  return revolve(spec);
}

// The rectangle from (x, y) extruded from z = start to z = end.
ShapePtr box(const std::string& feature, double x, double y, double width, double height, double start, double end) {
  Region region = rectangle_region(x, y, width, height);
  region.name = "r1";
  int curve = 0;
  for (Segment& segment : region.loops.front().segments) {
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

// `blank` with the centre hole, the keyway and the flat.
ShapePtr machined(const ShapePtr& blank) {
  const ShapePtr hole = turned("F2", {{0, -5}, {6.918, -5}, {6.918, 30}, {0, 30}});
  const ShapePtr keyway = box("F3", -20, -5, 10, 55, -5, 5);
  const ShapePtr flat = box("F4", -20, -5, 40, 65, -20, -13.5);
  return cut(cut(cut(blank, hole), keyway), flat);
}

// The names of the edges of the shaft's radius at its two ends.
std::vector<std::string> rim_edges(const Shape& body) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body.edge(e));
    if (curve.GetType() != GeomAbs_Circle || std::abs(curve.Circle().Radius() - kShaftRadius) > 1e-7) {
      continue;
    }
    const double y = curve.Circle().Location().Y();
    if (std::abs(y) < 1e-7 || std::abs(y - kShaftLength) < 1e-7) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

int cones_of(const Shape& shape) {
  int cones = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    cones += BRepAdaptor_Surface(shape.face(f), false).GetType() == GeomAbs_Cone ? 1 : 0;
  }
  return cones;
}

void check_shaft_end(double distance) {
  const double r = kShaftRadius;
  const double l = kShaftLength;
  const double d = distance;
  const ShapePtr body = machined(turned("F1", {{0, 0}, {r, 0}, {r, l}, {0, l}}));
  const ShapePtr wanted = machined(turned("F1", {{0, 0}, {r - d, 0}, {r, d}, {r, l - d}, {r - d, l}, {0, l}}));
  // Three arcs at the end with the flat (the seam parts the longer one), and
  // the circle at the other.
  const std::vector<std::string> edges = rim_edges(*body);
  CHECK(edges.size() == 4);
  const double before = volume_of(*body);
  ChamferSet set;
  set.edges = edges;
  set.spec.distance = distance;
  const ShapePtr made = chamfer("F9", *body, {set});
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const double taken = before - volume_of(*made);
  const double exact = before - volume_of(*wanted);
  std::printf("bevelled %.1f: %.9f mm3 taken (%.9f expected), %d faces (%d expected), %d cones\n", distance, taken,
              exact, made->face_count(), wanted->face_count(), cones_of(*made));
  for (const std::string& note : made->notes()) {
    std::printf("  note: %s\n", note.c_str());
  }
  CHECK(made->notes().empty());
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  CHECK_NEAR_TOL(taken, exact, 1e-5);
  CHECK(made->face_count() == wanted->face_count());
  CHECK(cones_of(*made) == 2);
  // The input as it was.
  CHECK_NEAR_TOL(volume_of(*body), before, 1e-12);
}

void test_reported_bevel() { check_shaft_end(2.0); }

void test_deeper_bevel() { check_shaft_end(3.0); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_rim_over_flat) {
  test::guarded("test_reported_bevel", test::test_reported_bevel);
  test::guarded("test_deeper_bevel", test::test_deeper_bevel);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all tests passed\n");
  return 0;
}
