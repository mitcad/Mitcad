// SPDX-License-Identifier: MIT
// Curves across several faces (mitcad#4640, GitHub mitcad/Mitcad#1526).
// On a link-shaped top (a flat face between two half-round ends that meet
// it smoothly, as in the reported picture): a curve through points on the
// left end, the flat face and the right end is one B-spline through its
// points, on the faces within 1e-6 mm all along, and where it crosses each
// edge between them it keeps its place, its direction (within 0.01
// degrees) and its curvature along the faces (within 1 % of it; across
// the faces each piece bends as its face does); two of the three faces,
// the flat one and an end, make a curve too; a pipe swept along it is a
// valid solid of the ring's area times the curve's length. On two
// coplanar faces the whole curvature vector goes on within 1 %. Over a
// box's sharp edge from its top to its front the curve folds: its
// direction's part along the edge is kept and its part across the edge
// turns from the top onto the front. One face is Curve on Face's curve.
// Refused in words: faces that do not meet at edges, and two points one
// after the other on faces that share no edge.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <functional>
#include <limits>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakePipe.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAdaptor_Curve.hxx>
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
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/curve_on_face.hpp"
#include "mitcad/geometry/shape.hpp"

namespace {

using mitcad::geometry::CurveOnFaceEnd;
using mitcad::geometry::ModelCurve;
using mitcad::geometry::ModelCurveKind;
using mitcad::geometry::Shape;

// The B-spline of a curve of that kind.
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
  if (c.weights.empty()) {
    return new Geom_BSplineCurve(poles, knots, multiplicities, c.degree);
  }
  NCollection_Array1<double> weights(1, static_cast<int>(c.weights.size()));
  for (std::size_t i = 0; i < c.weights.size(); ++i) {
    weights.SetValue(static_cast<int>(i) + 1, c.weights[i]);
  }
  return new Geom_BSplineCurve(poles, weights, knots, multiplicities, c.degree);
}

// The distance from the point to the nearest of the faces.
double distance_to(const gp_Pnt& point, const std::vector<TopoDS_Face>& faces) {
  double nearest = std::numeric_limits<double>::infinity();
  for (const TopoDS_Face& face : faces) {
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), face);
    if (distance.IsDone()) {
      nearest = std::min(nearest, distance.Value());
    }
  }
  return nearest;
}

// Every one of 256 samples of the curve within 1e-6 mm of the faces.
void check_on_faces(const occ::handle<Geom_BSplineCurve>& spline, const std::vector<TopoDS_Face>& faces) {
  const double t0 = spline->FirstParameter();
  const double t1 = spline->LastParameter();
  for (int i = 0; i <= 256; ++i) {
    CHECK(distance_to(spline->Value(t0 + (t1 - t0) * i / 256.0), faces) <= 1e-6);
  }
}

// The curve runs through the point: the point projected onto it (samples
// lie too far apart to tell 1e-6 mm).
void check_through(const occ::handle<Geom_BSplineCurve>& spline, const gp_Pnt& point) {
  GeomAPI_ProjectPointOnCurve through(point, spline);
  CHECK(through.NbPoints() > 0 && through.LowerDistance() <= 1e-6);
}

// The curve's way and bend just before and just after one place.
struct Sides {
  gp_Pnt at;
  gp_Vec dir_before;
  gp_Vec bend_before;
  gp_Vec dir_after;
  gp_Vec bend_after;
};

// The unit direction and the curvature vector of derivatives d1, d2.
void frame_of(const gp_Vec& d1, const gp_Vec& d2, gp_Vec& dir, gp_Vec& bend) {
  const double speed = d1.Magnitude();
  dir = d1 / speed;
  bend = (d2 - dir * d2.Dot(dir)) / (speed * speed);
}

// The sides of the place where `f` (rising along the curve through 0) is
// 0: at a knot there each side's own span (the pieces join there), else
// the one place found along the curve.
Sides sides_where(const occ::handle<Geom_BSplineCurve>& spline, const std::function<double(const gp_Pnt&)>& f) {
  Sides out;
  gp_Vec d1;
  gp_Vec d2;
  for (int i = 2; i < spline->NbKnots(); ++i) {
    const double u = spline->Knot(i);
    if (std::abs(f(spline->Value(u))) <= 1e-6) {
      spline->LocalD2(u, i - 1, i, out.at, d1, d2);
      frame_of(d1, d2, out.dir_before, out.bend_before);
      spline->LocalD2(u, i, i + 1, out.at, d1, d2);
      frame_of(d1, d2, out.dir_after, out.bend_after);
      return out;
    }
  }
  double low = spline->FirstParameter();
  double high = spline->LastParameter();
  for (int k = 0; k < 200; ++k) {
    const double middle = 0.5 * (low + high);
    (f(spline->Value(middle)) < 0.0 ? low : high) = middle;
  }
  spline->D2(0.5 * (low + high), out.at, d1, d2);
  frame_of(d1, d2, out.dir_before, out.bend_before);
  out.dir_after = out.dir_before;
  out.bend_after = out.bend_before;
  return out;
}

