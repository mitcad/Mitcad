// SPDX-License-Identifier: MIT
// How faces are made of straight lines, for sketches on general cones and
// cylinders (mitcad#4290, GitHub #1479), on lofted surfaces:
// - a ruled loft from a half circle of radius 20 at z = 0 to the point
//   (10, 0, 40), off the circle's axis: a general cone with its apex there,
//   its curve across the lines through the face's middle, the normal out
//   of the face square to the line there;
// - a ruled loft between a half ellipse and the same moved along
//   (5, 0, 20): a general cylinder along that direction;
// - a smooth loft through three circles of radii 10, 15 and 10: bent;
// - a ruled loft between two skew lines: twisted;
// - a region on the general cone, between two of its lines and two of its
//   circles, raised 1.5 along the face's normals (face_emboss): one valid
//   solid, its foot, top and walls named, its volume the foot's area times
//   the height within the face's bend (12 per cent); sunk, the same below
//   the face;
// - a band between two lines (ruled_bands): one face named after the curve;
// - a tapered region (mitcad#4312) on a ruled loft between two half circles
//   of radius 20 (its lines side by side, a cylinder of revolution only
//   the lines make): between its lines at pi/3 and 2 pi/3 and its circles
//   at z = 10 and 20, raised and sunk 1 along the face's normals with the
//   tops the model gives for a 5 degree taper (the loops moved 1 tan 5
//   degrees outwards on the moved surface); one valid solid, its faces
//   named, and each wall's top edge leaning 5 degrees from the face's
//   normal at the middle of its foot, within 0.01 degrees.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/face_rulings.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kRulingsPi = 3.14159265358979323846;

// An arc of an ellipse (a circle when the radii are equal) in a plane
// parallel to XY, from `first` to `last` about `center`; `down` runs it
// clockwise as seen from +Z.
g::PathCurve conic(const std::string& name, const gp_Pnt& center, double major, double minor, double first,
                   double last, bool down = false) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Conic;
  piece.curve.center = center;
  piece.curve.normal = down ? gp_Dir(0, 0, -1) : gp_Dir(0, 0, 1);
  piece.curve.x_axis = gp_Dir(1, 0, 0);
  piece.curve.major = major;
  piece.curve.minor = minor;
  piece.curve.first = first;
  piece.curve.last = last;
  piece.curve.closed = false;
  return piece;
}

g::PathCurve segment(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

g::LoftSection chain(const g::Path& curves, bool planar) {
  g::LoftSection section;
  section.kind = g::LoftSection::Kind::Chain;
  section.chain = curves;
  if (planar) {
    section.normal = gp_Dir(0, 0, 1);
  }
  return section;
}

g::LoftSection point(const gp_Pnt& p) {
  g::LoftSection section;
  section.kind = g::LoftSection::Kind::Point;
  section.point = p;
  return section;
}

g::ShapePtr lofted(std::vector<g::LoftSection> sections, bool ruled) {
  g::LoftSpec spec;
  spec.feature = "F5";
  spec.sections = std::move(sections);
  spec.solid = false;
  spec.ruled = ruled;
  return g::loft(spec);
}

// The name of the shape's first face.
std::string first_face(const g::Shape& shape) {
  return shape.face_count() > 0 && !shape.face_names(0).empty() ? shape.face_names(0).front() : std::string();
}

bool has_face_named(const g::Shape& shape, const std::string& name) {
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& held : shape.face_names(i)) {
      if (held == name) {
        return true;
      }
    }
  }
  return false;
}

double volume_of(const g::Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

// The area of the shape's faces named `name`.
double area_named(const g::Shape& shape, const std::string& name) {
  double area = 0.0;
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& held : shape.face_names(i)) {
      if (held == name) {
        GProp_GProps props;
        BRepGProp::SurfaceProperties(shape.face(i), props);
        area += props.Mass();
      }
    }
  }
  return area;
}

