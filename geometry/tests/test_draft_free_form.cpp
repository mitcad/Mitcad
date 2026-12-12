// SPDX-License-Identifier: MIT
// Drafts of free-form faces and drafts that change the body's topology
// (mitcad#2971), on the two designs of the CAD acid tests that reported
// them, rebuilt here from their dimensions.
//
// The volcano: a cone frustum on the z axis (radius 100 at z = 0, 40 at
// z = 200, its side leaning 16.70 degrees inward) with six holes of
// diameter 10, 50 deep, cut into its top on a circle of radius 32 (3 inside
// the rim). Its side drafted to lean 18 degrees inward about the bottom
// face: the top rim shrinks to radius 35.02 and each hole, reaching out to
// radius 37, breaks out through the side near the top. The kernel's draft
// alone left the top face's outer loop crossing the holes' loops; the holes
// are filled for the draft and cut out again. The volume is the drafted
// frustum's less the six holes' parts inside it, integrated here.
//
// The bracelet: a closed spline through eight points extruded 25 up, its
// top edge rounded with 3, four pins of diameter 6, 10 high, joined on the
// top; the spline side drafted 3 degrees outward about the bottom face, the
// tangent chain taking the rounding along. The side is a surface of
// linear extrusion of the spline, which the kernel's draft did not tilt
// (port patch 2971 rules it from the section by the fixed plane); the
// rounding is taken away, the side drafted and the top edge rounded again
// with 3.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepTools_Modifier.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <ShapeCustom_ConvertToBSpline.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// MitCad's own volume (integrated span by span): OCCT's fixed Gauss points
// are hundreds of mm3 off on the extruded periodic spline's side.
double volume_of(const Shape& shape) { return mass_properties(shape).volume; }

bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

int solid_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The faces whose names begin with `prefix`.
int faces_from(const Shape& shape, const std::string& prefix) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const NameList& names = shape.face_names(i);
    if (std::any_of(names.begin(), names.end(),
                    [&](const std::string& name) { return name.rfind(prefix, 0) == 0; })) {
      ++count;
    }
  }
  return count;
}