// One direction on both sides within 0.01 degrees, and the curvature's part
// along the faces (across `normal`, the faces' common normal there) within
// 1 % of it.
void check_smooth(const Sides& sides, const gp_Vec& normal) {
  CHECK(sides.dir_before.Angle(sides.dir_after) * 180.0 / test::kPi <= 0.01);
  const gp_Vec before = sides.bend_before - normal * sides.bend_before.Dot(normal);
  const gp_Vec after = sides.bend_after - normal * sides.bend_after.Dot(normal);
  const double k = std::max(before.Magnitude(), after.Magnitude());
  CHECK((before - after).Magnitude() <= 0.01 * k + 1e-6);
}

// The point of the surface's mid parameters of a face.
gp_Pnt middle_of(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face);
  return surface.Value(0.5 * (surface.FirstUParameter() + surface.LastUParameter()),
                       0.5 * (surface.FirstVParameter() + surface.LastVParameter()));
}

// The link-shaped top: a solid 20 long along Y whose section in XZ is a
// flat top at z 10 from x -10 to 10 between two quarter-rounds of radius
// 10 about (-10, 0) and (10, 0) down to z 0, the rounds meeting the flat
// top smoothly. Its faces F1:left (the round at x below -10), F1:flat and
// F1:right.
struct LinkTop {
  Shape body;
  std::vector<TopoDS_Face> faces; // left, flat, right
};

LinkTop link_top() {
  const double s = 10.0 * std::sqrt(0.5);
  const gp_Pnt a(-20.0, 0.0, 0.0);
  const gp_Pnt b(20.0, 0.0, 0.0);
  const gp_Pnt c(10.0, 0.0, 10.0);
  const gp_Pnt d(-10.0, 0.0, 10.0);
  const TopoDS_Edge bottom = BRepBuilderAPI_MakeEdge(a, b).Edge();
  const TopoDS_Edge right =
      BRepBuilderAPI_MakeEdge(occ::handle<Geom_Curve>(GC_MakeArcOfCircle(b, gp_Pnt(10.0 + s, 0.0, s), c).Value()))
          .Edge();
  const TopoDS_Edge top = BRepBuilderAPI_MakeEdge(c, d).Edge();
  const TopoDS_Edge left =
      BRepBuilderAPI_MakeEdge(occ::handle<Geom_Curve>(GC_MakeArcOfCircle(d, gp_Pnt(-10.0 - s, 0.0, s), a).Value()))
          .Edge();
  BRepBuilderAPI_MakeWire wire(bottom, right, top, left);
  CHECK(wire.IsDone());
  BRepBuilderAPI_MakeFace section(wire.Wire(), true);
  CHECK(section.IsDone());
  const TopoDS_Shape solid = BRepPrimAPI_MakePrism(section.Face(), gp_Vec(0.0, 20.0, 0.0)).Shape();
  TopoDS_Face faces[3];
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const gp_Pnt middle = middle_of(face);
    const GeomAbs_SurfaceType type = BRepAdaptor_Surface(face).GetType();
    if (type == GeomAbs_Cylinder) {
      faces[middle.X() < 0.0 ? 0 : 2] = face;
    } else if (type == GeomAbs_Plane && std::abs(middle.Z() - 10.0) <= 1e-9) {
      faces[1] = face;
    }
  }
  for (const TopoDS_Face& face : faces) {
    CHECK(!face.IsNull());
  }
  LinkTop out{Shape(solid, std::vector<Shape::NamedFace>{{faces[0], {"F1:left"}},
                                                         {faces[1], {"F1:flat"}},
                                                         {faces[2], {"F1:right"}}}),
              {faces[0], faces[1], faces[2]}};
  return out;
}

// The point of the round about (centre, 0) at `degrees` from +X, at y.
gp_Pnt on_round(double centre, double degrees, double y) {
  const double a = degrees * test::kPi / 180.0;
  return gp_Pnt(centre + 10.0 * std::cos(a), y, 10.0 * std::sin(a));
}

ModelCurve curve(const Shape& body, const std::vector<std::string>& faces, const std::vector<gp_Pnt>& points) {
  return mitcad::geometry::curve_on_faces(body, faces, points, CurveOnFaceEnd(), CurveOnFaceEnd());
}

