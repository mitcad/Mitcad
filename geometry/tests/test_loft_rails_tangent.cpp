// SPDX-License-Identifier: MIT
// A surface loft through smooth closed sections with four rails stays
// tangent across its rails (mitcad#5697, the four-rail surface loft of
// GitHub mitcad/Mitcad#1778 on a figure of its own). Three ellipses across
// Z, at z = 0, 50 and 120 (30 x 15 mm, a circle of 20 mm, 36 x 12 mm), with
// four rails through their points at the parameter angles 0, 75, 180 and
// 250 degrees, each a quadratic Bezier through its three points: the rails
// cut the sections in different shares of their lengths (the ellipses are
// wide, the circle round) and bend the loft each its own way. The loft's
// four faces, each between two neighbouring rails, met at creases along the
// rails between the sections before: now the normals of the two faces
// along each rail agree within 1e-5 rad, the rails and the sections lie on
// the loft (within 1e-5 mm) and the sheet is valid. Squares with rails at
// their corners keep their corners all along the rails, between the sections
// too.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kOnLoft = 1.0e-5;  // mm
constexpr double kTangent = 1.0e-5; // rad

constexpr double kHeights[3] = {0.0, 50.0, 120.0};

struct Ellipse {
  double major = 0.0; // along X
  double minor = 0.0; // along Y
  double z = 0.0;

  gp_Pnt at(double angle) const { return gp_Pnt(major * std::cos(angle), minor * std::sin(angle), z); }
};

const Ellipse kEllipses[3] = {{30.0, 15.0, kHeights[0]}, {20.0, 20.0, kHeights[1]}, {36.0, 12.0, kHeights[2]}};

// A section: the whole ellipse in its plane, a closed chain of one curve.
g::LoftSection ellipse_section(const Ellipse& e, const std::string& name) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Conic;
  piece.curve.center = gp_Pnt(0, 0, e.z);
  piece.curve.normal = gp_Dir(0, 0, 1);
  piece.curve.x_axis = gp_Dir(1, 0, 0);
  piece.curve.major = e.major;
  piece.curve.minor = e.minor;
  piece.curve.first = 0.0;
  piece.curve.last = 2 * kPi;
  piece.curve.closed = true;
  g::LoftSection section;
  section.kind = g::LoftSection::Kind::Chain;
  section.chain = {piece};
  section.normal = gp_Dir(0, 0, 1);
  return section;
}

// The quadratic Bezier from a through b (at t = share) to c.
struct Quadratic {
  gp_Pnt a;
  gp_Pnt middle;
  gp_Pnt c;

  gp_Pnt at(double t) const {
    const double s = 1.0 - t;
    return gp_Pnt(a.XYZ() * (s * s) + middle.XYZ() * (2 * s * t) + c.XYZ() * (t * t));
  }
};

Quadratic through(const gp_Pnt& a, const gp_Pnt& b, const gp_Pnt& c) {
  const double t = (kHeights[1] - kHeights[0]) / (kHeights[2] - kHeights[0]);
  const double s = 1.0 - t;
  Quadratic q;
  q.a = a;
  q.c = c;
  q.middle = gp_Pnt((b.XYZ() - a.XYZ() * (s * s) - c.XYZ() * (t * t)) / (2 * s * t));
  return q;
}

g::Path rail_path(const Quadratic& q, const std::string& name) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::BSpline;
  piece.curve.degree = 2;
  piece.curve.poles = {q.a, q.middle, q.c};
  piece.curve.knots = {0, 0, 0, 1, 1, 1};
  return {piece};
}

// The rail through the three sections' points at the parameter angle
// (degrees).
Quadratic ellipse_rail(double degrees) {
  const double angle = degrees * kPi / 180.0;
  return through(kEllipses[0].at(angle), kEllipses[1].at(angle), kEllipses[2].at(angle));
}

double distance(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepExtrema_DistShapeShape d(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return d.IsDone() && d.NbSolution() > 0 ? d.Value() : 1.0e9;
}

// The unit normal of the face (as it is oriented) where its edge's
// parameter is t.
gp_Vec normal_along(const TopoDS_Edge& edge, const TopoDS_Face& face, double t) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
  if (pcurve.IsNull()) {
    return gp_Vec(0, 0, 0);
  }
  const gp_Pnt2d uv = pcurve->Value(t);
  const BRepAdaptor_Surface surface(face, false);
  gp_Pnt p;
  gp_Vec su;
  gp_Vec sv;
  surface.D1(uv.X(), uv.Y(), p, su, sv);
  gp_Vec n = su.Crossed(sv);
  if (n.Magnitude() <= 1.0e-12) {
    return gp_Vec(0, 0, 0);
  }
  n.Normalize();
  return face.Orientation() == TopAbs_REVERSED ? -n : n;
}

// The angles between two faces' normals along the edge they share.
struct Crease {
  double least = kPi;
  double most = 0.0;
};