int solids_of(const g::Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

const gp_Pnt kApex(10, 0, 40);

// The general cone: a ruled loft from the half circle of radius 20 about
// the origin to the apex.
g::ShapePtr general_cone() {
  return lofted({chain({conic("c1", gp_Pnt(0, 0, 0), 20, 20, 0, kRulingsPi)}, true), point(kApex)}, true);
}

// The cone's point at the fraction `s` of the way from the circle to the
// apex, at the angle `theta` of the circle.
gp_Pnt on_cone(double s, double theta) {
  const gp_XYZ base(20 * std::cos(theta), 20 * std::sin(theta), 0);
  return gp_Pnt(base * (1 - s) + kApex.XYZ() * s);
}

void test_general_cone() {
  const g::ShapePtr cone = general_cone();
  const std::string face = first_face(*cone);
  CHECK(!face.empty());
  const g::FaceRulings rulings = g::face_rulings(*cone, face);
  std::printf("general cone: kind %d, apex %.9g %.9g %.9g, %zu poles\n", static_cast<int>(rulings.kind),
              rulings.apex.X(), rulings.apex.Y(), rulings.apex.Z(), rulings.poles.size());
  CHECK(rulings.kind == g::FaceRulings::Kind::Cone);
  // The apex is the point nearest to all of the face's lines, whose
  // directions are measured on it, and a face passes for a cone when they
  // miss it by less than 1e-5 of its size (some 5e-4 mm here).
  std::printf("general cone: the apex off by %.2e mm\n", rulings.apex.Distance(kApex));
  CHECK(rulings.apex.Distance(kApex) < 1e-4);
  CHECK(rulings.degree >= 1);
  CHECK(rulings.poles.size() >= 2);
  CHECK(rulings.knots.size() == rulings.poles.size() + static_cast<std::size_t>(rulings.degree) + 1);
  // The normal square to the line from the middle point to the apex.
  const gp_Vec line(rulings.point, kApex);
  CHECK(std::abs(line.Normalized().Dot(gp_Vec(rulings.normal))) < 1e-6);
}

void test_general_cylinder() {
  const gp_Vec along(5, 0, 20);
  const gp_Pnt moved = gp_Pnt(0, 0, 0).Translated(along);
  const g::ShapePtr sheet = lofted({chain({conic("c1", gp_Pnt(0, 0, 0), 30, 10, 0, kRulingsPi)}, true),
                                    chain({conic("c2", moved, 30, 10, 0, kRulingsPi)}, true)},
                                   true);
  const g::FaceRulings rulings = g::face_rulings(*sheet, first_face(*sheet));
  std::printf("general cylinder: kind %d, direction %.9g %.9g %.9g\n", static_cast<int>(rulings.kind),
              rulings.direction.X(), rulings.direction.Y(), rulings.direction.Z());
  CHECK(rulings.kind == g::FaceRulings::Kind::Cylinder);
  CHECK(std::abs(std::abs(gp_Vec(rulings.direction).Dot(along.Normalized())) - 1.0) < 1e-7);
}

void test_bent_and_twisted() {
  const g::ShapePtr bulge = lofted({chain({conic("c1", gp_Pnt(0, 0, 0), 10, 10, 0, kRulingsPi)}, true),
                                    chain({conic("c2", gp_Pnt(0, 0, 10), 15, 15, 0, kRulingsPi)}, true),
                                    chain({conic("c3", gp_Pnt(0, 0, 20), 10, 10, 0, kRulingsPi)}, true)},
                                   false);
  const g::FaceRulings bent = g::face_rulings(*bulge, first_face(*bulge));
  std::printf("bulge: kind %d\n", static_cast<int>(bent.kind));
  CHECK(bent.kind == g::FaceRulings::Kind::Bent);
  const g::ShapePtr saddle =
      lofted({chain({segment("c1", gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0))}, false),
              chain({segment("c2", gp_Pnt(0, 0, 10), gp_Pnt(0, 10, 10))}, false)},
             true);
  const g::FaceRulings twisted = g::face_rulings(*saddle, first_face(*saddle));
  std::printf("saddle: kind %d\n", static_cast<int>(twisted.kind));
  CHECK(twisted.kind == g::FaceRulings::Kind::Twisted);
}

