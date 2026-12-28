// SPDX-License-Identifier: MIT
// Curves taken to their nearest points on faces (mitcad#6977, GitHub
// mitcad/Mitcad#1958). The faces are ones whose nearest points are known: a
// spline that crosses over a cylinder goes to the points on the cylinder
// towards its axis, where along one direction it is stretched down the
// cylinder's sides; a circle round a cylinder goes to one closed circle on
// it, over its seam; a line over a sphere's pole goes to the great circle
// under it; a line from over a box's top to beside its front goes
// over the top, along the edge and down the front, in three straight pieces.
// Refused in words: a source past the faces' edges, one across a round face's
// axis, one that goes up and comes down over the same place, and one straight
// up.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <functional>
#include <limits>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_Array1.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/nearest_curve.hpp"
#include "mitcad/geometry/shape.hpp"

namespace {

using mitcad::geometry::ModelCurve;
using mitcad::geometry::ModelCurveKind;
using mitcad::geometry::nearest_curves;
using mitcad::geometry::PathCurve;
using mitcad::geometry::SectionPart;
using mitcad::geometry::Shape;

// How near the results must be to the nearest points (mm): ten times what
// the operation fits them within.
constexpr double kNear = 1e-5;

PathCurve line(const gp_Pnt& start, const gp_Pnt& end) {
  PathCurve c;
  c.name = "c1";
  c.curve.kind = ModelCurveKind::Line;
  c.curve.start = start;
  c.curve.end = end;
  return c;
}

PathCurve circle(const gp_Pnt& centre, const gp_Dir& normal, const gp_Dir& x_axis, double radius) {
  PathCurve c;
  c.name = "c1";
  c.curve.kind = ModelCurveKind::Conic;
  c.curve.center = centre;
  c.curve.normal = normal;
  c.curve.x_axis = x_axis;
  c.curve.major = radius;
  c.curve.minor = radius;
  c.curve.first = 0.0;
  c.curve.last = 2.0 * test::kPi;
  c.curve.closed = true;
  return c;
}

// A cubic of one span with its four poles, and its point at t (0 to 1).
using Poles = std::array<gp_Pnt, 4>;

PathCurve cubic(const Poles& poles) {
  PathCurve c;
  c.name = "c1";
  c.curve.kind = ModelCurveKind::BSpline;
  c.curve.degree = 3;
  c.curve.poles.assign(poles.begin(), poles.end());
  c.curve.knots = {0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0};
  return c;
}

gp_Pnt cubic_at(const Poles& p, double t) {
  const double s = 1.0 - t;
  return gp_Pnt(p[0].XYZ() * (s * s * s) + p[1].XYZ() * (3.0 * s * s * t) + p[2].XYZ() * (3.0 * s * t * t) +
                p[3].XYZ() * (t * t * t));
}

// The spline of a curve of that kind.
occ::handle<Geom_BSplineCurve> spline_of(const ModelCurve& c) {
  std::vector<double> distinct;
  std::vector<int> mults;
  for (const double k : c.knots) {
    if (!distinct.empty() && std::abs(k - distinct.back()) <= 1e-12) {
      ++mults.back();
    } else {
      distinct.push_back(k);
      mults.push_back(1);
    }
  }
  NCollection_Array1<gp_Pnt> poles(1, static_cast<int>(c.poles.size()));
  for (std::size_t i = 0; i < c.poles.size(); ++i) {
    poles.SetValue(static_cast<int>(i) + 1, c.poles[i]);
  }
  NCollection_Array1<double> knots(1, static_cast<int>(distinct.size()));
  NCollection_Array1<int> multiplicities(1, static_cast<int>(distinct.size()));
  for (std::size_t i = 0; i < distinct.size(); ++i) {
    knots.SetValue(static_cast<int>(i) + 1, distinct[i]);
    multiplicities.SetValue(static_cast<int>(i) + 1, mults[i]);
  }
  return new Geom_BSplineCurve(poles, knots, multiplicities, c.degree);
}

// The distance from a point to the nearest of the pieces.
double distance_to(const gp_Pnt& point, const std::vector<ModelCurve>& pieces) {
  double nearest = std::numeric_limits<double>::infinity();
  for (const ModelCurve& piece : pieces) {
    const TopoDS_Edge edge = piece.kind == ModelCurveKind::Line
                                 ? BRepBuilderAPI_MakeEdge(piece.start, piece.end).Edge()
                                 : BRepBuilderAPI_MakeEdge(occ::handle<Geom_Curve>(spline_of(piece))).Edge();
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), edge);
    if (distance.IsDone()) {
      nearest = std::min(nearest, distance.Value());
    }
  }
  return nearest;
}

