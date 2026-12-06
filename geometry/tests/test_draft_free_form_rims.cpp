// SPDX-License-Identifier: MIT
// Drafts of extruded spline sides whose rims are rounded, notched or stood
// on (mitcad#3459, OCCT port patch 3459), on designs of the stress corpus
// rebuilt here from their dimensions. Each side is drafted 3 degrees about
// the bottom face, so that the body narrows toward the top.
//
// - A prism 1000 high whose top rim is rounded with 64: the draft takes the
//   rounding away (Defeaturing rebuilds the rim within 3.6e-4) and makes it
//   again on the drafted side. The kernel's draft projected the rim's new
//   curve back onto the drafted side within that tolerance and grew it to
//   1.70 to cover the projection; now the rim is the drafted side's own
//   section, exact.
// - The same prism with three holes beside one end and two cylinders
//   standing on the top beside the other: taken away, the holes left the
//   rim in three pieces, and the kernel's draft cut the rim's new curve
//   with a face it lies in at a vertex between two pieces, which went to
//   the seam 2300 mm away.
// - A prism 25 high with a square notch through its top rim: its rim and
//   the notch's top edges rounded after the draft, across the drafted
//   side's seam. The drafted side was closed but not periodic, and the
//   rounding stopped at its seam; it is now periodic, as the extrusion is.
//   With the design's radius 1.6 the notch's walls end on the top shorter
//   than the radius, and the kernel dropped a wall's top edge's rounding
//   as under the rim's ball (mitcad#3614); it stays now.
// - A plate 1 high, its rim rounded with 0.2, a notch 0.48 wide cut through
//   the rim: drafted, the rim moves in by 0.05 and the rounding made again
//   would reach past the notch's back wall; the notch is taken away from
//   the plate without its rounding, the rim rounded again whole and the
//   notch cut again. Taking the notch away from the rounded plate ran for
//   minutes in the kernel and failed.
// - Three designs that build since other merges, kept: a box plate with a
//   notch at its rim rounded after the draft, a spline plate with a turned
//   cube at its closing point drafted and holes cut after, a spline prism
//   with a turned cube at its closing point drafted and holes cut after.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <limits>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRep_Tool.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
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