// A region of the general cone between its lines at the angles pi/3 and
// 2 pi/3 and its circles a fifth and half of the way to the apex, end to
// end round it.
g::FaceRegion cone_region() {
  const double a = kRulingsPi / 3.0;
  const double b = 2.0 * kRulingsPi / 3.0;
  g::FaceRegion region;
  region.key = "r1";
  region.loops.push_back({
      conic("c11", gp_Pnt(kApex.XYZ() * 0.2), 16, 16, a, b),
      segment("c12", on_cone(0.2, b), on_cone(0.5, b)),
      conic("c13", gp_Pnt(kApex.XYZ() * 0.5), 10, 10, -b, -a, true),
      segment("c14", on_cone(0.5, a), on_cone(0.2, a)),
  });
  return region;
}

void test_face_emboss() {
  const g::ShapePtr cone = general_cone();
  for (const double offset : {1.5, -1.5}) {
    g::FaceEmbossSpec spec;
    spec.feature = "F6";
    spec.face = first_face(*cone);
    spec.regions = {cone_region()};
    spec.offset = offset;
    const g::ShapePtr raised = g::face_emboss(*cone, spec);
    const double volume = volume_of(*raised);
    const double foot = area_named(*raised, g::face_name("F6", "start", "r1"));
    std::printf("raised %.3g: %d faces, volume %.9g, foot %.9g\n", offset, raised->face_count(), volume, foot);
    CHECK(BRepCheck_Analyzer(raised->occt()).IsValid());
    CHECK(solids_of(*raised) == 1);
    CHECK(has_face_named(*raised, g::face_name("F6", "end", "r1")));
    for (const char* curve : {"c11", "c12", "c13", "c14"}) {
      CHECK(has_face_named(*raised, g::face_name("F6", "side", curve)));
    }
    CHECK(foot > 0.0);
    CHECK(std::abs(std::abs(volume) - foot * 1.5) < 0.12 * foot * 1.5);
  }
}

// The point of the circle of radius `r` about the Z axis at the angle
// `theta` and the height `z`.
gp_Pnt round_point(double r, double theta, double z) {
  return gp_Pnt(r * std::cos(theta), r * std::sin(theta), z);
}

// A region between the lines at the angles `a` and `b` and the circles at
// the heights `low` and `high` of the circle of radius 20, end to end round
// it as cone_region's.
g::Path round_loop(double a, double b, double low, double high) {
  return {
      conic("c21", gp_Pnt(0, 0, low), 20, 20, a, b),
      segment("c22", round_point(20, b, low), round_point(20, b, high)),
      conic("c23", gp_Pnt(0, 0, high), 20, 20, -b, -a, true),
      segment("c24", round_point(20, a, high), round_point(20, a, low)),
  };
}

// The faces of `shape` named `name`.
std::vector<TopoDS_Face> faces_named(const g::Shape& shape, const std::string& name) {
  std::vector<TopoDS_Face> found;
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& held : shape.face_names(i)) {
      if (held == name) {
        found.push_back(shape.face(i));
      }
    }
  }
  return found;
}