// Every point of the source has its nearest point `foot` on the pieces.
void check_feet(const std::vector<ModelCurve>& pieces, const std::function<gp_Pnt(double)>& source,
                const std::function<gp_Pnt(const gp_Pnt&)>& foot) {
  double farthest = 0.0;
  for (int i = 0; i <= 100; ++i) {
    farthest = std::max(farthest, distance_to(foot(source(i / 100.0)), pieces));
  }
  CHECK(farthest <= kNear);
}

// Every sample of a spline piece is `radius` from where `centre` puts it.
void check_radius(const ModelCurve& piece, const std::function<gp_Pnt(const gp_Pnt&)>& centre, double radius) {
  CHECK(piece.kind == ModelCurveKind::BSpline);
  const occ::handle<Geom_BSplineCurve> spline = spline_of(piece);
  const double t0 = spline->FirstParameter();
  const double t1 = spline->LastParameter();
  double off = 0.0;
  for (int i = 0; i <= 256; ++i) {
    const gp_Pnt p = spline->Value(t0 + (t1 - t0) * i / 256.0);
    off = std::max(off, std::abs(p.Distance(centre(p)) - radius));
  }
  CHECK(off <= kNear);
}

std::vector<SectionPart> onto(const TopoDS_Shape& shape, const std::vector<Shape::NamedFace>& named,
                              const std::vector<std::string>& faces) {
  return {SectionPart{std::make_shared<Shape>(shape, named), faces}};
}

// The side of a cylinder of radius 10 about `axis`, 60 long.
std::vector<SectionPart> round_side(const gp_Ax2& axis) {
  const TopoDS_Shape solid = BRepPrimAPI_MakeCylinder(axis, 10.0, 60.0).Shape();
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() == GeomAbs_Cylinder) {
      return onto(solid, {{face, {"F1:side0"}}}, {"F1:side0"});
    }
  }
  return {};
}

const gp_Ax2 kAlongX(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0));
const gp_Ax2 kAlongZ(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));

gp_Pnt on_x_axis(const gp_Pnt& p) { return gp_Pnt(p.X(), 0.0, 0.0); }

// The point of the cylinder about X towards its axis from `p`.
gp_Pnt towards_x_axis(const gp_Pnt& p) {
  const double r = std::hypot(p.Y(), p.Z());
  return gp_Pnt(p.X(), 10.0 * p.Y() / r, 10.0 * p.Z() / r);
}

// The reported case: a spline above a curved face that reaches out past
// where the face stands upright. Its nearest points make one smooth curve;
// along -Z its ends would miss the face.
void test_spline_over_a_cylinder() {
  const Poles poles{gp_Pnt(10.0, -12.0, 14.0), gp_Pnt(20.0, 0.0, 22.0), gp_Pnt(40.0, 0.0, 22.0),
                    gp_Pnt(50.0, 12.0, 14.0)};
  const std::vector<ModelCurve> made = nearest_curves({cubic(poles)}, round_side(kAlongX));
  CHECK(made.size() == 1);
  if (made.size() != 1) {
    return;
  }
  check_radius(made.front(), on_x_axis, 10.0);
  check_feet(made, [&poles](double t) { return cubic_at(poles, t); }, towards_x_axis);
  // It runs as the source does.
  const occ::handle<Geom_BSplineCurve> spline = spline_of(made.front());
  CHECK(spline->StartPoint().Distance(towards_x_axis(poles.front())) <= kNear);
  CHECK(spline->EndPoint().Distance(towards_x_axis(poles.back())) <= kNear);
}

// Round a cylinder, over its seam: one closed circle on it.
void test_circle_round_a_cylinder() {
  const std::vector<ModelCurve> made = nearest_curves(
      {circle(gp_Pnt(0.0, 0.0, 30.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(0.0, 1.0, 0.0), 15.0)}, round_side(kAlongZ));
  CHECK(made.size() == 1);
  if (made.size() != 1) {
    return;
  }
  check_radius(made.front(), [](const gp_Pnt&) { return gp_Pnt(0.0, 0.0, 30.0); }, 10.0);
  const occ::handle<Geom_BSplineCurve> spline = spline_of(made.front());
  CHECK(spline->StartPoint().Distance(spline->EndPoint()) <= 1e-7);
}

// A box 20 x 10 x 10 with its top and its front (y 0) named.
std::vector<SectionPart> box(const std::vector<std::string>& faces) {
  const TopoDS_Shape solid = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 20.0, 10.0, 10.0).Shape();
  std::vector<Shape::NamedFace> named;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const BRepAdaptor_Surface surface(face);
    const gp_Pnt middle = surface.Value(0.5 * (surface.FirstUParameter() + surface.LastUParameter()),
                                        0.5 * (surface.FirstVParameter() + surface.LastVParameter()));
    if (std::abs(middle.Z() - 10.0) <= 1e-9) {
      named.push_back({face, {"F1:top"}});
    } else if (std::abs(middle.Y()) <= 1e-9) {
      named.push_back({face, {"F1:front"}});
    }
  }
  CHECK(named.size() == 2);
  return onto(solid, named, faces);
}

