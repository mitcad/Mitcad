// SPDX-License-Identifier: MIT
// Draft from the silhouette of a freeform body (mitcad#7198, the use GitHub
// mitcad/Mitcad#1955 reports: the parting line of a molded part): the
// silhouette along the pull, the side split at it, and the piece above it
// drafted 5 degrees from the edge between the pieces.
//
// The bodies are 20 high, their side one B-spline face whose level sections
// are ellipses, the half axes parabolas over the height, so that the side
// bulges by different amounts round the body and the silhouette is neither a
// circle nor in one plane. At the silhouette the side runs along the pull:
// the drafted surface starts inside it, comes out again a few millimetres
// further up and ends outside it. The volumes are integrated apart from the
// kernel (the side, and the rulings from the silhouette up to the top).
//
// The bulging side's ring is 0.05 mm thick at most, and OCCT's booleans took
// the whole body for the part inside it: the drafted body is bounded by the
// division's faces there (replace_by_slab's `bounded`).
//
// Then the measurement of a thin cell by itself (mitcad#7003): the ring of
// 1.757 mm3 and 0.02 mm between a barrel's side and the ruled surface drafted
// from its widest circle, which the quick integration found to be nothing.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BOPAlgo_ArgumentAnalyzer.hxx>
#include <BOPAlgo_CheckResult.hxx>
#include <BOPAlgo_CheckStatus.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRepLib.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Convert_ParameterisationType.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/face_outline.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/geometry_check.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/revolve.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/split.hpp"
#include "mitcad/geometry/surface_edits.hpp"
#include "mitcad/geometry/tool.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

const double kAngle = 5.0 * kPi / 180.0;
const std::string kSide = "F1:side0";

// A body of elliptic sections, and what the test expects of it.
struct Oval {
  const char* what;
  std::array<double, 3> a; // the half axis along x at z = 0, 10 and 20
  std::array<double, 3> b; // the same along y
  double volume;
  double drafted;
  double lowest;  // the silhouette's heights
  double highest;
};

// The body: the side's poles are a unit circle's, scaled by the parabolas'
// poles.
ShapePtr body_of(const Oval& oval) {
  const occ::handle<Geom_Circle> unit =
      new Geom_Circle(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), 1.0);
  const occ::handle<Geom_BSplineCurve> round = GeomConvert::CurveToBSplineCurve(unit, Convert_RationalC1);
  if (round->IsPeriodic()) {
    round->SetNotPeriodic();
  }
  const auto poles_of = [](const std::array<double, 3>& f) {
    return std::array<double, 3>{f[0], 2.0 * f[1] - (f[0] + f[2]) / 2.0, f[2]};
  };
  const std::array<double, 3> a = poles_of(oval.a);
  const std::array<double, 3> b = poles_of(oval.b);
  NCollection_Array2<gp_Pnt> poles(1, round->NbPoles(), 1, 3);
  NCollection_Array2<double> weights(1, round->NbPoles(), 1, 3);
  for (int i = 1; i <= round->NbPoles(); ++i) {
    const gp_Pnt pole = round->Pole(i);
    for (int j = 1; j <= 3; ++j) {
      const std::size_t row = static_cast<std::size_t>(j - 1);
      poles.SetValue(i, j, gp_Pnt(a[row] * pole.X(), b[row] * pole.Y(), 10.0 * (j - 1)));
      weights.SetValue(i, j, round->Weight(i));
    }
  }
  NCollection_Array1<double> u_knots(1, round->NbKnots());
  NCollection_Array1<int> u_mults(1, round->NbKnots());
  for (int k = 1; k <= round->NbKnots(); ++k) {
    u_knots.SetValue(k, round->Knot(k));
    u_mults.SetValue(k, round->Multiplicity(k));
  }
  NCollection_Array1<double> v_knots(1, 2);
  NCollection_Array1<int> v_mults(1, 2);
  v_knots.SetValue(1, 0.0);
  v_knots.SetValue(2, 1.0);
  v_mults.SetValue(1, 3);
  v_mults.SetValue(2, 3);
  const occ::handle<Geom_Surface> surface(
      new Geom_BSplineSurface(poles, weights, u_knots, v_knots, u_mults, v_mults, round->Degree(), 2));
  const TopoDS_Face side = BRepBuilderAPI_MakeFace(surface, 1.0e-7).Face();

  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  builder.Add(shell, side);
  std::vector<Shape::NamedFace> named;
  named.push_back({side, NameList{kSide}});
  for (TopExp_Explorer e(side, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(e.Current().Oriented(TopAbs_FORWARD));
    if (BRep_Tool::IsClosed(edge, side)) {
      continue; // the seam
    }
    const BRepAdaptor_Curve curve(edge);
    const bool top = curve.Value(curve.FirstParameter()).Z() > 10.0;
    TopoDS_Face cap = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
    if (!top) {
      cap.Reverse();
    }
    builder.Add(shell, cap);
    named.push_back({cap, NameList{std::string(top ? "F1:top" : "F1:bottom")}});
  }
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  CHECK(BRepLib::OrientClosedSolid(solid));
  CHECK(named.size() == 3);
  return std::make_shared<Shape>(solid, named);
}

