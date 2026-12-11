// SPDX-License-Identifier: MIT
// Curves on faces (mitcad#3532): a curve through points on a cylinder's
// side, also across its seam, is the circle's arc at the points' height; on
// a trimmed B-spline face it lies on the face within 1e-6 mm from point to
// point; on a side with a hole it is refused where it would cross the hole
// and made beside it. An offset along a cylinder's side from a circle about
// it is the circle moved along the axis by the distance, up for a positive
// distance (to the left of the circle seen from outside) and down for a
// negative one, and refused past the side's end; along a box's top from a
// line, the line moved across the top either way, refused off the top and
// for a source off the face; along a sphere from its equator, the circle
// of latitude the distance away along the meridians; two lines at a right
// angle offset either way, cut where the offsets cross on the side the
// source turns to and rounded on the other, refused where the runs are too
// short for the distance; a closed square offset inwards and outwards.
// Held ends (mitcad#4145): on a cylinder's side and on a freeform face, a
// curve held Tangent or Curvature at the end of another curve on the face
// meets it within 0.01 degrees and 1 % of its curvature; held at its points
// only it is the free curve; a held point off the face and a direction
// square to it are refused.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <Geom_BSplineCurve.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/curve_on_face.hpp"
#include "mitcad/geometry/shape.hpp"

namespace {

using mitcad::geometry::ModelCurve;
using mitcad::geometry::ModelCurveKind;
using mitcad::geometry::Path;
using mitcad::geometry::PathCurve;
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

// Where a B-spline curve is at one end, its unit direction along it there
// and its curvature vector (mitcad#4145).
struct CurveEndFrame {
  gp_Pnt at;
  gp_Vec dir;
  gp_Vec curvature;
};

CurveEndFrame end_frame(const ModelCurve& c, bool at_end) {
  CHECK(c.kind == ModelCurveKind::BSpline);
  const occ::handle<Geom_BSplineCurve> spline = spline_of(c);
  CurveEndFrame f;
  gp_Vec d1;
  gp_Vec d2;
  spline->D2(at_end ? spline->LastParameter() : spline->FirstParameter(), f.at, d1, d2);
  const double speed = d1.Magnitude();
  f.dir = d1 / speed;
  f.curvature = (d2 - f.dir * d2.Dot(f.dir)) / (speed * speed);
  return f;
}

// The point of a curve at `fraction` (0 to 1) of its parameter range:
// lines, conics and B-splines.
gp_Pnt point_at(const ModelCurve& c, double fraction) {
  switch (c.kind) {
  case ModelCurveKind::Line:
    return gp_Pnt(c.start.XYZ() + (c.end.XYZ() - c.start.XYZ()) * fraction);
  case ModelCurveKind::Conic: {
    const double t = c.first + (c.last - c.first) * fraction;
    const gp_Vec x(c.x_axis);
    const gp_Vec y = gp_Vec(c.normal).Crossed(x);
    return c.center.Translated(x * (c.major * std::cos(t)) + y * (c.minor * std::sin(t)));
  }
  case ModelCurveKind::BSpline: {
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
    occ::handle<Geom_BSplineCurve> spline;
    if (c.weights.empty()) {
      spline = new Geom_BSplineCurve(poles, knots, multiplicities, c.degree);
    } else {
      NCollection_Array1<double> weights(1, static_cast<int>(c.weights.size()));
      for (std::size_t i = 0; i < c.weights.size(); ++i) {
        weights.SetValue(static_cast<int>(i) + 1, c.weights[i]);
      }
      spline = new Geom_BSplineCurve(poles, weights, knots, multiplicities, c.degree);
    }
    const double t0 = spline->FirstParameter();
    const double t1 = spline->LastParameter();
    return spline->Value(t0 + (t1 - t0) * fraction);
  }
  default:
    return c.start;
  }
}

// The distance from the point to the shape.
double distance_to(const gp_Pnt& point, const TopoDS_Shape& shape) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return distance.IsDone() ? distance.Value() : 1e9;
}

// The curve's length, along 2048 chords.
double length_of(const ModelCurve& c) {
  double length = 0.0;
  gp_Pnt before = point_at(c, 0.0);
  for (int i = 1; i <= 2048; ++i) {
    const gp_Pnt p = point_at(c, i / 2048.0);
    length += p.Distance(before);
    before = p;
  }
  return length;
}