// Across the three faces of the link's top: one curve through its points
// on the faces, smooth along the faces at both crossings, a pipe's path;
// over the flat face and the right end too.
void test_curve_over_a_plane_and_two_cylinders() {
  const LinkTop part = link_top();
  const std::vector<gp_Pnt> points{on_round(-10.0, 120.0, 4.0), gp_Pnt(-4.0, 8.0, 10.0), gp_Pnt(4.0, 11.0, 10.0),
                                   on_round(10.0, 60.0, 16.0)};
  const ModelCurve made = curve(part.body, {"F1:left", "F1:flat", "F1:right"}, points);
  CHECK(made.kind == ModelCurveKind::BSpline);
  const occ::handle<Geom_BSplineCurve> spline = spline_of(made);
  CHECK(spline->StartPoint().Distance(points.front()) <= 1e-6);
  CHECK(spline->EndPoint().Distance(points.back()) <= 1e-6);
  check_through(spline, points[1]);
  check_through(spline, points[2]);
  check_on_faces(spline, part.faces);
  for (const double x : {-10.0, 10.0}) {
    const Sides sides = sides_where(spline, [x](const gp_Pnt& p) { return p.X() - x; });
    CHECK(std::abs(sides.at.Z() - 10.0) <= 1e-6);
    check_smooth(sides, gp_Vec(0.0, 0.0, 1.0));
  }
  // A pipe of radius 0.5 along it: a valid solid of the ring's area times
  // the curve's length.
  const TopoDS_Wire spine =
      BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(occ::handle<Geom_Curve>(spline)).Edge()).Wire();
  gp_Pnt start;
  gp_Vec along;
  spline->D1(spline->FirstParameter(), start, along);
  const TopoDS_Wire ring =
      BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(start, gp_Dir(along)), 0.5)).Edge()).Wire();
  BRepOffsetAPI_MakePipe pipe(spine, BRepBuilderAPI_MakeFace(ring, true).Face());
  CHECK(pipe.IsDone());
  if (pipe.IsDone()) {
    CHECK(BRepCheck_Analyzer(pipe.Shape()).IsValid());
    GProp_GProps volume;
    BRepGProp::VolumeProperties(pipe.Shape(), volume);
    const double length = GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(spline));
    CHECK_NEAR_TOL(std::abs(volume.Mass()), test::kPi * 0.25 * length, 0.01);
  }
  // Two of the faces: the flat one and the right end.
  const std::vector<gp_Pnt> two{gp_Pnt(-4.0, 8.0, 10.0), gp_Pnt(4.0, 11.0, 10.0), on_round(10.0, 60.0, 16.0)};
  const occ::handle<Geom_BSplineCurve> second = spline_of(curve(part.body, {"F1:flat", "F1:right"}, two));
  CHECK(second->EndPoint().Distance(two.back()) <= 1e-6);
  check_on_faces(second, part.faces);
  check_smooth(sides_where(second, [](const gp_Pnt& p) { return p.X() - 10.0; }), gp_Vec(0.0, 0.0, 1.0));
}

// Two coplanar faces (the tops of two boxes side by side, fused): the
// whole curvature vector goes on across their edge.
void test_curve_over_two_coplanar_faces() {
  const TopoDS_Shape first = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 10.0, 10.0, 10.0).Shape();
  const TopoDS_Shape second = BRepPrimAPI_MakeBox(gp_Pnt(10.0, 0.0, 0.0), 10.0, 10.0, 10.0).Shape();
  BRepAlgoAPI_Fuse fuse(first, second);
  CHECK(fuse.IsDone());
  TopoDS_Face tops[2];
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const gp_Pnt middle = middle_of(face);
    if (BRepAdaptor_Surface(face).GetType() == GeomAbs_Plane && std::abs(middle.Z() - 10.0) <= 1e-9) {
      tops[middle.X() < 10.0 ? 0 : 1] = face;
    }
  }
  CHECK(!tops[0].IsNull() && !tops[1].IsNull());
  const Shape body(fuse.Shape(), std::vector<Shape::NamedFace>{{tops[0], {"F2:a"}}, {tops[1], {"F2:b"}}});
  const std::vector<gp_Pnt> points{gp_Pnt(2.0, 3.0, 10.0), gp_Pnt(6.0, 7.0, 10.0), gp_Pnt(14.0, 6.0, 10.0),
                                   gp_Pnt(18.0, 3.0, 10.0)};
  const occ::handle<Geom_BSplineCurve> spline = spline_of(curve(body, {"F2:a", "F2:b"}, points));
  check_on_faces(spline, {tops[0], tops[1]});
  for (const gp_Pnt& point : points) {
    check_through(spline, point);
  }
  const Sides sides = sides_where(spline, [](const gp_Pnt& p) { return p.X() - 10.0; });
  check_smooth(sides, gp_Vec(0.0, 0.0, 1.0));
  const double k = std::max(sides.bend_before.Magnitude(), sides.bend_after.Magnitude());
  CHECK(k > 1e-6);
  CHECK((sides.bend_before - sides.bend_after).Magnitude() <= 0.01 * k);
}