void test_tapered_face_emboss() {
  const g::ShapePtr sheet = lofted({chain({conic("c1", gp_Pnt(0, 0, 0), 20, 20, 0, kRulingsPi)}, true),
                                    chain({conic("c2", gp_Pnt(0, 0, 30), 20, 20, 0, kRulingsPi)}, true)},
                                   true);
  const std::string face = first_face(*sheet);
  // Which way the face's normal points: away from the axis or towards it.
  const g::FaceRulings rulings = g::face_rulings(*sheet, face);
  const gp_Vec radial(rulings.point.X(), rulings.point.Y(), 0.0);
  const double outwards = gp_Vec(rulings.normal).Dot(radial) > 0.0 ? 1.0 : -1.0;
  const double a = kRulingsPi / 3.0;
  const double b = 2.0 * kRulingsPi / 3.0;
  const double taper = 5.0 * kRulingsPi / 180.0;
  for (const double offset : {1.0, -1.0}) {
    // The moved surface's radius, and the loops moved tan 5 degrees on it:
    // its angles by that over its radius, its heights by that.
    const double top = 20.0 + outwards * offset;
    const double shift = std::abs(offset) * std::tan(taper);
    const double turn = shift / top;
    g::FaceEmbossSpec spec;
    spec.feature = "F8";
    spec.face = face;
    g::FaceRegion region;
    region.key = "r2";
    region.loops.push_back(round_loop(a, b, 10.0, 20.0));
    region.tops.push_back(round_loop(a - turn, b + turn, 10.0 - shift, 20.0 + shift));
    spec.regions = {region};
    spec.offset = offset;
    const g::ShapePtr raised = g::face_emboss(*sheet, spec);
    std::printf("tapered %.3g: %d faces, volume %.9g\n", offset, raised->face_count(), volume_of(*raised));
    CHECK(BRepCheck_Analyzer(raised->occt()).IsValid());
    CHECK(solids_of(*raised) == 1);
    CHECK(has_face_named(*raised, g::face_name("F8", "start", "r2")));
    CHECK(has_face_named(*raised, g::face_name("F8", "end", "r2")));
    // Each wall: the middle of its foot, the face's normal there (out of
    // the material the way the offset goes) and the middle of its top edge.
    struct Wall {
      const char* name;
      gp_Pnt foot;
    };
    const double middle = (a + b) / 2.0;
    for (const Wall& wall : {Wall{"c21", round_point(20, middle, 10)}, Wall{"c22", round_point(20, b, 15)},
                             Wall{"c23", round_point(20, middle, 20)}, Wall{"c24", round_point(20, a, 15)}}) {
      const std::vector<TopoDS_Face> found = faces_named(*raised, g::face_name("F8", "side", wall.name));
      CHECK(found.size() == 1);
      if (found.size() != 1) {
        continue;
      }
      // The wall's edge on the moved surface: the one whose middle lies
      // nearest to its radius.
      gp_Pnt edge_middle;
      double best = 1e300;
      for (TopExp_Explorer e(found.front(), TopAbs_EDGE); e.More(); e.Next()) {
        const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
        const gp_Pnt p = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
        const double miss = std::abs(std::hypot(p.X(), p.Y()) - top);
        if (miss < best) {
          best = miss;
          edge_middle = p;
        }
      }
      CHECK(best < 1e-5);
      const gp_Vec up = gp_Vec(wall.foot.X(), wall.foot.Y(), 0.0).Normalized() * (outwards * offset > 0.0 ? 1.0 : -1.0);
      const gp_Vec rise(wall.foot, edge_middle);
      const double lean = std::acos(std::min(1.0, rise.Dot(up) / rise.Magnitude())) * 180.0 / kRulingsPi;
      // Out of the region: away from its middle line or circle.
      const gp_Vec lateral = rise - up * rise.Dot(up);
      const gp_Vec from_middle(round_point(20, middle, 15), wall.foot);
      std::printf("  wall %s: lean %.6f degrees\n", wall.name, lean);
      CHECK(std::abs(lean - 5.0) < 0.01);
      CHECK(lateral.Dot(from_middle) > 0.0);
    }
  }
}

void test_ruled_bands() {
  g::RuledBand band;
  band.name = "c20";
  band.from = segment("c20", gp_Pnt(0, -1, 0), gp_Pnt(10, -1, 0)).curve;
  band.to = segment("c20", gp_Pnt(0, 1, 0), gp_Pnt(10, 1, 0)).curve;
  const g::ShapePtr bands = g::ruled_bands("F7", {band});
  CHECK(bands->face_count() == 1);
  CHECK(has_face_named(*bands, g::face_name("F7", "band", "c20")));
  GProp_GProps props;
  BRepGProp::SurfaceProperties(bands->occt(), props);
  CHECK(std::abs(props.Mass() - 20.0) < 1e-6);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(face_rulings) {
  test::guarded("general cone", test::test_general_cone);
  test::guarded("general cylinder", test::test_general_cylinder);
  test::guarded("bent and twisted", test::test_bent_and_twisted);
  test::guarded("face emboss", test::test_face_emboss);
  test::guarded("ruled bands", test::test_ruled_bands);
  test::guarded("tapered face emboss", test::test_tapered_face_emboss);
  if (test::failures == 0) {
    std::puts("test_face_rulings: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