double middle_z(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass().Z();
}

int solids_in(const Shape& body) {
  int count = 0;
  for (TopExp_Explorer s(body.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++count;
  }
  return count;
}

// Points all along the edges a name finds.
std::vector<gp_Pnt> along(const Shape& body, const std::string& edge, int places = 32) {
  std::vector<gp_Pnt> points;
  for (const int e : body.find_edges(edge)) {
    const BRepAdaptor_Curve curve(body.edge(e));
    for (int k = 0; k < places; ++k) {
      const double share = (k + 0.5) / places;
      points.push_back(curve.Value(curve.FirstParameter() + share * (curve.LastParameter() - curve.FirstParameter())));
    }
  }
  return points;
}

// How far the points are from the one face a name finds, and how far the
// height of its normal out of the material is from `z` there: the largest of
// each (1 and 1 where it finds none or several).
std::pair<double, double> off_at(const Shape& body, const std::string& name, const std::vector<gp_Pnt>& points,
                                 double z) {
  const std::vector<int> found = body.find_faces(name);
  if (found.size() != 1 || points.empty()) {
    return {1.0, 1.0};
  }
  const TopoDS_Face& face = body.face(found.front());
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  const BRepAdaptor_Surface adaptor(face);
  std::pair<double, double> worst{0.0, 0.0};
  for (const gp_Pnt& p : points) {
    GeomAPI_ProjectPointOnSurf projection(p, surface);
    if (projection.NbPoints() == 0) {
      return {1.0, 1.0};
    }
    double u = 0.0;
    double v = 0.0;
    projection.LowerDistanceParameters(u, v);
    BRepLProp_SLProps props(adaptor, u, v, 1, 1.0e-9);
    if (!props.IsNormalDefined()) {
      return {1.0, 1.0};
    }
    gp_Dir normal = props.Normal();
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    worst.first = std::max(worst.first, projection.LowerDistance());
    worst.second = std::max(worst.second, std::abs(normal.Z() - z));
  }
  return worst;
}

// Check Geometry of the body: valid and nothing found, prints what is.
void check_clean(const char* what, const Shape& body) {
  const GeometryCheck check = check_geometry(body);
  CHECK(check.solid);
  CHECK(check.valid);
  CHECK(!check.intersections_failed);
  CHECK(check.findings.empty());
  for (const CheckFinding& finding : check.findings) {
    std::printf("%s: Check Geometry finds %s %s, %.6g mm, at %.4f %.4f %.4f\n", what, check_kind_word(finding.kind),
                finding.detail.c_str(), finding.value, finding.at.X(), finding.at.Y(), finding.at.Z());
  }
}

// The draft of the spec with the region's trace.
struct Drafted {
  ShapePtr body;
  std::string refused;
  std::vector<std::string> trace;
};

Drafted drafted_with_trace(const Shape& body, const DraftSpec& spec) {
  Drafted made;
  const detail::ShellTraceCapture capture;
  try {
    made.body = draft("F3", body, spec);
  } catch (const std::exception& error) {
    made.refused = error.what();
  }
  made.trace = capture.lines();
  return made;
}

void print_trace(const char* what, const Drafted& made) {
  if (!made.body) {
    std::printf("%s: refused: %s\n", what, made.refused.c_str());
  }
  for (const std::string& line : made.trace) {
    std::printf("%s trace: %s\n", what, line.c_str());
  }
}

void check_drafted_from_its_silhouette(const Oval& oval) {
  const ShapePtr body = body_of(oval);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*body), oval.volume, 1.0e-6);

  // Split Face at the silhouette: two pieces that meet in it.
  std::vector<Path> chains;
  for (const ModelCurve& curve : isoclines(*body, {kSide}, gp_Dir(0.0, 0.0, 1.0), 0.0)) {
    chains.push_back(Path{PathCurve{"curve" + std::to_string(chains.size() + 1), curve}});
  }
  CHECK(!chains.empty());
  const ShapePtr split = split_faces_along_curves(*body, {kSide}, chains, false);
  CHECK(BRepCheck_Analyzer(split->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*split), oval.volume, 1.0e-6);
  const std::vector<int> first = split->find_faces(kSide + "#0");
  const std::vector<int> second = split->find_faces(kSide + "#1");
  CHECK(split->find_faces(kSide).size() == 2);
  CHECK(first.size() == 1 && second.size() == 1);
  if (first.size() != 1 || second.size() != 1) {
    return;
  }
  const bool first_above = middle_z(split->face(first.front())) > middle_z(split->face(second.front()));
  const std::string upper = kSide + (first_above ? "#0" : "#1");
  const std::string lower = kSide + (first_above ? "#1" : "#0");
  const std::string line = make_edge_name(kSide + "#0", kSide + "#1");
  const std::vector<gp_Pnt> points = along(*split, line);
  CHECK(points.size() >= 32);
  // (At the ends of a flat oval's long axis the line dips within a few
  // degrees of turn, between two of the points above.)
  double lowest = 20.0;
  double highest = 0.0;
  for (const gp_Pnt& p : along(*split, line, 2000)) {
    lowest = std::min(lowest, p.Z());
    highest = std::max(highest, p.Z());
  }
  std::printf("%s: %zu curve(s), the parting line from z %.4f to %.4f\n", oval.what, chains.size(), lowest, highest);
  CHECK(std::abs(lowest - oval.lowest) < 0.05);
  CHECK(std::abs(highest - oval.highest) < 0.05);
  // Both pieces run along the pull there.
  for (const std::string& piece : {upper, lower}) {
    const auto [distance, lean] = off_at(*split, piece, points, 0.0);
    CHECK(distance < 1.0e-6);
    CHECK(lean < 1.0e-5);
  }

  // Draft with Parting Line on the edges between the pieces.
  DraftSpec spec;
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)));
  spec.angle = kAngle;
  spec.parting_edges = {line};
  const int failures_before = failures;
  const Drafted made = drafted_with_trace(*split, spec);
  CHECK(made.body != nullptr);
  if (made.body) {
    const Shape& drafted = *made.body;
    CHECK(BRepCheck_Analyzer(drafted.occt()).IsValid());
    CHECK(solids_in(drafted) == 1);
    std::printf("%s: drafted from %.6f to %.6f mm3, expected %.6f\n", oval.what, oval.volume, volume(drafted),
                oval.drafted);
    CHECK_NEAR_TOL(volume(drafted), oval.drafted, 5.0e-5);
    // No strip of the old side beside the line or past where the drafted
    // surface comes out of it: the four faces, each once.
    CHECK(drafted.face_count() == 4);
    for (const std::string& name : {upper, lower, std::string("F1:top"), std::string("F1:bottom")}) {
      CHECK(drafted.find_faces(name).size() == 1);
    }
    CHECK(!drafted.find_edges(line).empty());
    // The asked draft all along the line, which stays where it was; the
    // piece below it as it was.
    const auto [above, lean] = off_at(drafted, upper, points, std::sin(kAngle));
    const auto [below, still] = off_at(drafted, lower, points, 0.0);
    std::printf("%s: at %zu points of the line the drafted face is %.3g mm off, its normal %.3g\n", oval.what,
                points.size(), above, lean);
    CHECK(above < 1.0e-6);
    CHECK(lean < 1.0e-3);
    CHECK(below < 1.0e-6);
    CHECK(still < 1.0e-5);
    check_clean(oval.what, drafted);
  }
  if (failures != failures_before) {
    print_trace(oval.what, made);
  }
  std::fflush(stdout);
}

