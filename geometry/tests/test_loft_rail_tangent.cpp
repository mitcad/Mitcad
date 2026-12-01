// SPDX-License-Identifier: MIT
// A loft's Tangent end along a rail (mitcad#2884), on the reference model's
// figure: a 40 x 40 x 20 block's top (Tangent, weight 1) to a 20 x 20 square
// at z = 50, one arc rail from the top's corner (20, 20, 20) to the square's
// (10, 10, 50) in the diagonal plane, leaving the top 6.5 degrees off the
// upright. As the `.f3d` files' lofts store it: the loft leaves the top
// along the block's sides (tangent) all along the section, the rail too;
// over the first third of the loft its corner follows the rail plus
// delta t (1 - 3t)^2 (delta the rail's velocity turned upright, as long as
// it, less the velocity; t the share of the loft, the rail's arc length
// share), and from there on the rail itself.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Surface.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

g::Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

// A square of side `side` round the origin, lines c<first>..c<first + 3>
// counter-clockwise from its bottom side, keyed as the sketch keys them.
Region square(int first, double side) {
  const double h = side / 2;
  const auto key = [first](int i) {
    const int a = first + i;
    const int before = first + (i + 3) % 4;
    const int after = first + (i + 1) % 4;
    return "c" + std::to_string(a) + "[c" + std::to_string(before) + ",c" + std::to_string(after) + "]";
  };
  Region region;
  region.loops.emplace_back();
  auto& segments = region.loops.front().segments;
  segments.push_back(line(key(0), -h, -h, h, -h));
  segments.push_back(line(key(1), h, -h, h, h));
  segments.push_back(line(key(2), h, h, -h, h));
  segments.push_back(line(key(3), -h, h, -h, -h));
  region.name = "r{" + key(0) + "," + key(1) + "," + key(2) + "," + key(3) + "}";
  return region;
}

// The rail: the reference model's arc, its centre in the diagonal plane
// x = y (the sketch's centre (14.101..., -23.120...) mm, x along Z, y along
// the diagonal), from the block's corner to the square's.
struct Arc {
  gp_Pnt centre;
  gp_Dir normal;
  gp_Dir start; // from the centre to the arc's start
  double radius = 0.0;
  double angle = 0.0;

  gp_Pnt at(double share) const {
    const double a = share * angle;
    const gp_Vec along = gp_Vec(normal).Crossed(gp_Vec(start));
    return centre.Translated(gp_Vec(start) * (radius * std::cos(a)) + along * (radius * std::sin(a)));
  }
  // The point's derivative by the share of the arc's length.
  gp_Vec velocity(double share) const {
    const double a = share * angle;
    const gp_Vec along = gp_Vec(normal).Crossed(gp_Vec(start));
    return (gp_Vec(start) * -std::sin(a) + along * std::cos(a)) * (radius * angle);
  }
};

Arc reference_rail() {
  const double diagonal = std::sqrt(0.5);
  const double across = -23.120129897736934;
  const gp_Pnt centre(across * diagonal, across * diagonal, 14.101066244930918);
  const gp_Pnt from(20, 20, 20);
  const gp_Pnt to(10, 10, 50);
  const gp_Vec a(centre, from);
  const gp_Vec b(centre, to);
  Arc arc;
  arc.centre = centre;
  arc.normal = gp_Dir(a.Crossed(b));
  arc.start = gp_Dir(a);
  arc.radius = a.Magnitude();
  arc.angle = a.Angle(b);
  return arc;
}

g::Path rail_path(const Arc& arc) {
  g::PathCurve piece;
  piece.name = "c0";
  piece.curve.kind = g::ModelCurveKind::Conic;
  piece.curve.center = arc.centre;
  piece.curve.normal = arc.normal;
  piece.curve.x_axis = arc.start;
  piece.curve.major = arc.radius;
  piece.curve.minor = arc.radius;
  piece.curve.first = 0.0;
  piece.curve.last = arc.angle;
  piece.curve.closed = false;
  return {piece};
}

