// SPDX-License-Identifier: MIT
// A chamfer that keeps the strips its exact size leaves (mitcad#5849). The
// fixture is mitcad#1783's: a disc of radius 31.5, 3 thick, with a regular
// octagon prism on it whose corners lie on the disc's rim, so that the
// disc's top is left as eight segments between the octagon's sides and the
// rim, each R (1 - cos 22.5 degrees) wide at its side's middle and ending in
// a point at the side's ends. The octagon's feet are chamfered 0.001 mm
// narrower than the segments are wide: the bevel goes past the segments
// near the corners and leaves a sliver of each by its side's middle.
//
// chamfer() takes the slivers away with the segments (mitcad#1783: a
// chamfer about as wide as its face takes all of it). chamfer_keeping_strips
// with strips of 1e-5 mm kept leaves them, as the exact shape has them: the
// eight slivers stay on the disc's top, each named after its segment, the
// volume the exact shape's. Asked to keep only strips wider than the slivers
// it takes them away as chamfer() does, and a chamfer that leaves no strip
// (as wide as the segments, or wider) is chamfer()'s. An importer's replay
// asks for it: the reported design of mitcad#5849 keeps a strip 0.00009 mm
// wide beside a chamfer of 3 mm on a face 0.00009 mm wider, where a later
// cut meets it (its design row, `b8695c61` in tools/cli/f3d-designs/).

#include <algorithm>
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
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <gp_Pln.hxx>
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

constexpr double kDiscRadius = 31.5;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props, 1e-10, true);
  return props.Mass();
}

bool valid(const Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

// (check.hpp's extrude, circle and faces_named are defined in test_main.cpp,
// which only test_geometry links: this bundle has its own.)

// The regions extruded along +Z from z = start to z = end.
ShapePtr prism_z(const std::string& feature, std::vector<Region> regions, double start, double end) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = std::move(regions);
  spec.start = start;
  spec.end = end;
  return mitcad::geometry::extrude(spec);
}

// A circle c<curve> about (cx, cy).
Region disc_circle(int curve, double cx, double cy, double radius) {
  Region region = circle_region(cx, cy, radius);
  region.loops[0].segments[0].name = "c" + std::to_string(curve);
  region.name = "r{c" + std::to_string(curve) + "}";
  return region;
}

// The number of faces that carry this name among theirs.
int faces_with(const Shape& shape, const std::string& name) {
  int count = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const NameList& names = shape.face_names(f);
    count += std::find(names.begin(), names.end(), name) != names.end() ? 1 : 0;
  }
  return count;
}

// A closed polygon c<first>.. through the points.
Region polygon(int first, const std::vector<gp_Pnt2d>& points) {
  Region region;
  Loop loop;
  std::string name = "r{";
  for (std::size_t i = 0; i < points.size(); ++i) {
    Segment segment;
    segment.name = "c" + std::to_string(first + static_cast<int>(i));
    segment.start = points[i];
    segment.end = points[(i + 1) % points.size()];
    loop.segments.push_back(segment);
    name += (i == 0 ? "" : ",") + segment.name;
  }
  region.loops.push_back(loop);
  region.name = name + "}";
  return region;
}

// The disc with the octagon prism standing on it (mitcad#1783's fixture).
ShapePtr octagon_on_disc() {
  const ShapePtr disc = prism_z("F1", {disc_circle(1, 0, 0, kDiscRadius)}, 0, 3);
  std::vector<gp_Pnt2d> corners;
  for (int i = 0; i < 8; ++i) {
    const double a = kPi / 4 * i;
    corners.emplace_back(kDiscRadius * std::cos(a), kDiscRadius * std::sin(a));
  }
  const ShapePtr prism = prism_z("F2", {polygon(11, corners)}, 3, 20);
  return boolean(BooleanOp::Join, {disc.get()}, *prism).pieces.at(0).shape;
}

// What the chamfer of `d` of one octagon side's foot adds: the integral
// over the segment (x from the side, a = R cos 22.5 degrees, out to a + d
// or the rim) of (d + a - x) 2 sqrt(R^2 - x^2). A sliver left past a + d
// adds nothing (it lies on the disc's top).
double octagon_side_chamfer(double d) {
  const double r = kDiscRadius;
  const double a = r * std::cos(kPi / 8);
  const double b = std::min(r, a + d);
  const auto root = [r](double x) { return std::sqrt(std::max(0.0, r * r - x * x)); };
  const auto plain = [&](double x) { return 0.5 * (x * root(x) + r * r * std::asin(std::min(1.0, x / r))); };
  const auto moment = [&](double x) { return -std::pow(root(x), 3) / 3.0; };
  return 2.0 * ((d + a) * (plain(b) - plain(a)) - (moment(b) - moment(a)));
}