// Whether one end of the curve is at `a` and the other at `b` (within
// 1e-6 mm), either way round.
bool ends_at(const ModelCurve& c, const gp_Pnt& a, const gp_Pnt& b) {
  const gp_Pnt s = point_at(c, 0.0);
  const gp_Pnt e = point_at(c, 1.0);
  return (s.Distance(a) <= 1e-6 && e.Distance(b) <= 1e-6) || (s.Distance(b) <= 1e-6 && e.Distance(a) <= 1e-6);
}

// The first face of `shape` whose surface is of `type`.
TopoDS_Face face_of_type(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() == type) {
      return face;
    }
  }
  return TopoDS_Face();
}

// The side face of a solid cylinder of radius 10 about +Z from z = 0 to
// 20 (a hole cut through it beside +Y with `hole`), named F1:side0.
Shape cylinder(bool hole) {
  TopoDS_Shape solid =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 10.0, 20.0).Shape();
  if (hole) {
    // x from -3 to 3, y from 5 to 15, z from 8 to 12: a window through the
    // side round +Y.
    const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-3.0, 5.0, 8.0), 6.0, 10.0, 4.0).Shape();
    BRepAlgoAPI_Cut cut(solid, box);
    CHECK(cut.IsDone());
    solid = cut.Shape();
  }
  const TopoDS_Face side = face_of_type(solid, GeomAbs_Cylinder);
  CHECK(!side.IsNull());
  return Shape(solid, std::vector<Shape::NamedFace>{{side, {"F1:side0"}}});
}

// The point of the cylinder of radius 10 at `degrees` round from +X and
// height z.
gp_Pnt round_at(double degrees, double z) {
  const double a = degrees * test::kPi / 180.0;
  return gp_Pnt(10.0 * std::cos(a), 10.0 * std::sin(a), z);
}

// Every sample of the curve at radius 10 from the Z axis and height z.
void check_circle_arc(const ModelCurve& c, double z) {
  for (int i = 0; i <= 64; ++i) {
    const gp_Pnt p = point_at(c, i / 64.0);
    CHECK(std::abs(std::hypot(p.X(), p.Y()) - 10.0) <= 1e-6);
    CHECK(std::abs(p.Z() - z) <= 1e-6);
  }
}

// Through three points at height 15 a quarter turn apart, across the
// seam at +X: the arc of the circle there, 5 pi long, ending at the first
// and the last point.
void test_curve_through_points_on_a_cylinder() {
  const Shape body = cylinder(false);
  const ModelCurve curve = mitcad::geometry::curve_on_face(
      body, "F1:side0", {round_at(-45.0, 15.0), round_at(0.0, 15.0), round_at(45.0, 15.0)});
  CHECK(curve.kind == ModelCurveKind::BSpline);
  check_circle_arc(curve, 15.0);
  CHECK(ends_at(curve, round_at(-45.0, 15.0), round_at(45.0, 15.0)));
  CHECK_NEAR_TOL(length_of(curve), 5.0 * test::kPi, 1e-5);
  // Points off the face are taken to its nearest points: the same arc.
  const ModelCurve outside = mitcad::geometry::curve_on_face(
      body, "F1:side0", {gp_Pnt(14.0, -14.0, 15.0), gp_Pnt(30.0, 0.0, 15.0), gp_Pnt(14.0, 14.0, 15.0)});
  check_circle_arc(outside, 15.0);
}

// A wavy B-spline surface on [0, 1] x [0, 1], its face cut to u 0.1 to 0.9
// and v 0.2 to 0.8; a curve through three of its points lies on it within
// 1e-6 mm all along, from the first point to the last.
void test_curve_through_points_on_a_trimmed_bspline_face() {
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 4);
  for (int i = 1; i <= 4; ++i) {
    for (int j = 1; j <= 4; ++j) {
      poles(i, j) = gp_Pnt(i * 10.0, j * 10.0, ((i + 2 * j) % 3) * 4.0);
    }
  }
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities(1) = 4;
  multiplicities(2) = 4;
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(poles, knots, knots, multiplicities, multiplicities, 3, 3);
  BRepBuilderAPI_MakeFace make(surface, 0.1, 0.9, 0.2, 0.8, 1e-7);
  CHECK(make.IsDone());
  const TopoDS_Face face = make.Face();
  const Shape body(face, std::vector<Shape::NamedFace>{{face, {"F3:patch"}}});
  const gp_Pnt a = surface->Value(0.2, 0.3);
  const gp_Pnt b = surface->Value(0.5, 0.6);
  const gp_Pnt c = surface->Value(0.8, 0.4);
  const ModelCurve curve = mitcad::geometry::curve_on_face(body, "F3:patch", {a, b, c});
  CHECK(ends_at(curve, a, c));
  for (int i = 0; i <= 64; ++i) {
    CHECK(distance_to(point_at(curve, i / 64.0), face) <= 1e-6);
  }
  double nearest = 1e9;
  for (int i = 0; i <= 1024; ++i) {
    nearest = std::min(nearest, point_at(curve, i / 1024.0).Distance(b));
  }
  CHECK(nearest <= 0.05);
}