// The silhouette rises from z 8.75 at the ends of the long axis to 12.5 at
// those of the short one; the drafted surface comes out of the side between
// z 11 and 16.9.
void test_a_side_bulging_by_different_amounts() {
  check_drafted_from_its_silhouette(
      {"bulging side", {17.0, 20.0, 15.0}, {10.0, 13.0, 12.0}, 14489.0146, 14970.6637, 8.75, 12.5});
}

// Round the ends of a flat oval, of radius 2.7 at the silhouette, the
// rulings meet 31 mm above it, nearer than the drafted surface used to reach
// (78 mm): it folded back through itself there, though the body ends 9 mm
// above the line.
void test_a_flat_oval_whose_rulings_meet() {
  check_drafted_from_its_silhouette(
      {"flat oval", {22.0, 24.0, 22.5}, {6.0, 8.0, 7.0}, 11052.1170, 11037.9154, 10.7143, 11.6667});
}

// The barrel of geometry.draft_parting_line (12 high about y, an arc of
// radius 6.5 about (8.5, 6) bulging to x = 15, split at y = 6), the pull a
// millionth of a radian off its axis: too far for the exact cone, so that
// the drafted surface is the ruled one, and nothing else changes. The ring
// it takes off beside the line is measured precisely, and is removed.
void test_a_thin_ring_is_measured() {
  const auto straight = [](const char* name, double x0, double y0, double x1, double y1) {
    Segment segment;
    segment.name = name;
    segment.kind = SegmentKind::Line;
    segment.start = gp_Pnt2d(x0, y0);
    segment.end = gp_Pnt2d(x1, y1);
    return segment;
  };
  const double bottom = std::atan2(-6.0, 2.5);
  Segment bulge;
  bulge.name = "c2[c1,c3]";
  bulge.kind = SegmentKind::Arc;
  bulge.center = gp_Pnt2d(8.5, 6.0);
  bulge.radius = 6.5;
  bulge.start_angle = bottom;
  bulge.end_angle = -bottom;
  Region region;
  region.name = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
  region.loops.push_back(
      Loop{{straight("c1[c4,c2]", 0.0, 0.0, 11.0, 0.0), bulge, straight("c3[c2,c4]", 11.0, 12.0, 0.0, 12.0),
            straight("c4[c3,c1]", 0.0, 12.0, 0.0, 0.0)}});
  RevolveSpec turned;
  turned.feature = "F1";
  turned.regions = {region};
  turned.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0));
  turned.angle1 = 2.0 * kPi;
  const std::string side = "F1:side(c2[c1,c3])";
  const ShapePtr body = split_faces("F2", *revolve(turned), {side},
                                    Tool::of_plane(gp_Pln(gp_Pnt(0.0, 6.0, 0.0), gp_Dir(0.0, 1.0, 0.0))));
  DraftSpec spec;
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0e-6, 1.0, 0.0)));
  spec.angle = kAngle;
  spec.parting_edges = {make_edge_name(side + "#0", side + "#1")};
  const int failures_before = failures;
  const Drafted made = drafted_with_trace(*body, spec);
  // "region: a cell of volume <quick> by the quick integration has <precise>"
  const std::string told = " by the quick integration has ";
  // for the ring; should the cell further up, which is added, be measured so
  // too, the ring is the smaller one.
  double measured = 0.0;
  for (const std::string& line : made.trace) {
    const std::size_t at = line.find(told);
    if (at != std::string::npos) {
      std::printf("thin ring: %s\n", line.c_str());
      const double has = std::stod(line.substr(at + told.size()));
      measured = measured > 0.0 ? std::min(measured, has) : has;
    }
  }
  CHECK_NEAR_TOL(measured, 1.756878, 0.05);
  CHECK(made.body != nullptr);
  if (made.body) {
    CHECK(BRepCheck_Analyzer(made.body->occt()).IsValid());
    CHECK(solids_in(*made.body) == 1);
    int cones = 0;
    for (int f = 0; f < made.body->face_count(); ++f) {
      cones += BRepAdaptor_Surface(made.body->face(f)).GetType() == GeomAbs_Cone ? 1 : 0;
    }
    CHECK(cones == 0);
    // The cone's body (7753.890803 mm3), the ruled surface a little outside
    // the cone between its poles.
    std::printf("thin ring: drafted to %.6f mm3\n", volume(*made.body));
    CHECK_NEAR_TOL(volume(*made.body), 7753.890803, 1.0e-4);
  }
  if (failures != failures_before) {
    print_trace("thin ring", made);
  }
  std::fflush(stdout);
}