ShapePtr cut(const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(BooleanOp::Cut, {&target}, tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.front().shape;
}

ShapePtr joined(const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(BooleanOp::Join, {&target}, tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.front().shape;
}

ShapePtr cylinder(const std::string& feature, double x, double y, double z, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(x, y, z);
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

// The area of a circle of radius r at distance d from the centre of a
// circle of radius big that lies inside that circle.
double overlap(double big, double r, double d) {
  if (d + r <= big) {
    return kPi * r * r;
  }
  if (d >= big + r) {
    return 0.0;
  }
  const double a = r * r * std::acos((d * d + r * r - big * big) / (2.0 * d * r));
  const double b = big * big * std::acos((d * d + big * big - r * r) / (2.0 * d * big));
  const double c = 0.5 * std::sqrt((-d + r + big) * (d + r - big) * (d - r + big) * (d + r + big));
  return a + b - c;
}

// Simpson's rule over [a, b] in n (even) steps.
double integral(const std::function<double(double)>& f, double a, double b, int n) {
  const double h = (b - a) / n;
  double sum = f(a) + f(b);
  for (int i = 1; i < n; ++i) {
    sum += f(a + i * h) * (i % 2 == 1 ? 4.0 : 2.0);
  }
  return sum * h / 3.0;
}

void test_cone_drafted_into_holes() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Cone;
  spec.a = 100;
  spec.b = 40;
  spec.c = 200;
  ShapePtr body = primitive(spec);
  for (int k = 0; k < 6; ++k) {
    const double angle = k * kPi / 3.0;
    body = cut(*body, *cylinder("F" + std::to_string(2 + k), 32 * std::cos(angle), 32 * std::sin(angle), 150, 5, 60));
  }
  DraftSpec draft_spec;
  draft_spec.faces = {"F1:side0"};
  draft_spec.plane = Tool::of_face(body, "F1:bottom");
  draft_spec.angle = 18.0 * kPi / 180.0;
  const ShapePtr drafted = draft("F8", *body, draft_spec);
  CHECK(BRepCheck_Analyzer(drafted->occt()).IsValid());
  CHECK(solid_count(*drafted) == 1);
  const double slope = std::tan(draft_spec.angle);
  const auto radius = [slope](double z) { return 100.0 - z * slope; };
  const double top = radius(200.0);
  const double frustum = kPi * 200.0 / 3.0 * (100.0 * 100.0 + 100.0 * top + top * top);
  const double holes = 6.0 * integral([&](double z) { return overlap(radius(z), 5.0, 32.0); }, 150.0, 200.0, 20000);
  CHECK_NEAR_TOL(volume_of(*drafted), frustum - holes, 1e-6);
  // Each hole breaks out through the side near the top, and stays inside
  // lower down.
  CHECK(!inside(*drafted, gp_Pnt(36, 0, 195)));
  CHECK(!inside(*drafted, gp_Pnt(36, 0, 199)));
  CHECK(inside(*drafted, gp_Pnt(35.5, 0, 140)));
  CHECK(inside(*drafted, gp_Pnt(30, 10, 100)));
  // The side, the top and every hole's wall keep their names.
  CHECK(faces_from(*drafted, "F1:side0") >= 1);
  CHECK(faces_from(*drafted, "F1:top") >= 1);
  for (int k = 0; k < 6; ++k) {
    CHECK(faces_from(*drafted, "F" + std::to_string(2 + k) + ":") >= 1);
  }
}

// The bracelet's outline: the closed C2 cubic spline through the points,
// parameterised by chord length.
Region outline() {
  const std::vector<gp_Pnt2d> points = {{60, 0},   {42, 30},   {0, 40}, {-42, 30},
                                        {-60, 0},  {-42, -28}, {0, -35}, {42, -28}};
  occ::handle<NCollection_HArray1<gp_Pnt2d>> through = new NCollection_HArray1<gp_Pnt2d>(1, 8);
  // A periodic interpolation takes one parameter more than points: the
  // closing chord's end.
  occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, 9);
  double length = 0.0;
  for (int i = 0; i < 8; ++i) {
    through->SetValue(i + 1, points[static_cast<std::size_t>(i)]);
    if (i > 0) {
      length += points[static_cast<std::size_t>(i)].Distance(points[static_cast<std::size_t>(i - 1)]);
    }
    at->SetValue(i + 1, length);
  }
  at->SetValue(9, length + points[7].Distance(points[0]));
  Geom2dAPI_Interpolate interpolate(through, at, true, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const occ::handle<Geom2d_BSplineCurve> curve = interpolate.Curve();
  Segment spline;
  spline.name = "c9";
  spline.kind = SegmentKind::BSpline;
  spline.degree = curve->Degree();
  spline.periodic = curve->IsPeriodic();
  for (int i = 1; i <= curve->NbPoles(); ++i) {
    spline.poles.push_back(curve->Pole(i));
  }
  for (int i = 1; i <= curve->NbKnots(); ++i) {
    spline.knots.push_back(curve->Knot(i));
    spline.multiplicities.push_back(curve->Multiplicity(i));
  }
  spline.start = spline.end = curve->Value(curve->FirstParameter());
  Region region;
  region.name = "r{c9}";
  region.loops.push_back(Loop{{spline}});
  return region;
}

// The body with its surfaces of linear extrusion stored as B-spline
// surfaces (linear along the extrusion), as a file stores an extruded side,
// its faces keeping their names (mitcad#4457).
ShapePtr extrusions_as_bsplines(const Shape& body) {
  occ::handle<ShapeCustom_ConvertToBSpline> conversion = new ShapeCustom_ConvertToBSpline();
  conversion->SetExtrusionMode(true);
  conversion->SetRevolutionMode(false);
  conversion->SetOffsetMode(false);
  conversion->SetPlaneMode(false);
  BRepTools_Modifier modifier(body.occt(), conversion);
  CHECK(modifier.IsDone());
  std::vector<Shape::NamedFace> faces;
  for (int i = 0; i < body.face_count(); ++i) {
    faces.push_back({modifier.ModifiedShape(body.face(i)), body.face_names(i)});
  }
  return std::make_shared<Shape>(modifier.ModifiedShape(body.occt()), faces);
}

// The bracelet drafted with its rounding; `as_bspline`: its spline side
// stored as a B-spline surface before the draft (mitcad#4457), which the
// draft tilts and the tangent chain takes as the side it is (not as a
// rounding) all the same.
void spline_side_drafted_with_its_rounding(bool as_bspline) {
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.regions = {outline()};
  spec.start = 0;
  spec.end = 25;
  const ShapePtr extruded = extrude(spec);
  // The outline's length, for the volume the draft adds: each edge once
  // (an explorer of the solid meets the bottom edge in both its faces).
  double length = 0.0;
  for (int e = 0; e < extruded->edge_count(); ++e) {
    const BRepAdaptor_Curve curve(extruded->edge(e));
    if (std::abs(curve.Value(curve.FirstParameter()).Z()) < 1e-9 &&
        std::abs(curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Z()) < 1e-9) {
      length += GCPnts_AbscissaPoint::Length(curve);
    }
  }
  CHECK(length > 300.0);
  ShapePtr body = fillet("F7", *extruded, {"E{F2:end(r{c9})|F2:side(c9)}"}, 3);
  const int roundings = faces_from(*body, "F7:");
  CHECK(roundings >= 1);
  const double pins[4][2] = {{30, 12}, {-30, 12}, {-30, -12}, {30, -12}};
  for (int k = 0; k < 4; ++k) {
    body = joined(*body, *cylinder("F" + std::to_string(10 + k), pins[k][0], pins[k][1], 25, 3, 10));
  }
  CHECK(!inside(*body, gp_Pnt(60.5, 0, 20)));
  if (as_bspline) {
    body = extrusions_as_bsplines(*body);
    const std::vector<int> side = body->find_faces("F2:side(c9)");
    CHECK(side.size() == 1);
    if (side.size() != 1) {
      return;
    }
    CHECK(BRepAdaptor_Surface(body->face(side.front())).GetType() == GeomAbs_BSplineSurface);
    CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  }

  DraftSpec draft_spec;
  draft_spec.faces = {"F2:side(c9)"};
  draft_spec.plane = Tool::of_face(body, "F2:start(r{c9})");
  draft_spec.angle = -3.0 * kPi / 180.0;
  draft_spec.tangent_chain = true;
  const ShapePtr drafted = draft("F16", *body, draft_spec);
  CHECK(BRepCheck_Analyzer(drafted->occt()).IsValid());
  CHECK(solid_count(*drafted) == 1);
  // The side leans out by 3 degrees: at z = 20 it stands 20 tan 3 = 1.05
  // further out than the outline (60.008 at most).
  CHECK(inside(*drafted, gp_Pnt(60.5, 0, 20)));
  CHECK(inside(*drafted, gp_Pnt(60.95, 0, 20)));
  CHECK(!inside(*drafted, gp_Pnt(61.3, 0, 20)));
  CHECK(inside(*drafted, gp_Pnt(30, 12, 34)));
  // The rounding is made again under its own name; the pins stay.
  CHECK(faces_from(*drafted, "F7:") == roundings);
  CHECK(faces_from(*drafted, "F2:side(c9)") == 1);
  for (int k = 0; k < 4; ++k) {
    CHECK(faces_from(*drafted, "F" + std::to_string(10 + k) + ":") >= 1);
  }
  // The volume grows by the outline's offset swept up the side (the
  // outline is convex: its offset by d holds its area, length times d and
  // pi d squared). The rounding takes away r^2 (cot(a / 2) - (pi - a) / 2)
  // per unit of its length from a corner of angle a: 90 degrees before,
  // 87 after (the side leans out over its foot), along the outline (its
  // offset by 25 tan 3 after, 2 pi times that longer). Measured so along
  // the edge rather than its section's centroid, within 0.5 %.
  const double t = std::tan(3.0 * kPi / 180.0);
  const double swept = length * t * 25.0 * 25.0 / 2.0 + kPi * t * t * 25.0 * 25.0 * 25.0 / 3.0;
  const double corner = kPi / 2.0 - 3.0 * kPi / 180.0;
  const double rounded_before = 9.0 * (1.0 - kPi / 4.0) * length;
  const double rounded_after =
      9.0 * (1.0 / std::tan(corner / 2.0) - (kPi - corner) / 2.0) * (length + 2.0 * kPi * 25.0 * t);
  CHECK_NEAR_TOL(volume_of(*drafted) - volume_of(*body), swept + rounded_before - rounded_after, 5e-3);
}

void test_spline_side_drafted_with_its_rounding() { spline_side_drafted_with_its_rounding(false); }

void test_bspline_side_drafted_with_its_rounding() { spline_side_drafted_with_its_rounding(true); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_free_form) {
  test::guarded("cone drafted into holes", test::test_cone_drafted_into_holes);
  test::guarded("spline side drafted with its rounding", test::test_spline_side_drafted_with_its_rounding);
  test::guarded("B-spline side drafted with its rounding", test::test_bspline_side_drafted_with_its_rounding);
  if (test::failures == 0) {
    std::puts("test_draft_free_form: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
