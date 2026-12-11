// SPDX-License-Identifier: MIT
// An extruded spline's side in one face (mitcad#2930): two sketch regions
// side by side whose outline's top is one B-spline curve, split where the
// regions meet, each region holding its piece of the curve with the
// curve's own parameters (as a sketch's pieces of one spline are). The
// extrusion's side along the spline is one face on the extrusion of the
// whole curve, holding both pieces' names, as the extrusion of one region
// round the same outline has it; the body valid and of the same volume.
// Pieces of two different splines that only meet stay apart; pieces of one
// curve split at a knot where its curvature jumps are still one face, two
// curves of the sketch meeting there are two.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2dConvert.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace {

using namespace mitcad::geometry;

constexpr double kHeight = 15.0;
// Where the regions meet, on the curve's parameter (0 to 1).
constexpr double kSplit = 0.4;

// (OCCT's fixed integration points do not stop at a knot of lower
// continuity inside a face: the body of the curve with a knot measures
// 59196 mm3 whole and 59204 joined, where the joint's knot is kept `degree`
// times, against the exact 59187; its adaptive integration is further off.
// The volumes are compared to 1e-3, the side's shape exactly
// (on_the_whole_curve).)
double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The largest distance of the whole curve's points, at the extrusion's
// start and end, from the side face's surface.
double off_the_whole_curve(const TopoDS_Face& side, const occ::handle<Geom2d_BSplineCurve>& curve) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(side);
  double largest = 0.0;
  for (int i = 0; i <= 40; ++i) {
    const double t = curve->FirstParameter() + (curve->LastParameter() - curve->FirstParameter()) * i / 40.0;
    const gp_Pnt2d p = curve->Value(t);
    for (const double z : {0.0, kHeight}) {
      GeomAPI_ProjectPointOnSurf projection(gp_Pnt(p.X(), p.Y(), z), surface);
      largest = std::max(largest, projection.NbPoints() > 0 ? projection.LowerDistance() : 1.0e9);
    }
  }
  return largest;
}

Segment line(const std::string& name, const gp_Pnt2d& a, const gp_Pnt2d& b) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = a;
  s.end = b;
  return s;
}

// The outline's top: a cubic from (0, 0) to (100, 0) bulging up.
occ::handle<Geom2d_BSplineCurve> top_curve() {
  NCollection_Array1<gp_Pnt2d> poles(1, 4);
  poles.SetValue(1, gp_Pnt2d(0.0, 0.0));
  poles.SetValue(2, gp_Pnt2d(30.0, 25.0));
  poles.SetValue(3, gp_Pnt2d(70.0, 25.0));
  poles.SetValue(4, gp_Pnt2d(100.0, 0.0));
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, 1.0);
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities.SetValue(1, 4);
  multiplicities.SetValue(2, 4);
  return new Geom2d_BSplineCurve(poles, knots, multiplicities, 3);
}

// The curve's piece from `from` to `to`, its parameters its own.
Segment spline(const std::string& name, const occ::handle<Geom2d_BSplineCurve>& curve, double from, double to) {
  const occ::handle<Geom2d_BSplineCurve> piece =
      from <= curve->FirstParameter() && to >= curve->LastParameter()
          ? curve
          : Geom2dConvert::SplitBSplineCurve(curve, from, to, 1.0e-12);
  Segment s;
  s.name = name;
  s.kind = SegmentKind::BSpline;
  s.degree = piece->Degree();
  for (int i = 1; i <= piece->NbPoles(); ++i) {
    s.poles.push_back(piece->Pole(i));
  }
  for (int i = 1; i <= piece->NbKnots(); ++i) {
    s.knots.push_back(piece->Knot(i));
    s.multiplicities.push_back(piece->Multiplicity(i));
  }
  return s;
}