// Check Geometry leaves out a crossing of a face with itself only where it is
// none: a band whose section is a loop crosses itself along a line, and is
// found wherever OCCT's check finds it.
void test_a_band_through_itself_is_found() {
  const double loop[4][2] = {{0.0, 0.0}, {40.0, 30.0}, {-20.0, 30.0}, {20.0, 0.0}};
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 2);
  for (int i = 1; i <= 4; ++i) {
    for (int j = 1; j <= 2; ++j) {
      poles.SetValue(i, j, gp_Pnt(loop[i - 1][0], loop[i - 1][1], 10.0 * (j - 1)));
    }
  }
  NCollection_Array1<double> knots(1, 2);
  NCollection_Array1<int> across(1, 2);
  NCollection_Array1<int> up(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, 1.0);
  across.SetValue(1, 4);
  across.SetValue(2, 4);
  up.SetValue(1, 2);
  up.SetValue(2, 2);
  const occ::handle<Geom_Surface> surface(new Geom_BSplineSurface(poles, knots, knots, across, up, 3, 1));
  const TopoDS_Face band = BRepBuilderAPI_MakeFace(surface, 1.0e-7).Face();
  BOPAlgo_ArgumentAnalyzer analyzer;
  analyzer.SetShape1(band);
  analyzer.ArgumentTypeMode() = false;
  analyzer.SelfInterMode() = true;
  analyzer.SmallEdgeMode() = false;
  analyzer.Perform();
  int alone = 0;
  for (const BOPAlgo_CheckResult& result : analyzer.GetCheckResult()) {
    alone += result.GetCheckStatus() == BOPAlgo_SelfIntersect && result.GetFaultyShapes1().Size() == 1 ? 1 : 0;
  }
  const GeometryCheck check = check_geometry(Shape(band, std::vector<Shape::NamedFace>{{band, NameList{"F1:band"}}}));
  int found = 0;
  for (const CheckFinding& finding : check.findings) {
    found += finding.kind == CheckKind::IntersectingFaces && finding.faces.size() == 1 && finding.edges.empty() ? 1 : 0;
  }
  std::printf("a band through itself: found by the kernel's check %d time(s), by Check Geometry %d\n", alone, found);
  CHECK((alone > 0) == (found > 0));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_freeform_silhouette) {
  test::guarded("a side bulging by different amounts", test::test_a_side_bulging_by_different_amounts);
  test::guarded("a flat oval whose rulings meet", test::test_a_flat_oval_whose_rulings_meet);
  test::guarded("a thin ring is measured", test::test_a_thin_ring_is_measured);
  test::guarded("a band through itself is found", test::test_a_band_through_itself_is_found);
  if (test::failures == 0) {
    std::puts("test_draft_freeform_silhouette: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