// A window through the side round +Y from z 8 to 12: a curve at height 10
// from 45 to 135 degrees would cross it and is refused; the same at height
// 15 runs above it.
void test_curve_across_a_hole_is_refused() {
  const Shape body = cylinder(true);
  CHECK(test::throws_with(
      [&] {
        mitcad::geometry::curve_on_face(body, "F1:side0",
                                        {round_at(45.0, 10.0), round_at(90.0, 10.0), round_at(135.0, 10.0)});
      },
      "leaves the face"));
  const ModelCurve above = mitcad::geometry::curve_on_face(
      body, "F1:side0", {round_at(45.0, 15.0), round_at(90.0, 15.0), round_at(135.0, 15.0)});
  check_circle_arc(above, 15.0);
}

void test_curve_refusals() {
  const Shape body = cylinder(false);
  CHECK(test::throws_with([&] { mitcad::geometry::curve_on_face(body, "F1:side0", {round_at(0.0, 5.0)}); },
                          "at least two"));
  CHECK(test::throws_with(
      [&] { mitcad::geometry::curve_on_face(body, "F1:side0", {round_at(0.0, 5.0), round_at(0.0, 5.0)}); },
      "same place"));
  CHECK(test::throws_with(
      [&] { mitcad::geometry::curve_on_face(body, "F9:side0", {round_at(0.0, 5.0), round_at(90.0, 5.0)}); },
      "no such face"));
}

// Held ends (mitcad#4145) ------------------------------------------------

using mitcad::geometry::CurveOnFaceEnd;

// An end held as `hold` in the way and with the curvature of `other`.
CurveOnFaceEnd held_as(CurveOnFaceEnd::Hold hold, const CurveEndFrame& other) {
  CurveOnFaceEnd end;
  end.hold = hold;
  end.tangent = other.dir;
  end.curvature = other.curvature;
  return end;
}

// The curve `mine` goes on from `other` at one place: within 1e-6 mm, its
// direction within 0.01 degrees, and with `curvature` its curvature vector
// within 1 % of the other's curvature.
void check_joint(const CurveEndFrame& other, const CurveEndFrame& mine, bool curvature) {
  CHECK(other.at.Distance(mine.at) <= 1e-6);
  CHECK(other.dir.Angle(mine.dir) * 180.0 / test::kPi <= 0.01);
  if (curvature) {
    const double k = other.curvature.Magnitude();
    CHECK(k > 1e-6);
    CHECK((mine.curvature - other.curvature).Magnitude() <= 0.01 * k);
  }
}