// The name of the edge whose middle is at p (empty when none is).
std::string edge_at(const Shape& shape, const gp_Pnt& p) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (BRep_Tool::Degenerated(shape.edge(i))) {
      continue;
    }
    const BRepAdaptor_Curve curve(shape.edge(i));
    if (curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p) < 1e-6) {
      return shape.edge_name(i);
    }
  }
  return {};
}

// The faces of the shape on the plane z = 3 facing up or down (the disc's
// top and what is left of it).
int faces_on_disc_top(const Shape& shape) {
  int count = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const BRepAdaptor_Surface surface(shape.face(f));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    GProp_GProps props;
    BRepGProp::SurfaceProperties(shape.face(f), props);
    if (std::abs(plane.Axis().Direction().Z()) > 1.0 - 1e-9 && std::abs(props.CentreOfMass().Z() - 3.0) < 1e-6) {
      ++count;
    }
  }
  return count;
}

void test_octagon_feet_keep_their_strips() {
  const ShapePtr body = octagon_on_disc();
  CHECK(valid(*body));
  CHECK(faces_on_disc_top(*body) == 8);
  const double ring = kDiscRadius * (1.0 - std::cos(kPi / 8));
  std::vector<std::string> feet;
  std::vector<std::string> segments;
  for (int i = 0; i < 8; ++i) {
    const double a = kPi / 4 * (i + 0.5);
    const double m = kDiscRadius * std::cos(kPi / 8);
    feet.push_back(edge_at(*body, gp_Pnt(m * std::cos(a), m * std::sin(a), 3)));
    CHECK(!feet.back().empty());
    // The segment's name: the foot's other face but the octagon's side.
    for (int f = 0; f < body->face_count(); ++f) {
      const BRepAdaptor_Surface surface(body->face(f));
      GProp_GProps props;
      BRepGProp::SurfaceProperties(body->face(f), props);
      const gp_Pnt c = props.CentreOfMass();
      if (surface.GetType() == GeomAbs_Plane && std::abs(c.Z() - 3.0) < 1e-6 &&
          std::abs(std::atan2(c.Y(), c.X()) - std::remainder(a, 2 * kPi)) < 1e-6) {
        segments.push_back(body->face_names(f).front());
      }
    }
  }
  CHECK(segments.size() == 8);
  const double before = volume_of(*body);
  ChamferSet bevel;
  bevel.edges = feet;
  bevel.spec.distance = ring - 1e-3;
  // chamfer(): the slivers taken away with the segments (mitcad#1783).
  const ShapePtr taken = chamfer("F3", *body, {bevel});
  CHECK(valid(*taken));
  CHECK(faces_on_disc_top(*taken) == 0);
  CHECK(taken->face_count() == 19);
  // Keeping strips of 1e-5 mm and wider: the eight slivers stay, each
  // named after its segment, the volume the exact shape's.
  const ShapePtr kept = chamfer_keeping_strips("F3", *body, {bevel}, ChamferCorner::Chamfer, {}, 1e-5);
  CHECK(valid(*kept));
  CHECK(faces_on_disc_top(*kept) == 8);
  CHECK(kept->face_count() == 27);
  CHECK(kept->notes().empty());
  CHECK(kept->infos().empty());
  CHECK_NEAR_TOL(volume_of(*kept), before + 8 * octagon_side_chamfer(ring - 1e-3), 1e-9);
  for (std::size_t i = 0; i < feet.size() && i < segments.size(); ++i) {
    CHECK(faces_with(*kept, "F3:chamfer(" + feet[i] + ")") == 1);
    CHECK(faces_with(*kept, segments[i]) == 1);
  }
  std::printf("chamfer 0.001 narrower than the segments: %d faces taken away, %d kept\n",
              faces_on_disc_top(*body) - faces_on_disc_top(*taken), faces_on_disc_top(*kept));
  // Keeping only strips wider than the slivers (at most 0.001 wide): taken
  // away as chamfer() takes them.
  const ShapePtr wider = chamfer_keeping_strips("F3", *body, {bevel}, ChamferCorner::Chamfer, {}, 1e-2);
  CHECK(valid(*wider));
  CHECK(faces_on_disc_top(*wider) == 0);
  CHECK(wider->face_count() == 19);
  // No strip left (as wide as the segments, and wider): chamfer()'s.
  for (const double d : {ring, ring + 1e-3}) {
    ChamferSet whole;
    whole.edges = feet;
    whole.spec.distance = d;
    const ShapePtr out = chamfer_keeping_strips("F3", *body, {whole}, ChamferCorner::Chamfer, {}, 1e-5);
    CHECK(valid(*out));
    CHECK(faces_on_disc_top(*out) == 0);
    CHECK(out->face_count() == 19);
    CHECK_NEAR_TOL(volume_of(*out), before + 8 * octagon_side_chamfer(d), 1e-9);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_keeping_strips) {
  test::guarded("an octagon's feet chamfered a little narrower than the segments keep their strips",
                test::test_octagon_feet_keep_their_strips);
  if (test::failures == 0) {
    std::puts("test_chamfer_keeping_strips: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