bool valid(const Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

// The largest tolerance of the shape's vertices and edges.
double largest_tolerance(const Shape& shape) {
  double largest = 0.0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_VERTEX); it.More(); it.Next()) {
    largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  for (TopExp_Explorer it(shape.occt(), TopAbs_EDGE); it.More(); it.Next()) {
    largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
  }
  return largest;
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

// The name of the edge nearest the point.
std::string edge_near(const Shape& shape, const gp_Pnt& point) {
  const TopoDS_Vertex at = BRepBuilderAPI_MakeVertex(point);
  double best = std::numeric_limits<double>::max();
  int nearest = -1;
  for (int e = 0; e < shape.edge_count(); ++e) {
    BRepExtrema_DistShapeShape distance(at, shape.edge(e));
    if (distance.IsDone() && distance.Value() < best) {
      best = distance.Value();
      nearest = e;
    }
  }
  if (nearest < 0) {
    throw std::runtime_error("no edge near the point");
  }
  return shape.edge_name(nearest);
}

ShapePtr combined(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  if (result.pieces.size() != 1) {
    throw std::runtime_error("the boolean gave " + std::to_string(result.pieces.size()) + " pieces");
  }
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

// A box of the sizes with its first corner at (x, y, z), its x axis turned
// by `turn` (radians) about the vertical.
ShapePtr box(const std::string& feature, double x, double y, double z, double length, double width,
             double height, double turn = 0.0) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(x, y, z);
  spec.frame.x_axis = gp_Dir(std::cos(turn), std::sin(turn), 0.0);
  spec.frame.y_axis = gp_Dir(-std::sin(turn), std::cos(turn), 0.0);
  spec.kind = PrimitiveKind::Box;
  spec.a = length;
  spec.b = width;
  spec.c = height;
  return primitive(spec);
}

// The faces of the body drafted 3 degrees about the face `bottom`.
ShapePtr drafted(const ShapePtr& body, const std::vector<std::string>& faces, const std::string& bottom) {
  DraftSpec spec;
  spec.faces = faces;
  spec.plane = Tool::of_face(body, bottom);
  spec.angle = 3.0 * kPi / 180.0;
  return draft("F9", *body, spec);
}

// A closed cubic spline through the points, parameterised by chord length
// (a sketch's closed fitted spline).
Region outline(const std::vector<gp_Pnt2d>& points) {
  const int n = static_cast<int>(points.size());
  occ::handle<NCollection_HArray1<gp_Pnt2d>> through = new NCollection_HArray1<gp_Pnt2d>(1, n);
  // A periodic interpolation takes one parameter more than points.
  occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, n + 1);
  double length = 0.0;
  for (int i = 0; i < n; ++i) {
    through->SetValue(i + 1, points[static_cast<std::size_t>(i)]);
    if (i > 0) {
      length += points[static_cast<std::size_t>(i)].Distance(points[static_cast<std::size_t>(i - 1)]);
    }
    at->SetValue(i + 1, length);
  }
  at->SetValue(n + 1, length + points.back().Distance(points.front()));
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

// The outline scaled from the stress corpus's eight points.
std::vector<gp_Pnt2d> points(double x, double y_up, double y_down, double x_up, double x_down, double yy_up,
                             double yy_down) {
  return {{x, 0},           {x_up, yy_up},    {0, y_up},       {-x_up, yy_up},
          {-x, 0},          {-x_down, -yy_down}, {0, -y_down}, {x_down, -yy_down}};
}

ShapePtr spline_prism(const std::vector<gp_Pnt2d>& through, double height) {
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.regions = {outline(through)};
  spec.start = 0;
  spec.end = height;
  return extrude(spec);
}

const std::string kSide = "F2:side(c9)";
const std::string kTop = "F2:end(r{c9})";
const std::string kBottom = "F2:start(r{c9})";
const std::string kRim = "E{F2:end(r{c9})|F2:side(c9)}";

// 1200 by 720 / 880, closing at (1200, 0).
std::vector<gp_Pnt2d> large_outline() { return points(1200, 720, 880, 909, 789, 606, 526); }
// 30 by 18 / 22, closing at (30, 0).
std::vector<gp_Pnt2d> small_outline() { return points(30, 18, 22, 22.7, 19.7, 15.1, 13.1); }
// 500 by 90 / 110, closing at (500, 0).
std::vector<gp_Pnt2d> plate_outline() { return points(500, 90, 110, 379, 329, 75.7, 65.7); }

void test_rounded_prism_drafted_exactly() {
  const ShapePtr prism = spline_prism(large_outline(), 1000);
  const ShapePtr body = fillet("F3", *prism, {kRim}, 64);
  const ShapePtr result = drafted(body, {kSide}, kBottom);
  CHECK(valid(*result));
  CHECK(solid_count(*result) == 1);
  // The rim on the drafted side's section: no tolerance grown over it (1.70
  // before).
  CHECK(largest_tolerance(*result) < 0.01);
  CHECK(faces_from(*result, "F3:") >= 1);
  CHECK(faces_from(*result, kSide) >= 1);
  // The side runs in by 500 tan 3 = 26.2 at half height beside the closing
  // point (1200, 0).
  CHECK(inside(*result, gp_Pnt(1165, 0, 500)));
  CHECK(!inside(*result, gp_Pnt(1182, 0, 500)));
}

void test_prism_with_holes_and_pads_drafted() {
  ShapePtr body = spline_prism(large_outline(), 1000);
  const double ys[3] = {-190, 0, 190};
  for (int k = 0; k < 3; ++k) {
    body = combined(BooleanOp::Cut, *body, *cylinder("F" + std::to_string(3 + k), -1072, ys[k], 600, 65, 400));
  }
  body = combined(BooleanOp::Join, *body, *cylinder("F6", 1072, -75.00000005, 1000, 75, 150));
  body = combined(BooleanOp::Join, *body, *cylinder("F7", 1072, 75.00000005, 1000, 75, 150));
  const ShapePtr result = drafted(body, {kSide}, kBottom);
  CHECK(valid(*result));
  CHECK(solid_count(*result) == 1);
  // The holes and the cylinders stay.
  for (const char* feature : {"F3:", "F4:", "F5:", "F6:", "F7:"}) {
    CHECK(faces_from(*result, feature) >= 1);
  }
  CHECK(!inside(*result, gp_Pnt(-1072, 0, 800)));
  CHECK(inside(*result, gp_Pnt(1072, -75, 1100)));
  CHECK(inside(*result, gp_Pnt(1072, 75, 1100)));
  // The side runs in by 26.2 at half height beside the closing point.
  CHECK(inside(*result, gp_Pnt(1165, 0, 500)));
  CHECK(!inside(*result, gp_Pnt(1182, 0, 500)));
}

void test_notched_prism_rounded_across_the_drafted_seam() {
  ShapePtr body = spline_prism(small_outline(), 25);
  body = combined(BooleanOp::Cut, *body, *box("F3", -1.9, 16.1, 12.5, 3.8, 3.8, 12.5));
  const ShapePtr drafted_body = drafted(body, {kSide}, kBottom);
  CHECK(valid(*drafted_body));
  // The rim (in by 25 tan 3 = 1.31 at the top) and the notch's three top
  // edges, as the design picks them, rounded with the design's 1.6
  // (mitcad#3614). Drafted, the notch's walls end on the top 0.55 and 0.66
  // long, shorter than the radius, and the rim's rounding ends at them at a
  // slant: the kernel took the shorter wall's top edge for an edge under
  // the rim's ball and dropped its rounding, and the result was invalid
  // from 0.6 on (0.5 built). Now that rounding stays.
  std::vector<std::string> edges;
  for (const gp_Pnt& at : {gp_Pnt(0, -20.7, 25), gp_Pnt(0, 16.1, 25), gp_Pnt(-1.9, 16.35, 25),
                           gp_Pnt(1.9, 16.35, 25)}) {
    edges.push_back(edge_near(*drafted_body, at));
  }
  const ShapePtr result = fillet("F5", *drafted_body, edges, 1.6);
  CHECK(valid(*result));
  CHECK(solid_count(*result) == 1);
  CHECK(faces_from(*result, "F5:") >= 4);
  // Rounded across the side's closing point (28.69, 0 at the top): the
  // corner is gone there.
  CHECK(!inside(*result, gp_Pnt(28.5, 0, 24.9)));
  CHECK(inside(*result, gp_Pnt(26, 0, 24.9)));
  // Both notch walls' top edges rounded: their corners with the top gone.
  CHECK(!inside(*result, gp_Pnt(1.95, 16.35, 24.95)));
  CHECK(!inside(*result, gp_Pnt(-1.95, 16.35, 24.95)));
  CHECK(inside(*result, gp_Pnt(5, 10, 24.9)));
}

void test_rounded_notched_plate_drafted() {
  ShapePtr body = spline_prism(plate_outline(), 1);
  body = fillet("F3", *body, {kRim}, 0.2);
  body = combined(BooleanOp::Cut, *body, *box("F4", -0.24, 89.76, 0.5, 0.48, 0.48, 0.5));
  const ShapePtr result = drafted(body, {kSide}, kBottom);
  CHECK(valid(*result));
  CHECK(solid_count(*result) == 1);
  CHECK(faces_from(*result, "F3:") >= 1);
  CHECK(faces_from(*result, "F4:") >= 1);
  // The notch is cut again through the drafted rim (89.95 at x = 0 on the
  // top); below its floor and behind its back wall the plate stays.
  CHECK(!inside(*result, gp_Pnt(0, 89.85, 0.75)));
  CHECK(inside(*result, gp_Pnt(0, 89.85, 0.25)));
  CHECK(inside(*result, gp_Pnt(0, 89.6, 0.75)));
}

void test_notched_box_plate_rounded_after_the_draft() {
  ShapePtr body = box("F1", -500, -100, 0, 1000, 200, 1);
  body = combined(BooleanOp::Cut, *body, *box("F2", -0.24, 99.76, 0.5, 0.48, 0.48, 0.5));
  const ShapePtr drafted_body =
      drafted(body, {"F1:side0", "F1:side1", "F1:side2", "F1:side3"}, "F1:bottom");
  CHECK(valid(*drafted_body));
  // The top's edges (in by tan 3 = 0.05) and the notch's three top edges.
  std::vector<std::string> edges;
  for (const gp_Pnt& at : {gp_Pnt(0, -99.95, 1), gp_Pnt(499.95, 0, 1), gp_Pnt(-499.95, 0, 1),
                           gp_Pnt(-250, 99.95, 1), gp_Pnt(250, 99.95, 1), gp_Pnt(0, 99.76, 1),
                           gp_Pnt(-0.24, 99.85, 1), gp_Pnt(0.24, 99.85, 1)}) {
    edges.push_back(edge_near(*drafted_body, at));
  }
  const ShapePtr result = fillet("F4", *drafted_body, edges, 0.2);
  CHECK(valid(*result));
  CHECK(solid_count(*result) == 1);
  CHECK(faces_from(*result, "F4:") >= 8);
}

void test_spline_plate_with_a_turned_cube_drafted_and_holed() {
  const double turn = kPi / 4.0;
  ShapePtr body = spline_prism(plate_outline(), 1);
  // A cube 0.48 across turned 45 degrees about its centre (499.66, 0) on
  // the top, a corner over the closing point.
  body = combined(BooleanOp::Join, *body,
                  *box("F3", 499.6605987450304, -0.24 * std::sqrt(2.0), 1, 0.48, 0.48, 0.48, turn));
  body = drafted(body, {kSide}, kBottom);
  CHECK(valid(*body));
  const double ys[3] = {-0.6, 0.0, 0.6};
  for (int k = 0; k < 3; ++k) {
    body = combined(BooleanOp::Cut, *body, *cylinder("F" + std::to_string(7 + k), -300, ys[k], 0.6, 0.2, 0.4));
  }
  CHECK(valid(*body));
  CHECK(solid_count(*body) == 1);
  CHECK(faces_from(*body, "F3:") >= 1);
  CHECK(!inside(*body, gp_Pnt(-300, 0, 0.8)));
}

void test_spline_prism_with_a_turned_cube_drafted_and_holed() {
  const double turn = kPi / 4.0;
  ShapePtr body = spline_prism(small_outline(), 25);
  // A cube 3.8 across turned 45 degrees about its centre (27.31, 0) on the
  // top, over the closing point.
  body = combined(BooleanOp::Join, *body,
                  *box("F3", 27.31298423149112, -1.9 * std::sqrt(2.0), 25, 3.8, 3.8, 3.8, turn));
  body = drafted(body, {kSide}, kBottom);
  CHECK(valid(*body));
  CHECK(solid_count(*body) == 1);
  const double ys[3] = {-4.8, 0.0, 4.8};
  for (int k = 0; k < 3; ++k) {
    body = combined(BooleanOp::Cut, *body, *cylinder("F" + std::to_string(7 + k), -26.8, ys[k], 15, 1.6, 10));
  }
  CHECK(valid(*body));
  // One body (two before: the cube came apart).
  CHECK(solid_count(*body) == 1);
  CHECK(faces_from(*body, "F3:") >= 1);
  CHECK(inside(*body, gp_Pnt(27.31, 0, 27)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_free_form_rims) {
  test::guarded("rounded prism drafted exactly", test::test_rounded_prism_drafted_exactly);
  test::guarded("prism with holes and pads drafted", test::test_prism_with_holes_and_pads_drafted);
  test::guarded("notched prism rounded across the drafted seam",
                test::test_notched_prism_rounded_across_the_drafted_seam);
  test::guarded("rounded notched plate drafted", test::test_rounded_notched_plate_drafted);
  test::guarded("notched box plate rounded after the draft", test::test_notched_box_plate_rounded_after_the_draft);
  test::guarded("spline plate with a turned cube drafted and holed",
                test::test_spline_plate_with_a_turned_cube_drafted_and_holed);
  test::guarded("spline prism with a turned cube drafted and holed",
                test::test_spline_prism_with_a_turned_cube_drafted_and_holed);
  if (test::failures == 0) {
    std::puts("test_draft_free_form_rims: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