// On the cylinder's side: a free curve rising round it, then a second
// curve from its end, held there Tangent and then Curvature (across the
// seam at +X): it starts where the first ends, in its direction within
// 0.01 degrees, and with Curvature its curvature vector within 1 % of the
// first's, on the side all along and through its own points. A third
// curve arrives at the first's start, Curvature held at its end.
void test_held_ends_on_a_cylinder() {
  const Shape body = cylinder(false);
  const ModelCurve first = mitcad::geometry::curve_on_face(
      body, "F1:side0", {round_at(-90.0, 3.0), round_at(-50.0, 6.0), round_at(-10.0, 8.0)});
  const CurveEndFrame joint = end_frame(first, true);
  for (const CurveOnFaceEnd::Hold hold : {CurveOnFaceEnd::Hold::Tangent, CurveOnFaceEnd::Hold::Curvature}) {
    const ModelCurve second = mitcad::geometry::curve_on_face(
        body, "F1:side0", {joint.at, round_at(40.0, 14.0), round_at(80.0, 12.0)}, held_as(hold, joint),
        CurveOnFaceEnd());
    check_joint(joint, end_frame(second, false), hold == CurveOnFaceEnd::Hold::Curvature);
    for (int i = 0; i <= 64; ++i) {
      const gp_Pnt p = point_at(second, i / 64.0);
      CHECK(std::abs(std::hypot(p.X(), p.Y()) - 10.0) <= 1e-6);
    }
    CHECK(point_at(second, 1.0).Distance(round_at(80.0, 12.0)) <= 1e-6);
    // Through its middle point: the point projected onto the curve (samples
    // along it lie too far apart to tell 1e-6 mm).
    GeomAPI_ProjectPointOnCurve through(round_at(40.0, 14.0), spline_of(second));
    CHECK(through.NbPoints() > 0 && through.LowerDistance() <= 1e-6);
  }
  // Arriving at the first curve's start: the way it arrives is the way the
  // first one leaves.
  const CurveEndFrame begin = end_frame(first, false);
  const ModelCurve before = mitcad::geometry::curve_on_face(
      body, "F1:side0", {round_at(-170.0, 10.0), round_at(-130.0, 6.0), begin.at}, CurveOnFaceEnd(),
      held_as(CurveOnFaceEnd::Hold::Curvature, begin));
  check_joint(begin, end_frame(before, true), true);
  // Held at its point only: the free curve's shape through the same points.
  CurveOnFaceEnd point;
  point.hold = CurveOnFaceEnd::Hold::Point;
  const ModelCurve pinned = mitcad::geometry::curve_on_face(
      body, "F1:side0", {round_at(-90.0, 3.0), round_at(-50.0, 6.0), round_at(-10.0, 8.0)}, point, point);
  for (int i = 0; i <= 16; ++i) {
    CHECK(point_at(pinned, i / 16.0).Distance(point_at(first, i / 16.0)) <= 1e-6);
  }
}

// On a wavy B-spline face cut to u 0.1 to 0.9 and v 0.2 to 0.8 (as the
// trimmed test's): a free curve, then one from its end held Curvature,
// meeting it within 0.01 degrees and 1 % of its curvature, on the face
// within 1e-6 mm all along; a direction tilted off the face is carried
// into its tangent plane, the curve leaving along the first one.
void test_held_ends_on_a_freeform_face() {
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 4);
  for (int i = 1; i <= 4; ++i) {
    for (int j = 1; j <= 4; ++j) {
      poles(i, j) = gp_Pnt(i * 10.0, j * 10.0, ((i + 2 * j) % 3) * 4.0);
    }
  }
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities(1) = 4;
  multiplicities(2) = 4;
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(poles, knots, knots, multiplicities, multiplicities, 3, 3);
  BRepBuilderAPI_MakeFace make(surface, 0.1, 0.9, 0.2, 0.8, 1e-7);
  CHECK(make.IsDone());
  const TopoDS_Face face = make.Face();
  const Shape body(face, std::vector<Shape::NamedFace>{{face, {"F3:patch"}}});
  const ModelCurve first = mitcad::geometry::curve_on_face(
      body, "F3:patch", {surface->Value(0.2, 0.3), surface->Value(0.35, 0.45), surface->Value(0.5, 0.5)});
  const CurveEndFrame joint = end_frame(first, true);
  const ModelCurve second = mitcad::geometry::curve_on_face(
      body, "F3:patch", {joint.at, surface->Value(0.65, 0.6), surface->Value(0.8, 0.4)},
      held_as(CurveOnFaceEnd::Hold::Curvature, joint), CurveOnFaceEnd());
  check_joint(joint, end_frame(second, false), true);
  for (int i = 0; i <= 64; ++i) {
    CHECK(distance_to(point_at(second, i / 64.0), face) <= 1e-6);
  }
  // Tilted half off the face: the same direction along it.
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  surface->D1(0.5, 0.5, at, du, dv);
  const gp_Vec normal = du.Crossed(dv).Normalized();
  CurveEndFrame tilted = joint;
  tilted.dir = joint.dir + normal * 0.5;
  const ModelCurve along = mitcad::geometry::curve_on_face(
      body, "F3:patch", {joint.at, surface->Value(0.65, 0.6), surface->Value(0.8, 0.4)},
      held_as(CurveOnFaceEnd::Hold::Tangent, tilted), CurveOnFaceEnd());
  check_joint(joint, end_frame(along, false), false);
}