// Over a sphere's pole, where its surface has no direction of its own.
void test_line_over_a_pole() {
  const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(10.0).Shape();
  const gp_Pnt from(-8.0, 0.0, 15.0);
  const gp_Pnt to(8.0, 0.0, 15.0);
  const std::vector<ModelCurve> made = nearest_curves({line(from, to)}, onto(ball, {}, {}));
  for (const ModelCurve& piece : made) {
    check_radius(piece, [](const gp_Pnt&) { return gp_Pnt(0.0, 0.0, 0.0); }, 10.0);
  }
  check_feet(
      made, [&](double t) { return gp_Pnt(from.XYZ() * (1.0 - t) + to.XYZ() * t); },
      [](const gp_Pnt& p) { return gp_Pnt(p.XYZ() * (10.0 / p.XYZ().Modulus())); });
}

// From (8, 5, 16) to (12, -5, 6): over the top until y is 0 half way, then
// nearest to the edge until z is 10 six tenths of the way, then beside the
// front. The two picked faces and the whole box give the same three lines.
void test_line_over_a_sharp_edge() {
  const std::vector<gp_Pnt> corners{gp_Pnt(8.0, 5.0, 10.0), gp_Pnt(10.0, 0.0, 10.0), gp_Pnt(10.4, 0.0, 10.0),
                                    gp_Pnt(12.0, 0.0, 6.0)};
  for (const std::vector<std::string>& faces :
       std::vector<std::vector<std::string>>{{"F1:top", "F1:front"}, {}}) {
    const std::vector<ModelCurve> made =
        nearest_curves({line(gp_Pnt(8.0, 5.0, 16.0), gp_Pnt(12.0, -5.0, 6.0))}, box(faces));
    CHECK(made.size() == 3);
    for (std::size_t i = 0; i < std::min<std::size_t>(made.size(), 3); ++i) {
      CHECK(made[i].kind == ModelCurveKind::Line);
      CHECK(made[i].start.Distance(corners[i]) <= 1e-6);
      CHECK(made[i].end.Distance(corners[i + 1]) <= 1e-6);
    }
  }
}

void test_refusals() {
  // Past the top's end at x = 20.
  CHECK(test::throws_with(
      [] { nearest_curves({line(gp_Pnt(5.0, 5.0, 15.0), gp_Pnt(25.0, 5.0, 15.0))}, box({"F1:top"})); },
      "past the faces' edges"));
  // The detail, which agents read alone, says which point.
  CHECK(test::throws_with(
      [] { nearest_curves({line(gp_Pnt(5.0, 5.0, 15.0), gp_Pnt(25.0, 5.0, 15.0))}, box({"F1:top"})); },
      "the curves' point ("));
  // Inside a cylinder across its axis: from one side to the other at once.
  CHECK(test::throws_with(
      [] { nearest_curves({line(gp_Pnt(-5.0, 0.0, 30.0), gp_Pnt(6.0, 0.0, 30.0))}, round_side(kAlongZ)); },
      "jumps from one place"));
  // A circle standing over the top comes back over itself.
  CHECK(test::throws_with(
      [] {
        nearest_curves({circle(gp_Pnt(10.0, 5.0, 16.0), gp_Dir(0.0, 1.0, 0.0), gp_Dir(1.0, 0.0, 0.0), 3.0)},
                       box({"F1:top"}));
      },
      "fold back over themselves"));
  // So do two lines up and down over the same place.
  CHECK(test::throws_with(
      [] {
        nearest_curves({line(gp_Pnt(5.0, 5.0, 12.0), gp_Pnt(15.0, 5.0, 14.0)),
                        line(gp_Pnt(15.0, 5.0, 14.0), gp_Pnt(8.0, 5.0, 18.0))},
                       box({"F1:top"}));
      },
      "fold back over themselves"));
  CHECK(test::throws_with(
      [] { nearest_curves({line(gp_Pnt(5.0, 5.0, 12.0), gp_Pnt(5.0, 5.0, 18.0))}, box({"F1:top"})); },
      "come to one point"));
  CHECK(test::throws_with(
      [] { nearest_curves({line(gp_Pnt(5.0, 5.0, 12.0), gp_Pnt(9.0, 5.0, 12.0))}, box({"F9:none"})); },
      "has no such face"));
}

} // namespace

MITCAD_BUNDLED_TEST(nearest_curve) {
  test::guarded("spline over a cylinder", test_spline_over_a_cylinder);
  test::guarded("circle round a cylinder", test_circle_round_a_cylinder);
  test::guarded("line over a pole", test_line_over_a_pole);
  test::guarded("line over a sharp edge", test_line_over_a_sharp_edge);
  test::guarded("refusals", test_refusals);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("curves at their nearest points on faces: all checks passed\n");
  return 0;
}