// Two regions under the top curve (from y -20 up to it) meeting at the
// curve's point at kSplit; the right one's piece from `right`'s curve (the
// same curve, or another through the same point).
std::vector<Region> two_regions(const occ::handle<Geom2d_BSplineCurve>& left,
                                const occ::handle<Geom2d_BSplineCurve>& right, const std::string& right_curve = "c1") {
  const gp_Pnt2d p = left->Value(kSplit);
  const gp_Pnt2d foot(p.X(), -20.0);
  Region a;
  a.name = "r{c1[c4,c5],c5[c1,c3],c3[c5,c4],c4[c3,c1]}";
  Loop la;
  la.segments.push_back(spline("c1[c4,c5]", left, 0.0, kSplit));
  la.segments.push_back(line("c5[c1,c3]", p, foot));
  la.segments.push_back(line("c3[c5,c4]", foot, gp_Pnt2d(0.0, -20.0)));
  la.segments.push_back(line("c4[c3,c1]", gp_Pnt2d(0.0, -20.0), gp_Pnt2d(0.0, 0.0)));
  a.loops.push_back(la);
  Region b;
  b.name = "r{c1[c5,c2],c2[c1,c3],c3[c2,c5],c5[c3,c1]}";
  Loop lb;
  lb.segments.push_back(spline(right_curve + "[c5,c2]", right, kSplit, 1.0));
  lb.segments.push_back(line("c2[c1,c3]", gp_Pnt2d(100.0, 0.0), gp_Pnt2d(100.0, -20.0)));
  lb.segments.push_back(line("c3[c2,c5]", gp_Pnt2d(100.0, -20.0), foot));
  lb.segments.push_back(line("c5[c3,c1]", foot, p));
  b.loops.push_back(lb);
  return {a, b};
}

// The same outline as one region, the curve whole.
Region one_region(const occ::handle<Geom2d_BSplineCurve>& curve) {
  Region r;
  r.name = "r{c1,c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
  Loop loop;
  loop.segments.push_back(spline("c1", curve, 0.0, 1.0));
  loop.segments.push_back(line("c2[c1,c3]", gp_Pnt2d(100.0, 0.0), gp_Pnt2d(100.0, -20.0)));
  loop.segments.push_back(line("c3[c2,c4]", gp_Pnt2d(100.0, -20.0), gp_Pnt2d(0.0, -20.0)));
  loop.segments.push_back(line("c4[c3,c1]", gp_Pnt2d(0.0, -20.0), gp_Pnt2d(0.0, 0.0)));
  r.loops.push_back(loop);
  return r;
}

ShapePtr prism(const std::vector<Region>& regions) {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions = regions;
  spec.side1.distance = kHeight;
  return extrude_feature(spec);
}

// The faces of the body that are not planes (the sides along the top).
std::vector<int> curved_faces(const Shape& body) {
  std::vector<int> faces;
  for (int i = 0; i < body.face_count(); ++i) {
    if (BRepAdaptor_Surface(body.face(i), false).GetType() != GeomAbs_Plane) {
      faces.push_back(i);
    }
  }
  return faces;
}

// The edges of a face running up the extrusion (their ends at two heights).
int upright_edges(const TopoDS_Shape& face) {
  int count = 0;
  for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
    TopoDS_Vertex v0, v1;
    TopExp::Vertices(TopoDS::Edge(x.Current()), v0, v1);
    count += std::abs(BRep_Tool::Pnt(v0).Z() - BRep_Tool::Pnt(v1).Z()) > 1.0e-6 ? 1 : 0;
  }
  return count;
}

// A top curve whose knot at kSplit is twice (mitcad#2930): its tangent goes
// on there, its curvature jumps.
occ::handle<Geom2d_BSplineCurve> top_curve_with_a_knot() {
  NCollection_Array1<gp_Pnt2d> poles(1, 6);
  poles.SetValue(1, gp_Pnt2d(0.0, 0.0));
  poles.SetValue(2, gp_Pnt2d(15.0, 20.0));
  poles.SetValue(3, gp_Pnt2d(30.0, 28.0));
  poles.SetValue(4, gp_Pnt2d(50.0, 30.0));
  poles.SetValue(5, gp_Pnt2d(80.0, 25.0));
  poles.SetValue(6, gp_Pnt2d(100.0, 0.0));
  NCollection_Array1<double> knots(1, 3);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, kSplit);
  knots.SetValue(3, 1.0);
  NCollection_Array1<int> multiplicities(1, 3);
  multiplicities.SetValue(1, 4);
  multiplicities.SetValue(2, 2);
  multiplicities.SetValue(3, 4);
  return new Geom2d_BSplineCurve(poles, knots, multiplicities, 3);
}