// A held end off the face and a direction square to it are refused in
// words; the same point free is taken to the face.
void test_held_end_refusals() {
  const Shape body = cylinder(false);
  CurveOnFaceEnd point;
  point.hold = CurveOnFaceEnd::Hold::Point;
  CHECK(test::throws_with(
      [&] {
        mitcad::geometry::curve_on_face(body, "F1:side0", {gp_Pnt(11.0, 0.0, 10.0), round_at(60.0, 10.0)}, point,
                                        CurveOnFaceEnd());
      },
      "off the face"));
  const ModelCurve taken = mitcad::geometry::curve_on_face(
      body, "F1:side0", {gp_Pnt(11.0, 0.0, 10.0), round_at(60.0, 10.0)}, CurveOnFaceEnd(), CurveOnFaceEnd());
  CHECK(point_at(taken, 0.0).Distance(round_at(0.0, 10.0)) <= 1e-6);
  CurveOnFaceEnd radial;
  radial.hold = CurveOnFaceEnd::Hold::Tangent;
  radial.tangent = gp_Vec(1.0, 0.0, 0.0);
  CHECK(test::throws_with(
      [&] {
        mitcad::geometry::curve_on_face(body, "F1:side0", {round_at(0.0, 10.0), round_at(60.0, 10.0)}, radial,
                                        CurveOnFaceEnd());
      },
      "square to the face"));
}

// The circle of radius 10 about +Z at height z, counter-clockwise seen
// from +Z, as a path.
Path circle_at(double z) {
  ModelCurve c;
  c.kind = ModelCurveKind::Conic;
  c.center = gp_Pnt(0.0, 0.0, z);
  c.normal = gp_Dir(0.0, 0.0, 1.0);
  c.x_axis = gp_Dir(1.0, 0.0, 0.0);
  c.major = 10.0;
  c.minor = 10.0;
  c.first = 0.0;
  c.last = 2.0 * test::kPi;
  c.closed = true;
  return Path{PathCurve{"c1", c}};
}

// The offset of a smooth source: its one piece.
ModelCurve offset(const Shape& body, const char* face, const Path& source, double distance) {
  const std::vector<ModelCurve> pieces = mitcad::geometry::offset_curve_on_face(body, face, source, distance);
  CHECK(pieces.size() == 1);
  return pieces.empty() ? ModelCurve() : pieces.front();
}

// The circle at height 10 offset along the side: +5 up to height 15 (to
// its left seen from outside), -5 down to 5; +12 would pass the top.
void test_offset_along_a_cylinder() {
  const Shape body = cylinder(false);
  const ModelCurve up = offset(body, "F1:side0", circle_at(10.0), 5.0);
  check_circle_arc(up, 15.0);
  CHECK_NEAR_TOL(length_of(up), 20.0 * test::kPi, 1e-5);
  const ModelCurve down = offset(body, "F1:side0", circle_at(10.0), -5.0);
  check_circle_arc(down, 5.0);
  CHECK(test::throws_with(
      [&] { mitcad::geometry::offset_curve_on_face(body, "F1:side0", circle_at(10.0), 12.0); }, "runs off the face"));
}

// A line as a path.
PathCurve line(const gp_Pnt& a, const gp_Pnt& b, const char* name) {
  ModelCurve c;
  c.kind = ModelCurveKind::Line;
  c.start = a;
  c.end = b;
  return PathCurve{name, c};
}

// The top of a 20 x 20 x 10 box at z = 10, named F2:top.
Shape box_top() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 20.0, 20.0, 10.0).Shape();
  TopoDS_Face top;
  for (TopExp_Explorer it(box, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - 10.0) <= 1e-9 &&
        std::abs(std::abs(surface.Plane().Axis().Direction().Z()) - 1.0) <= 1e-9) {
      top = face;
    }
  }
  CHECK(!top.IsNull());
  return Shape(box, std::vector<Shape::NamedFace>{{top, {"F2:top"}}});
}