// Per edge that two faces share, the smallest and the largest angle between
// their normals along it (65 places); where a face has no normal, 0 for the
// smallest and pi for the largest, so that neither check passes there.
std::vector<Crease> creases_along_shared_edges(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> map;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, map);
  std::vector<Crease> creases;
  for (int i = 1; i <= map.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(map.FindKey(i));
    if (map(i).Extent() != 2 || BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const TopoDS_Face& a = TopoDS::Face(map(i).First());
    const TopoDS_Face& b = TopoDS::Face(map(i).Last());
    if (a.IsSame(b)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    Crease crease;
    for (int k = 0; k <= 64; ++k) {
      const double t = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 64;
      const gp_Vec na = normal_along(edge, a, t);
      const gp_Vec nb = normal_along(edge, b, t);
      const bool known = na.Magnitude() > 0.5 && nb.Magnitude() > 0.5;
      const double angle = known ? na.Angle(nb) : 0.0;
      crease.least = std::min(crease.least, angle);
      crease.most = std::max(crease.most, known ? angle : kPi);
    }
    creases.push_back(crease);
  }
  return creases;
}

int faces_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The ellipses' loft with rails at the parameter angles `degrees`: valid,
// a face per rail, tangent across every rail, the rails and the sections
// on it.
void ellipses_with_rails(const std::vector<double>& degrees) {
  g::LoftSpec spec;
  spec.feature = "F9";
  spec.solid = false;
  spec.sections = {ellipse_section(kEllipses[0], "c1"), ellipse_section(kEllipses[1], "c2"),
                   ellipse_section(kEllipses[2], "c3")};
  std::vector<Quadratic> rails;
  for (std::size_t r = 0; r < degrees.size(); ++r) {
    rails.push_back(ellipse_rail(degrees[r]));
    spec.rails.push_back(rail_path(rails.back(), "c" + std::to_string(10 + r)));
  }
  const ShapePtr loft = g::loft(spec);
  CHECK(loft != nullptr);
  if (!loft) {
    return;
  }
  const TopoDS_Shape& shape = loft->occt();
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  CHECK(faces_of(shape) == static_cast<int>(degrees.size()));

  const std::vector<Crease> creases = creases_along_shared_edges(shape);
  CHECK(creases.size() == degrees.size());
  for (std::size_t k = 0; k < creases.size(); ++k) {
    std::printf("%zu rails: shared edge %zu: the faces' normals %.3g rad apart at most\n", degrees.size(), k + 1,
                creases[k].most);
    CHECK(creases[k].most <= kTangent);
  }

  double rail_off = 0.0;
  for (const Quadratic& rail : rails) {
    for (int k = 0; k <= 16; ++k) {
      rail_off = std::max(rail_off, distance(shape, rail.at(k / 16.0)));
    }
  }
  double section_off = 0.0;
  for (const Ellipse& e : kEllipses) {
    for (int k = 0; k < 24; ++k) {
      section_off = std::max(section_off, distance(shape, e.at(2 * kPi * k / 24)));
    }
  }
  std::printf("%zu rails: the rails %.3g mm and the sections %.3g mm off the loft at most\n", degrees.size(),
              rail_off, section_off);
  CHECK(rail_off <= kOnLoft);
  CHECK(section_off <= kOnLoft);
}

void four_rails() { ellipses_with_rails({0.0, 75.0, 180.0, 250.0}); }

// Squares of 40, 30 and 44 mm at the ellipses' heights, a rail through each
// corner: the faces meet at the squares' corners all along the rails.
void square_corners() {
  const double sides[3] = {40.0, 30.0, 44.0};
  const auto square = [&](std::size_t i) {
    const double h = sides[i] / 2;
    const double z = kHeights[i];
    const gp_Pnt corners[4] = {gp_Pnt(-h, -h, z), gp_Pnt(h, -h, z), gp_Pnt(h, h, z), gp_Pnt(-h, h, z)};
    g::Path chain;
    for (int k = 0; k < 4; ++k) {
      g::PathCurve piece;
      piece.name = "c" + std::to_string(4 * i + static_cast<std::size_t>(k) + 1);
      piece.curve.kind = g::ModelCurveKind::Line;
      piece.curve.start = corners[k];
      piece.curve.end = corners[(k + 1) % 4];
      chain.push_back(piece);
    }
    g::LoftSection section;
    section.kind = g::LoftSection::Kind::Chain;
    section.chain = chain;
    section.normal = gp_Dir(0, 0, 1);
    return section;
  };
  g::LoftSpec spec;
  spec.feature = "F9";
  spec.solid = false;
  spec.sections = {square(0), square(1), square(2)};
  const double signs[4][2] = {{-1, -1}, {1, -1}, {1, 1}, {-1, 1}};
  for (int k = 0; k < 4; ++k) {
    std::vector<gp_Pnt> at;
    for (std::size_t i = 0; i < 3; ++i) {
      at.emplace_back(signs[k][0] * sides[i] / 2, signs[k][1] * sides[i] / 2, kHeights[i]);
    }
    spec.rails.push_back(rail_path(through(at[0], at[1], at[2]), "c" + std::to_string(20 + k)));
  }
  const ShapePtr loft = g::loft(spec);
  CHECK(loft != nullptr);
  if (!loft) {
    return;
  }
  CHECK(BRepCheck_Analyzer(loft->occt()).IsValid());
  const std::vector<Crease> creases = creases_along_shared_edges(loft->occt());
  CHECK(creases.size() == 4);
  for (std::size_t k = 0; k < creases.size(); ++k) {
    std::printf("square corners: shared edge %zu: the faces' normals %.3g to %.3g rad apart\n",
                k + 1, creases[k].least, creases[k].most);
    CHECK(creases[k].least > 1.0);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_rails_tangent) {
  test::guarded("four rails through ellipses", test::four_rails);
  test::guarded("rails at the corners of squares", test::square_corners);
  if (test::failures == 0) {
    std::puts("test_loft_rails_tangent: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