void check_one_side_face(const occ::handle<Geom2d_BSplineCurve>& curve) {
  const ShapePtr whole = prism({one_region(curve)});
  const ShapePtr split = prism(two_regions(curve, curve));
  CHECK(whole && split);
  if (!whole || !split) {
    return;
  }
  CHECK(BRepCheck_Analyzer(split->occt()).IsValid());
  CHECK_NEAR_TOL(volume(split->occt()), volume(whole->occt()), 1.0e-3);
  // The spline's side, three flat sides, the start and the end.
  CHECK(whole->face_count() == 6);
  CHECK(split->face_count() == whole->face_count());
  const std::vector<int> sides = curved_faces(*split);
  CHECK(sides.size() == 1);
  if (sides.size() != 1) {
    std::fprintf(stderr, "  %d faces along the spline\n", static_cast<int>(sides.size()));
    return;
  }
  const TopoDS_Face& side = split->face(sides.front());
  CHECK(BRepAdaptor_Surface(side, false).GetType() == GeomAbs_SurfaceOfExtrusion);
  // (The shape the whole curve's extrusion has.)
  const double off = off_the_whole_curve(side, curve);
  CHECK(off < 1.0e-6);
  if (off >= 1.0e-6) {
    std::fprintf(stderr, "  the whole curve's points up to %g mm off the side\n", off);
  }
  // (Up its two ends only: no edge where the pieces met.)
  CHECK(upright_edges(side) == 2);
  for (const char* key : {"c1[c4,c5]", "c1[c5,c2]"}) {
    const std::vector<int> found = split->find_faces(face_name("F2", "side", key));
    CHECK(found == sides);
    if (found != sides) {
      std::fprintf(stderr, "  %s finds %d faces\n", key, static_cast<int>(found.size()));
    }
  }
}

void test_pieces_of_one_spline_are_one_side_face() { check_one_side_face(top_curve()); }

// Split at a knot where the curve's curvature jumps: still one face.
void test_pieces_at_a_knot_of_lower_continuity_are_one_side_face() {
  check_one_side_face(top_curve_with_a_knot());
}

// The same pieces as two curves of the sketch (the right one c6), meeting
// with their tangents the same way and their curvature apart (as a glyph's
// outline curves do): two faces.
void test_two_curves_meeting_smoothly_stay_apart() {
  const ShapePtr split = prism(two_regions(top_curve_with_a_knot(), top_curve_with_a_knot(), "c6"));
  CHECK(split != nullptr);
  if (!split) {
    return;
  }
  CHECK(BRepCheck_Analyzer(split->occt()).IsValid());
  CHECK(curved_faces(*split).size() == 2);
}

// The right piece another spline from the same point at the same parameter
// (its second pole moved up): two surfaces, which stay two faces.
void test_pieces_of_two_splines_stay_apart() {
  const occ::handle<Geom2d_BSplineCurve> curve = top_curve();
  const occ::handle<Geom2d_BSplineCurve> other = Geom2dConvert::SplitBSplineCurve(curve, kSplit, 1.0, 1.0e-12);
  other->SetPole(2, other->Pole(2).Translated(gp_Vec2d(0.0, 3.0)));
  const ShapePtr split = prism(two_regions(curve, other));
  CHECK(split != nullptr);
  if (!split) {
    return;
  }
  CHECK(BRepCheck_Analyzer(split->occt()).IsValid());
  CHECK(curved_faces(*split).size() == 2);
}

} // namespace

MITCAD_BUNDLED_TEST(spline_side_join) {
  test::guarded("test_pieces_of_one_spline_are_one_side_face", test_pieces_of_one_spline_are_one_side_face);
  test::guarded("test_pieces_of_two_splines_stay_apart", test_pieces_of_two_splines_stay_apart);
  test::guarded("test_pieces_at_a_knot_of_lower_continuity_are_one_side_face",
                test_pieces_at_a_knot_of_lower_continuity_are_one_side_face);
  test::guarded("test_two_curves_meeting_smoothly_stay_apart", test_two_curves_meeting_smoothly_stay_apart);
  return test::failures == 0 ? 0 : 1;
}