// A line along +X across the top at y = 5: 4 to its left (+Y seen from
// above) is y = 9, -4 is y = 1, -6 runs off the top; a line above the top
// is refused.
void test_offset_along_a_plane() {
  const Shape body = box_top();
  const Path source{line(gp_Pnt(2.0, 5.0, 10.0), gp_Pnt(18.0, 5.0, 10.0), "c1")};
  const ModelCurve left = offset(body, "F2:top", source, 4.0);
  CHECK(ends_at(left, gp_Pnt(2.0, 9.0, 10.0), gp_Pnt(18.0, 9.0, 10.0)));
  for (int i = 0; i <= 32; ++i) {
    const gp_Pnt p = point_at(left, i / 32.0);
    CHECK(std::abs(p.Y() - 9.0) <= 1e-6 && std::abs(p.Z() - 10.0) <= 1e-6);
  }
  const ModelCurve right = offset(body, "F2:top", source, -4.0);
  CHECK(ends_at(right, gp_Pnt(2.0, 1.0, 10.0), gp_Pnt(18.0, 1.0, 10.0)));
  CHECK(test::throws_with([&] { mitcad::geometry::offset_curve_on_face(body, "F2:top", source, -6.0); },
                          "runs off the face"));
  const Path above{line(gp_Pnt(2.0, 5.0, 11.0), gp_Pnt(18.0, 5.0, 11.0), "c1")};
  CHECK(test::throws_with([&] { mitcad::geometry::offset_curve_on_face(body, "F2:top", above, 4.0); },
                          "does not lie on the face"));
}

// Every sample of the piece within 1e-6 mm of the line through a and b.
void check_on_line(const ModelCurve& c, const gp_Pnt& a, const gp_Pnt& b) {
  const gp_Dir along(gp_Vec(a, b));
  for (int i = 0; i <= 32; ++i) {
    const gp_Vec p(a, point_at(c, i / 32.0));
    CHECK(p.Crossed(gp_Vec(along)).Magnitude() <= 1e-6);
  }
}

// Two lines across the top at a right angle, along +X from (2, 5) to
// (10, 5), then along +Y to (10, 15): the source turns left. 2 to its left
// (the side it turns to) is two lines cut where they cross, at (8, 7); 2
// to its right is two lines joined by the corner's own offset, the quarter
// circle of radius 2 about (10, 5) from (10, 3) to (12, 5).
void test_offset_round_a_corner() {
  const Shape body = box_top();
  const Path corner{line(gp_Pnt(2.0, 5.0, 10.0), gp_Pnt(10.0, 5.0, 10.0), "c1"),
                    line(gp_Pnt(10.0, 5.0, 10.0), gp_Pnt(10.0, 15.0, 10.0), "c2")};
  const std::vector<ModelCurve> inside = mitcad::geometry::offset_curve_on_face(body, "F2:top", corner, 2.0);
  CHECK(inside.size() == 2);
  if (inside.size() == 2) {
    CHECK(ends_at(inside[0], gp_Pnt(2.0, 7.0, 10.0), gp_Pnt(8.0, 7.0, 10.0)));
    CHECK(ends_at(inside[1], gp_Pnt(8.0, 7.0, 10.0), gp_Pnt(8.0, 15.0, 10.0)));
    check_on_line(inside[0], gp_Pnt(2.0, 7.0, 10.0), gp_Pnt(8.0, 7.0, 10.0));
    check_on_line(inside[1], gp_Pnt(8.0, 7.0, 10.0), gp_Pnt(8.0, 15.0, 10.0));
  }
  const std::vector<ModelCurve> outside = mitcad::geometry::offset_curve_on_face(body, "F2:top", corner, -2.0);
  CHECK(outside.size() == 3);
  if (outside.size() == 3) {
    CHECK(ends_at(outside[0], gp_Pnt(2.0, 3.0, 10.0), gp_Pnt(10.0, 3.0, 10.0)));
    CHECK(ends_at(outside[1], gp_Pnt(10.0, 3.0, 10.0), gp_Pnt(12.0, 5.0, 10.0)));
    CHECK(ends_at(outside[2], gp_Pnt(12.0, 5.0, 10.0), gp_Pnt(12.0, 15.0, 10.0)));
    for (int i = 0; i <= 32; ++i) {
      const gp_Pnt p = point_at(outside[1], i / 32.0);
      CHECK(std::abs(p.Distance(gp_Pnt(10.0, 5.0, 10.0)) - 2.0) <= 1e-4);
      CHECK(p.X() >= 10.0 - 1e-6 && p.Y() <= 5.0 + 1e-6);
    }
  }
  // Runs too short for the distance on the side the source turns to: the
  // first line 1 long, offset 2 to its left, never meets the second's.
  const Path short_run{line(gp_Pnt(9.0, 5.0, 10.0), gp_Pnt(10.0, 5.0, 10.0), "c1"),
                       line(gp_Pnt(10.0, 5.0, 10.0), gp_Pnt(10.0, 15.0, 10.0), "c2")};
  CHECK(test::throws_with([&] { mitcad::geometry::offset_curve_on_face(body, "F2:top", short_run, 2.0); },
                          "meet nowhere at a corner"));
}

