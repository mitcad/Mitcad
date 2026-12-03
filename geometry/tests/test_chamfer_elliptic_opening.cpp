// SPDX-License-Identifier: MIT
// A start-face chamfer of a plate with an elliptical opening (mitcad#2993,
// GitHub mitcad/Mitcad#978), through MitCad's extrusion and chamfer.
//
// The sketch, as the report's design has it: a rectangle from (-30, -50) to
// (30, 0); an opening of an elliptical arc c12 (semiaxes 20 and 17.5 about
// (0, -22.5), its major point (-20, -22.5)) round the bottom from (-17.186,
// -13.550) to (17.186, -13.550), arcs c18 and c22 of radius 6 about
// (-12.714, -17.550) and (12.714, -17.550) up to a line c15 at y = -11.550,
// which they touch. The arcs meet the ellipse at 7.59 degrees. Extruded 10
// (F2), the start face picked for an equal distance chamfer (F3) with its
// tangent chain: both boundaries, the outline and the opening's rim. At 0.3
// it failed ("chamfer failed; the distance may be too large for the edges"):
// the kernel's walk of the ellipse's bevel went on past its guide's end at
// the corners with the arcs' bevels, where the guide (a span 0.06 long along
// the spine's straight extension, of degree 9) turned back, and the bevel's
// approximation failed. Port patch 2993 runs such a guide on straight past
// its end. 1 built (the edges in the body's order).
//
// Checks at 0.3 and 1: one valid solid; eighteen faces (ten of the plate,
// eight bevels, no corner face); the outline's bevel at the distance (the
// bottom face's outer boundary d inside the plate's) and the opening's (its
// inner boundary d outside the opening); the opening still through the
// plate (the top face untouched, with its hole); and the volume taken away
// (geometry.port.2993 says how it is worked out).

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kHeight = 10.0;
// The plate's region key in the report's design (the opening is a hole of it).
const char* const kPlate = "r{c304[c307,c305],c305[c304,c306],c306[c305,c307],c307[c306,c304]}";

// The design's points.
const gp_Pnt2d kCentre(-9.166036659780683e-11, -22.500000000053944);  // p13, the ellipse's centre
const gp_Pnt2d kMajorPoint(-20.00000000009166, -22.500000000053944);  // p14
const gp_Pnt2d kLeftMeet(-17.186175735494913, -13.54950000005395);    // p19
const gp_Pnt2d kLeftTop(-12.714039780495334, -11.54950000005395);     // p20
const gp_Pnt2d kLeftCentre(-12.714039780495334, -17.54950000005395);  // p21
const gp_Pnt2d kRightMeet(17.186175735311586, -13.54950000005395);    // p23
const gp_Pnt2d kRightTop(12.714039780312008, -11.54950000005395);     // p24
const gp_Pnt2d kRightCentre(12.714039780312008, -17.54950000005395);  // p25
constexpr double kMinor = 17.5;

double angle_of(const gp_Pnt2d& centre, const gp_Pnt2d& p) {
  return std::atan2(p.Y() - centre.Y(), p.X() - centre.X());
}

Segment line(const std::string& name, const gp_Pnt2d& a, const gp_Pnt2d& b) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = a;
  s.end = b;
  return s;
}

Segment arc(const std::string& name, const gp_Pnt2d& centre, const gp_Pnt2d& from, const gp_Pnt2d& to) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Arc;
  s.center = centre;
  s.radius = centre.Distance(from);
  s.start_angle = angle_of(centre, from);
  s.end_angle = angle_of(centre, to);
  return s;
}

// The elliptical arc counter-clockwise from p19 to p23 (round the bottom):
// its parameter angles in the frame of its major axis.
Segment ellipse_arc() {
  Segment s;
  s.name = "c12[c18,c22]";
  s.kind = SegmentKind::EllipseArc;
  s.center = kCentre;
  s.radius = kCentre.Distance(kMajorPoint);
  s.minor_radius = kMinor;
  s.rotation = angle_of(kCentre, kMajorPoint);
  const auto parameter = [&s](const gp_Pnt2d& p) {
    const double dx = p.X() - s.center.X();
    const double dy = p.Y() - s.center.Y();
    const double u = dx * std::cos(s.rotation) + dy * std::sin(s.rotation);
    const double v = -dx * std::sin(s.rotation) + dy * std::cos(s.rotation);
    return std::atan2(v / s.minor_radius, u / s.radius);
  };
  s.start_angle = parameter(kLeftMeet);
  s.end_angle = parameter(kRightMeet);
  return s;
}

Region plate_region() {
  Region region;
  region.name = kPlate;
  Loop outline;
  const gp_Pnt2d a(-30.0, -50.0), b(30.0, -50.0), c(30.0, 0.0), d(-30.0, 0.0);
  outline.segments = {line("c304[c307,c305]", a, b), line("c305[c304,c306]", b, c), line("c306[c305,c307]", c, d),
                      line("c307[c306,c304]", d, a)};
  Loop opening;
  opening.segments = {arc("c18[c12,c15]", kLeftCentre, kLeftTop, kLeftMeet), ellipse_arc(),
                      arc("c22[c12,c15]", kRightCentre, kRightMeet, kRightTop),
                      line("c15[c18,c22]", kLeftTop, kRightTop)};
  region.loops = {outline, opening};
  return region;
}

ShapePtr extruded() {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions = {plate_region()};
  spec.side1.distance = kHeight;
  return extrude_feature(spec);
}