// From the loft's faces (not its solid, which holds the points inside it).
double distance(const g::Shape& shape, const gp_Pnt& p) {
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(p).Vertex();
  double nearest = 1.0e9;
  for (int index = 0; index < shape.face_count(); ++index) {
    BRepExtrema_DistShapeShape extrema(vertex, shape.face(index));
    if (extrema.IsDone()) {
      nearest = std::min(nearest, extrema.Value());
    }
  }
  return nearest;
}

// The largest angle by which the side faces miss leaving the top upright
// (tangent to the block's sides): asin |m . z| at their first v, m the
// side's unit normal; 64 points per side face.
double worst_tilt(const g::Shape& loft, const std::string& feature) {
  double worst = -1.0;
  for (int index = 0; index < loft.face_count(); ++index) {
    const std::vector<std::string> names = loft.face_names(index);
    if (std::none_of(names.begin(), names.end(),
                     [&](const std::string& n) { return n.rfind(feature + ":side(", 0) == 0; })) {
      continue;
    }
    const TopoDS_Face& face = loft.face(index);
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (int k = 0; k <= 64; ++k) {
      gp_Pnt p;
      gp_Vec su;
      gp_Vec sv;
      surface->D1(u0 + (u1 - u0) * k / 64, v0, p, su, sv);
      const gp_Vec m = su.Crossed(sv);
      if (m.Magnitude() <= 1.0e-12) {
        continue;
      }
      worst = std::max(worst, std::asin(std::min(1.0, std::abs(m.Normalized().Z()))));
    }
  }
  return worst;
}

void test_block_top_to_square() {
  const Region top = square(1, 40);
  g::ExtrudeSpec block_spec;
  block_spec.feature = "F2";
  block_spec.regions = {top};
  block_spec.start = 0;
  block_spec.end = 20;
  const ShapePtr block = g::extrude(block_spec);

  const Arc rail = reference_rail();
  CHECK(rail.at(1.0).Distance(gp_Pnt(10, 10, 50)) < 1.0e-9);
  g::LoftSpec spec;
  spec.feature = "F7";
  g::LoftSection face;
  face.kind = g::LoftSection::Kind::Face;
  face.body = block;
  face.face = g::face_name("F2", "end", top.name);
  g::LoftSection far;
  far.frame.origin = gp_Pnt(0, 0, 50);
  far.region = square(5, 20);
  spec.sections = {face, far};
  spec.start.kind = g::LoftEnd::Kind::Tangent;
  spec.rails = {rail_path(rail)};
  const ShapePtr loft = g::loft(spec);
  CHECK(BRepCheck_Analyzer(loft->occt()).IsValid());

  // Tangent along the whole section, at the rail too (it leaves the top
  // 6.5 degrees off the upright).
  const double tilt = worst_tilt(*loft, "F7");
  std::printf("leaves the top %.3g rad off the block's sides\n", tilt);
  CHECK(tilt >= 0.0 && tilt <= 1.0e-6);
  CHECK(rail.velocity(0.0).Angle(gp_Vec(0, 0, 1)) > 0.1);

  // The corner along the rail: eased over the first third, the rail after.
  const gp_Vec takeoff = gp_Vec(0, 0, 1) * rail.velocity(0.0).Magnitude();
  const gp_Vec delta = takeoff - rail.velocity(0.0);
  for (const double t : {0.05, 0.1, 0.2, 0.3}) {
    const double f = 1.0 - 3.0 * t;
    const gp_Pnt eased = rail.at(t).Translated(delta * (t * f * f));
    const double off = distance(*loft, eased);
    std::printf("eased rail at %.2f: %.3g mm off the loft (the rail itself %.3g mm)\n", t, off,
                distance(*loft, rail.at(t)));
    CHECK(off <= 1.0e-5);
  }
  // Beside the rail, nearest the block, the rail itself is off the loft.
  CHECK(distance(*loft, rail.at(0.1)) > 0.05);
  for (const double t : {1.0 / 3.0, 0.4, 0.5, 0.7, 0.9}) {
    const double off = distance(*loft, rail.at(t));
    std::printf("rail at %.2f: %.3g mm off the loft\n", t, off);
    CHECK(off <= 1.0e-5);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_rail_tangent) {
  test::guarded("block top to square", test::test_block_top_to_square);
  if (test::failures == 0) {
    std::puts("test_loft_rail_tangent: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