// A closed square of four lines round the top's middle, counter-clockwise
// seen from above: 2 to its left (inwards) is the smaller square of four
// lines; 2 to its right (outwards) four lines and four quarter circles.
void test_offset_of_a_closed_source_with_corners() {
  const Shape body = box_top();
  const Path square{line(gp_Pnt(5.0, 5.0, 10.0), gp_Pnt(15.0, 5.0, 10.0), "c1"),
                    line(gp_Pnt(15.0, 5.0, 10.0), gp_Pnt(15.0, 15.0, 10.0), "c2"),
                    line(gp_Pnt(15.0, 15.0, 10.0), gp_Pnt(5.0, 15.0, 10.0), "c3"),
                    line(gp_Pnt(5.0, 15.0, 10.0), gp_Pnt(5.0, 5.0, 10.0), "c4")};
  const std::vector<ModelCurve> inside = mitcad::geometry::offset_curve_on_face(body, "F2:top", square, 2.0);
  CHECK(inside.size() == 4);
  double length = 0.0;
  for (const ModelCurve& piece : inside) {
    length += length_of(piece);
  }
  CHECK_NEAR_TOL(length, 24.0, 1e-6);
  const std::vector<ModelCurve> outside = mitcad::geometry::offset_curve_on_face(body, "F2:top", square, -2.0);
  CHECK(outside.size() == 8);
  length = 0.0;
  for (const ModelCurve& piece : outside) {
    length += length_of(piece);
  }
  // Four sides of 10 and a whole circle of radius 2 round the corners.
  CHECK_NEAR_TOL(length, 40.0 + 4.0 * test::kPi, 1e-5);
}

// A sphere of radius 10 about the origin: its equator offset a quarter of
// a half meridian (5 pi / 2) to its left seen from outside (north) is the
// circle of latitude 45 degrees, of radius 10 cos 45 at height 10 sin 45.
void test_offset_along_a_sphere() {
  const TopoDS_Shape solid = BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, 0.0), 10.0).Shape();
  const TopoDS_Face face = face_of_type(solid, GeomAbs_Sphere);
  CHECK(!face.IsNull());
  const Shape body(solid, std::vector<Shape::NamedFace>{{face, {"F4:sphere"}}});
  const ModelCurve north = offset(body, "F4:sphere", circle_at(0.0), 2.5 * test::kPi);
  const double r = 10.0 * std::cos(test::kPi / 4.0);
  for (int i = 0; i <= 64; ++i) {
    const gp_Pnt p = point_at(north, i / 64.0);
    CHECK(std::abs(std::hypot(p.X(), p.Y()) - r) <= 1e-4);
    CHECK(std::abs(p.Z() - r) <= 1e-4);
    CHECK(distance_to(p, face) <= 1e-6);
  }
}

} // namespace

MITCAD_BUNDLED_TEST(curve_on_face) {
  test::guarded("curve through points on a cylinder", test_curve_through_points_on_a_cylinder);
  test::guarded("curve through points on a trimmed B-spline face",
                test_curve_through_points_on_a_trimmed_bspline_face);
  test::guarded("curve across a hole is refused", test_curve_across_a_hole_is_refused);
  test::guarded("curve refusals", test_curve_refusals);
  test::guarded("held ends on a cylinder", test_held_ends_on_a_cylinder);
  test::guarded("held ends on a freeform face", test_held_ends_on_a_freeform_face);
  test::guarded("held end refusals", test_held_end_refusals);
  test::guarded("offset along a cylinder", test_offset_along_a_cylinder);
  test::guarded("offset along a plane", test_offset_along_a_plane);
  test::guarded("offset along a sphere", test_offset_along_a_sphere);
  test::guarded("offset round a corner", test_offset_round_a_corner);
  test::guarded("offset of a closed source with corners", test_offset_of_a_closed_source_with_corners);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("curves on faces: all checks passed\n");
  return 0;
}