ShapePtr chamfered(const Shape& body, double distance) {
  ChamferSet set;
  set.faces = {std::string("F2:start(") + kPlate + ")"};
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = distance;
  set.tangent_chain = true;
  return chamfer("F3", body, {set});
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

bool valid_solid(const TopoDS_Shape& shape) {
  return !shape.IsNull() && count(shape, TopAbs_SOLID) == 1 && BRepCheck_Analyzer(shape).IsValid();
}

// The body's planar face at height z, facing along the z axis.
TopoDS_Face planar_face_at(const TopoDS_Shape& body, double z) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - z) < 1e-6 &&
        std::abs(surface.Plane().Axis().Direction().Z()) > 0.999) {
      return face;
    }
  }
  return TopoDS_Face();
}

// The tight box of a wire's edges.
Bnd_Box box_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  return box;
}

bool box_is(const Bnd_Box& box, double x0, double y0, double x1, double y1, double within) {
  double bx0 = 0.0, by0 = 0.0, bz0 = 0.0, bx1 = 0.0, by1 = 0.0, bz1 = 0.0;
  box.Get(bx0, by0, bz0, bx1, by1, bz1);
  const bool ok = std::abs(bx0 - x0) <= within && std::abs(by0 - y0) <= within && std::abs(bx1 - x1) <= within &&
                  std::abs(by1 - y1) <= within;
  if (!ok) {
    std::fprintf(stderr, "box (%.6f, %.6f) to (%.6f, %.6f), expected (%.6f, %.6f) to (%.6f, %.6f)\n", bx0, by0, bx1,
                 by1, x0, y0, x1, y1);
  }
  return ok;
}

// The face's wires: the outer one and the others.
void wires_of(const TopoDS_Face& face, TopoDS_Wire& outer, std::vector<TopoDS_Wire>& inner) {
  outer = BRepTools::OuterWire(face);
  for (TopExp_Explorer it(face, TopAbs_WIRE); it.More(); it.Next()) {
    if (!it.Current().IsSame(outer)) {
      inner.push_back(TopoDS::Wire(it.Current()));
    }
  }
}

// The volume a chamfer d of the start face's edges takes away (as
// geometry.port.2993 works it out): length the start face's edges' length,
// kink the angle at which the radius 6 arcs meet the ellipse.
double taken(double d, double length, double kink) {
  double v = 0.5 * d * d * length;
  v += d * d * d / 6.0 * (2.0 * kPi - 2.0 * kink);
  v += 2.0 * d * d * d / 3.0 * std::tan(0.5 * kink);
  v -= 4.0 * d * d * d / 3.0;
  return v;
}

double kink() {
  const double arc_normal = angle_of(kLeftCentre, kLeftMeet);
  const double a = kCentre.Distance(kMajorPoint);
  const double ellipse_normal = std::atan2((kLeftMeet.Y() - kCentre.Y()) / (kMinor * kMinor),
                                           (kLeftMeet.X() - kCentre.X()) / (a * a));
  return std::abs(ellipse_normal - arc_normal);
}

void start_face_chamfered() {
  const ShapePtr body = extruded();
  CHECK(valid_solid(body->occt()));
  CHECK(count(body->occt(), TopAbs_FACE) == 10);
  const double before = volume_of(body->occt());
  CHECK(std::abs(before - 20452.424548818) < 1e-5);
  const TopoDS_Face start = planar_face_at(body->occt(), 0.0);
  CHECK(!start.IsNull());
  if (start.IsNull()) {
    return;
  }
  GProp_GProps lengths;
  BRepGProp::LinearProperties(start, lengths);
  const double length = lengths.Mass();
  // The opening's box: the ellipse's x extremes and bottom, the line.
  const double left = -20.0, right = 20.0, bottom = -40.000000000053944, top = -11.54950000005395;

  for (const double d : {0.3, 1.0}) {
    ShapePtr result;
    try {
      result = chamfered(*body, d);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "the chamfer %g of the start face failed: %s\n", d, error.what());
      ++failures;
      continue;
    }
    const TopoDS_Shape& shape = result->occt();
    CHECK(valid_solid(shape));
    CHECK(count(shape, TopAbs_FACE) == 18);
    const double removed = before - volume_of(shape);
    const double expected = taken(d, length, kink());
    std::printf("chamfer %g: %.6f taken away, expected %.6f\n", d, removed, expected);
    CHECK(std::abs(removed - expected) <= 2e-3 * d);

    // Both boundaries bevelled at the distance: the start face's outer
    // boundary d inside the plate's outline, its hole d outside the
    // opening's.
    const TopoDS_Face bevelled = planar_face_at(shape, 0.0);
    CHECK(!bevelled.IsNull());
    if (!bevelled.IsNull()) {
      TopoDS_Wire outer;
      std::vector<TopoDS_Wire> inner;
      wires_of(bevelled, outer, inner);
      CHECK(inner.size() == 1);
      CHECK(box_is(box_of(outer), -30.0 + d, -50.0 + d, 30.0 - d, -d, 1e-6));
      if (inner.size() == 1) {
        CHECK(box_is(box_of(inner.front()), left - d, bottom - d, right + d, top + d, 2e-4));
      }
    }
    // The opening intact: the top face as the extrusion made it, the
    // outline and the opening.
    const TopoDS_Face end = planar_face_at(shape, kHeight);
    CHECK(!end.IsNull());
    if (!end.IsNull()) {
      TopoDS_Wire outer;
      std::vector<TopoDS_Wire> inner;
      wires_of(end, outer, inner);
      CHECK(inner.size() == 1);
      CHECK(box_is(box_of(outer), -30.0, -50.0, 30.0, 0.0, 1e-6));
      if (inner.size() == 1) {
        CHECK(box_is(box_of(inner.front()), left, bottom, right, top, 1e-5));
      }
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_elliptic_opening) {
  test::guarded("start_face_chamfered", test::start_face_chamfered);
  if (test::failures == 0) {
    std::printf("chamfer_elliptic_opening: all checks passed\n");
  }
  return test::failures == 0 ? 0 : 1;
}