// Over a box's sharp edge, from its top onto its front (y 0): the curve
// folds over the edge, its direction's part along the edge kept and its
// part across the edge turned from the top onto the front.
void test_curve_folded_over_a_sharp_edge() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 20.0, 10.0, 10.0).Shape();
  TopoDS_Face top;
  TopoDS_Face front;
  for (TopExp_Explorer it(box, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const gp_Pnt middle = middle_of(face);
    if (std::abs(middle.Z() - 10.0) <= 1e-9) {
      top = face;
    } else if (std::abs(middle.Y()) <= 1e-9) {
      front = face;
    }
  }
  CHECK(!top.IsNull() && !front.IsNull());
  const Shape body(box, std::vector<Shape::NamedFace>{{top, {"F3:top"}}, {front, {"F3:front"}}});
  const std::vector<gp_Pnt> points{gp_Pnt(4.0, 8.0, 10.0), gp_Pnt(8.0, 4.0, 10.0), gp_Pnt(14.0, 0.0, 6.0),
                                   gp_Pnt(18.0, 0.0, 3.0)};
  const occ::handle<Geom_BSplineCurve> spline = spline_of(curve(body, {"F3:top", "F3:front"}, points));
  check_on_faces(spline, {top, front});
  for (const gp_Pnt& point : points) {
    check_through(spline, point);
  }
  // On the top -y is 0 to 10 below the edge, on the front 10 - z.
  const Sides sides = sides_where(spline, [](const gp_Pnt& p) { return (10.0 - p.Z()) - p.Y(); });
  CHECK(std::abs(sides.at.Y()) <= 1e-6 && std::abs(sides.at.Z() - 10.0) <= 1e-6);
  CHECK(std::abs(sides.dir_before.Z()) <= 1e-6);
  CHECK(std::abs(sides.dir_after.Y()) <= 1e-6);
  CHECK(std::abs(sides.dir_before.X() - sides.dir_after.X()) <= 1e-5);
  CHECK(std::abs(sides.dir_before.Y() - sides.dir_after.Z()) <= 1e-5);
  CHECK(sides.dir_after.Z() < 0.0);
}

// One face is Curve on Face's curve.
void test_one_face_is_the_curve_on_the_face() {
  const LinkTop part = link_top();
  const std::vector<gp_Pnt> points{gp_Pnt(-6.0, 3.0, 10.0), gp_Pnt(0.0, 9.0, 10.0), gp_Pnt(6.0, 12.0, 10.0)};
  const ModelCurve one = curve(part.body, {"F1:flat"}, points);
  const ModelCurve before = mitcad::geometry::curve_on_face(part.body, "F1:flat", points);
  CHECK(one.poles.size() == before.poles.size());
  for (std::size_t i = 0; i < std::min(one.poles.size(), before.poles.size()); ++i) {
    CHECK(one.poles[i].Distance(before.poles[i]) <= 1e-12);
  }
}

// Faces that do not meet at edges, and two points one after the other on
// faces that share no edge, are refused in words.
void test_refusals() {
  const LinkTop part = link_top();
  const std::vector<gp_Pnt> ends{on_round(-10.0, 120.0, 4.0), on_round(10.0, 60.0, 16.0)};
  CHECK(test::throws_with([&] { curve(part.body, {"F1:left", "F1:right"}, ends); }, "must meet at edges"));
  CHECK(test::throws_with([&] { curve(part.body, {"F1:left", "F1:flat", "F1:right"}, ends); },
                          "do not meet at an edge"));
}

} // namespace

MITCAD_BUNDLED_TEST(curve_on_faces) {
  test::guarded("curve over a plane and two cylinders", test_curve_over_a_plane_and_two_cylinders);
  test::guarded("curve over two coplanar faces", test_curve_over_two_coplanar_faces);
  test::guarded("curve folded over a sharp edge", test_curve_folded_over_a_sharp_edge);
  test::guarded("one face is the curve on the face", test_one_face_is_the_curve_on_the_face);
  test::guarded("refusals", test_refusals);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("curves on several faces: all checks passed\n");
  return 0;
}
