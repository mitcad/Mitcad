// SPDX-License-Identifier: MIT
// Rebuild Surface (mitcad#6976, GitHub mitcad/Mitcad#1957): B-spline faces
// fitted again with fewer control points within a tolerance.
// - The reported face: a G2 blend between two sheets, each extruded from a
//   spline through three points, about 80 x 6 control points. Within
//   0.02 mm it needs a small part of them for G0, G1 and G2; the deviation
//   told is what the two faces measure between the control points too; sewn
//   to the two sheets it meets both with the continuity asked for.
// - The three sewn into one body first: only the blend is rebuilt, the body
//   stays in one piece.
// - A closed blend between two tubes stays closed, its seam as smooth.
// - A face with knots it does not need goes back to the net it came from.
// - A chosen degree and spans give just that net.
// - Stay as they are: a plane, a face of 2 x 2 control points. Refused in
//   words: a face that needs all its control points, a trimmed face, a
//   chosen net past the tolerance or off the edges, a solid.
// Every operation leaves its inputs as they are (the input check is on).
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/edge_continuity.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/rebuild_surface.hpp"
#include "mitcad/geometry/surface_fills.hpp"
#include "mitcad/geometry/surfaces.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kTolerance = 0.02;

g::ShapePtr sheet(const TopoDS_Face& face, const std::string& name) {
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  builder.Add(shell, face);
  return std::make_shared<g::Shape>(shell, std::vector<g::Shape::NamedFace>{{face, {name}}});
}

// The sheet extruded by `up` along z from the spline through three points:
// OCCT's interpolation, one parabola. A sketch's spline is a natural cubic
// with a knot at the middle point, where its bend changes abruptly; the blend
// between two of those needs more spans (cli.rebuild_surface has it).
g::ShapePtr extruded(const std::array<gp_Pnt, 3>& through, double up, const std::string& name) {
  auto points = new NCollection_HArray1<gp_Pnt>(1, 3);
  for (int i = 0; i < 3; ++i) {
    points->SetValue(i + 1, through[static_cast<std::size_t>(i)]);
  }
  GeomAPI_Interpolate spline(points, false, 1.0e-7);
  spline.Perform();
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(spline.Curve()).Edge();
  return sheet(TopoDS::Face(BRepPrimAPI_MakePrism(edge, gp_Vec(0, 0, up)).Shape()), name);
}

// The reported model's two sheets: z from 0 to 20, and from 40 to 60.
const std::array<gp_Pnt, 3> kLow{gp_Pnt(0, 0, 0), gp_Pnt(35, 9, 0), gp_Pnt(72, 0, 0)};
const std::array<gp_Pnt, 3> kHigh{gp_Pnt(0, 14, 40), gp_Pnt(37, 26, 40), gp_Pnt(72, 12, 40)};

g::ShapePtr low_sheet() { return extruded(kLow, 20.0, "F2:low"); }
g::ShapePtr high_sheet() { return extruded(kHigh, 20.0, "F4:high"); }

g::ShapePtr blend_between(const g::ShapePtr& low, const g::ShapePtr& high) {
  g::BlendEnd from;
  from.chain.body = low.get();
  from.chain.openings = {{0, {}, {gp_Pnt(35, 9, 20)}}};
  from.continuity = g::Continuity::G2;
  g::BlendEnd to;
  to.chain.body = high.get();
  to.chain.openings = {{0, {}, {gp_Pnt(37, 26, 40)}}};
  to.continuity = g::Continuity::G2;
  return g::blend_surface("F5", from, to);
}

g::SurfaceRebuild within(double tolerance, g::Continuity continuity) {
  g::SurfaceRebuild rebuild;
  rebuild.tolerance = tolerance;
  rebuild.continuity = continuity;
  return rebuild;
}

g::SurfaceRebuild chosen(double tolerance, int degree, int spans_u, int spans_v) {
  g::SurfaceRebuild rebuild = within(tolerance, g::Continuity::G1);
  rebuild.degree = degree;
  rebuild.spans_u = spans_u;
  rebuild.spans_v = spans_v;
  return rebuild;
}

occ::handle<Geom_BSplineSurface> net_of(const g::Shape& body, int face) {
  return occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(body.face(face)));
}

// The farthest of points all over the one face from the other's surface,
// at places that are neither's knots (nor on its edges, whose points may
// have no foot on the other: they are measured with their neighbours).
double farthest(const g::Shape& a, int face_a, const g::Shape& b, int face_b) {
  const BRepAdaptor_Surface from(a.face(face_a));
  const occ::handle<Geom_Surface> to = BRep_Tool::Surface(b.face(face_b));
  double worst = 0.0;
  for (int i = 1; i < 37; ++i) {
    for (int j = 1; j < 11; ++j) {
      const gp_Pnt p =
          from.Value(from.FirstUParameter() + (from.LastUParameter() - from.FirstUParameter()) * i / 37.0,
                     from.FirstVParameter() + (from.LastVParameter() - from.FirstVParameter()) * j / 11.0);
      const GeomAPI_ProjectPointOnSurf foot(p, to);
      CHECK(foot.NbPoints() > 0);
      if (foot.NbPoints() > 0) {
        worst = std::max(worst, foot.LowerDistance());
      }
    }
  }
  return worst;
}

// The edges two faces share, each reaching at least `least`.
int shared_edges(const g::Shape& body, g::ContinuityClass least) {
  int shared = 0;
  for (const g::EdgeContinuity& edge : g::edge_continuity(body, {}, 64, {})) {
    if (edge.sides != g::EdgeSides::Shared) {
      continue;
    }
    ++shared;
    const bool reached = edge.reached != g::ContinuityClass::Unmeasured && edge.reached >= least;
    CHECK(reached);
    if (!reached) {
      std::printf("  gap %g mm, angle %g rad, curvature share %g\n", edge.gap, edge.angle, edge.curvature_share);
    }
  }
  return shared;
}

void print(const char* what, const g::RebuiltFace& face) {
  std::printf("%s: %d x %d control points before, %d x %d after, deviation %.6f mm\n", what, face.before_u,
              face.before_v, face.after_u, face.after_v, face.deviation);
}

// The faces of `shape` named `name`. faces_named of check.hpp is defined in
// test_main.cpp, which test_geometry_surfaces does not build.
int faces_called(const g::Shape& shape, const std::string& name) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const g::NameList names = shape.face_names(i);
    count += std::find(names.begin(), names.end(), name) != names.end() ? 1 : 0;
  }
  return count;
}

void test_reported_blend() {
  const g::ShapePtr low = low_sheet();
  const g::ShapePtr high = high_sheet();
  const g::ShapePtr blend = blend_between(low, high);
  const int before = net_of(*blend, 0)->NbUPoles() * net_of(*blend, 0)->NbVPoles();
  CHECK(net_of(*blend, 0)->NbUPoles() > 70);
  CHECK(net_of(*blend, 0)->NbVPoles() == 6);
  const std::array<std::pair<g::Continuity, g::ContinuityClass>, 3> asked{
      {{g::Continuity::G0, g::ContinuityClass::G0},
       {g::Continuity::G1, g::ContinuityClass::G1},
       {g::Continuity::G2, g::ContinuityClass::G2}}};
  for (const auto& [continuity, reached] : asked) {
    const g::RebuiltSurface rebuilt = g::rebuild_surface(*blend, {}, within(kTolerance, continuity));
    CHECK(rebuilt.faces.size() == 1);
    const g::RebuiltFace& face = rebuilt.faces.at(0);
    print("blend", face);
    CHECK(face.outcome == g::RebuildOutcome::Rebuilt);
    CHECK(face.face == "F5:blend");
    CHECK(faces_called(*rebuilt.body, "F5:blend") == 1);
    CHECK(BRepCheck_Analyzer(rebuilt.body->occt()).IsValid());
    // The counts told are the face's, and far fewer.
    CHECK(face.before_u * face.before_v == before);
    CHECK(net_of(*rebuilt.body, 0)->NbUPoles() == face.after_u);
    CHECK(net_of(*rebuilt.body, 0)->NbVPoles() == face.after_v);
    CHECK(face.after_u * face.after_v * 3 <= before);
    // The deviation told is within the tolerance and what the faces measure.
    CHECK(face.deviation <= kTolerance);
    CHECK(farthest(*rebuilt.body, 0, *blend, 0) <= face.deviation + 1.0e-5);
    CHECK(farthest(*blend, 0, *rebuilt.body, 0) <= face.deviation + 1.0e-5);
    // It meets both sheets as asked.
    const g::ShapePtr sewn = g::stitch({low.get(), rebuilt.body.get(), high.get()}, 0.01);
    CHECK(shared_edges(*sewn, reached) == 2);
  }
  // A larger tolerance never needs more.
  const g::RebuiltFace fine = g::rebuild_surface(*blend, {}, within(0.002, g::Continuity::G1)).faces.at(0);
  const g::RebuiltFace coarse = g::rebuild_surface(*blend, {}, within(0.2, g::Continuity::G1)).faces.at(0);
  print("blend at 0.002 mm", fine);
  print("blend at 0.2 mm", coarse);
  CHECK(fine.deviation <= 0.002);
  CHECK(coarse.after_u * coarse.after_v <= fine.after_u * fine.after_v);
}

void test_blend_in_a_sewn_body() {
  const g::ShapePtr low = low_sheet();
  const g::ShapePtr high = high_sheet();
  const g::ShapePtr blend = blend_between(low, high);
  const g::ShapePtr body = g::stitch({low.get(), blend.get(), high.get()}, 0.01);
  CHECK(body->face_count() == 3);
  const g::RebuiltSurface rebuilt = g::rebuild_surface(*body, {}, within(kTolerance, g::Continuity::G2));
  CHECK(rebuilt.faces.size() == 3);
  int others = 0;
  for (const g::RebuiltFace& face : rebuilt.faces) {
    if (face.face == "F5:blend") {
      print("blend in a sewn body", face);
      CHECK(face.outcome == g::RebuildOutcome::Rebuilt);
      CHECK(face.after_u * face.after_v * 3 <= face.before_u * face.before_v);
    } else {
      ++others;
      CHECK(face.outcome == g::RebuildOutcome::OtherSurface);
    }
  }
  CHECK(others == 2);
  CHECK(rebuilt.body->face_count() == 3);
  CHECK(faces_called(*rebuilt.body, "F2:low") == 1);
  CHECK(faces_called(*rebuilt.body, "F4:high") == 1);
  CHECK(shared_edges(*rebuilt.body, g::ContinuityClass::G2) == 2);
  CHECK(g::open_boundaries(*rebuilt.body).size() == 1);
  // A face not named stays, whatever could be done for it.
  const g::RebuiltSurface other = g::rebuild_surface(*body, {"F2:low"}, within(kTolerance, g::Continuity::G2));
  CHECK(other.faces.size() == 1);
  CHECK(other.faces.at(0).outcome == g::RebuildOutcome::OtherSurface);
  CHECK(other.body->face_count() == 3);
}

g::ShapePtr tube(double radius, double z, const std::string& name) {
  const TopoDS_Shape solid =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1)), radius, 10.0).Shape();
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    if (BRepAdaptor_Surface(face).GetType() == GeomAbs_Cylinder) {
      return sheet(face, name);
    }
  }
  return nullptr;
}

// The open boundary of a tube at height z.
int rim(const g::Shape& body, double z) {
  const std::vector<g::OpenBoundary> found = g::open_boundaries(body);
  for (std::size_t i = 0; i < found.size(); ++i) {
    if (std::abs(found[i].points.front().Z() - z) < 1.0e-6) {
      return static_cast<int>(i);
    }
  }
  return -1;
}

void test_closed_blend() {
  const g::ShapePtr low = tube(10.0, 0.0, "F2:side");
  const g::ShapePtr high = tube(15.0, 30.0, "F4:side");
  g::BlendEnd from;
  from.chain.body = low.get();
  from.chain.openings = {{rim(*low, 10.0), {}, {}}};
  g::BlendEnd to;
  to.chain.body = high.get();
  to.chain.openings = {{rim(*high, 30.0), {}, {}}};
  const g::ShapePtr blend = g::blend_surface("F5", from, to);
  CHECK(g::open_boundaries(*blend).size() == 2);
  const g::RebuiltSurface rebuilt = g::rebuild_surface(*blend, {}, within(kTolerance, g::Continuity::G1));
  const g::RebuiltFace& face = rebuilt.faces.at(0);
  print("closed blend", face);
  CHECK(face.outcome == g::RebuildOutcome::Rebuilt);
  CHECK(face.after_u * face.after_v * 2 <= face.before_u * face.before_v);
  CHECK(face.deviation <= kTolerance);
  // Still closed: two rims, and one seam as smooth as it was.
  CHECK(g::open_boundaries(*rebuilt.body).size() == 2);
  int seams = 0;
  for (const g::EdgeContinuity& edge : g::edge_continuity(*rebuilt.body, {}, 32, {})) {
    if (edge.sides == g::EdgeSides::Seam) {
      ++seams;
      CHECK(edge.reached == g::ContinuityClass::G2);
    }
  }
  CHECK(seams == 1);
}

// A B-spline face of `count` x `count` control points 10 mm apart, the
// heights given; clamped, its inner knots at equal steps.
occ::handle<Geom_BSplineSurface> net(int count, int degree, double (*height)(int, int)) {
  NCollection_Array2<gp_Pnt> poles(1, count, 1, count);
  for (int i = 1; i <= count; ++i) {
    for (int j = 1; j <= count; ++j) {
      poles(i, j) = gp_Pnt(10.0 * i, 10.0 * j, height(i, j));
    }
  }
  const int spans = count - degree;
  NCollection_Array1<double> knots(1, spans + 1);
  NCollection_Array1<int> mults(1, spans + 1);
  for (int k = 0; k <= spans; ++k) {
    knots(k + 1) = static_cast<double>(k) / spans;
    mults(k + 1) = k == 0 || k == spans ? degree + 1 : 1;
  }
  return new Geom_BSplineSurface(poles, knots, knots, mults, mults, degree, degree);
}

TopoDS_Face face_on(const occ::handle<Geom_BSplineSurface>& surface) {
  const occ::handle<Geom_Surface> any(surface);
  return BRepBuilderAPI_MakeFace(any, 1.0e-7).Face();
}

void test_needless_knots() {
  const occ::handle<Geom_BSplineSurface> dense =
      net(4, 3, [](int i, int j) { return i == 2 && j == 3 ? 12.0 : i == 3 && j == 2 ? -7.0 : 1.0 * i; });
  for (int k = 1; k <= 20; ++k) {
    dense->InsertUKnot(k / 21.0, 1, 1.0e-9);
    dense->InsertVKnot(k / 21.0, 1, 1.0e-9);
  }
  const g::ShapePtr body = sheet(face_on(dense), "F1:dense");
  for (const g::Continuity continuity : {g::Continuity::G0, g::Continuity::G1, g::Continuity::G2}) {
    const g::RebuiltFace face = g::rebuild_surface(*body, {"F1:dense"}, within(1.0e-4, continuity)).faces.at(0);
    print("needless knots", face);
    CHECK(face.before_u == 24);
    CHECK(face.before_v == 24);
    CHECK(face.after_u == 4);
    CHECK(face.after_v == 4);
    CHECK(face.deviation < 1.0e-6);
  }
}

void test_chosen_net() {
  const g::ShapePtr low = low_sheet();
  const g::ShapePtr high = high_sheet();
  const g::ShapePtr blend = blend_between(low, high);
  const g::RebuiltSurface rebuilt = g::rebuild_surface(*blend, {}, chosen(kTolerance, 5, 12, 1));
  const g::RebuiltFace& face = rebuilt.faces.at(0);
  print("degree 5, 12 x 1 spans", face);
  CHECK(face.after_u == 17);
  CHECK(face.after_v == 6);
  CHECK(net_of(*rebuilt.body, 0)->UDegree() == 5);
  CHECK(net_of(*rebuilt.body, 0)->VDegree() == 5);
  CHECK(net_of(*rebuilt.body, 0)->NbUKnots() == 13);
  CHECK(net_of(*rebuilt.body, 0)->NbVKnots() == 2);
  CHECK(face.deviation <= kTolerance);
  // Too coarse a net: past the tolerance, and with room enough off the edges.
  CHECK(throws_with([&] { (void)g::rebuild_surface(*blend, {}, chosen(kTolerance, 2, 1, 1)); },
                    "does not stay within the tolerance"));
  CHECK(throws_with([&] { (void)g::rebuild_surface(*blend, {}, chosen(kTolerance, 2, 1, 1)); }, "F5:blend"));
  CHECK(throws_with([&] { (void)g::rebuild_surface(*blend, {}, chosen(50.0, 2, 1, 1)); },
                    "does not keep its edges as Edge Continuity asks"));
  CHECK(throws_with([&] { (void)g::rebuild_surface(*blend, {}, chosen(kTolerance, 1, 4, 4)); }, "degree"));
  CHECK(throws_with([&] { (void)g::rebuild_surface(*blend, {}, chosen(kTolerance, 3, 0, 4)); }, "spans"));
}

void test_what_stays() {
  // A plane has no control points; 2 x 2 is the fewest there can be.
  const g::ShapePtr plane = sheet(BRepBuilderAPI_MakeFace(gp_Pln(), 0.0, 30.0, 0.0, 20.0).Face(), "F1:plane");
  const g::RebuiltSurface flat = g::rebuild_surface(*plane, {}, within(kTolerance, g::Continuity::G1));
  CHECK(flat.faces.at(0).outcome == g::RebuildOutcome::OtherSurface);
  CHECK(flat.faces.at(0).before_u == 0);
  CHECK(flat.body->face_count() == 1);
  const g::ShapePtr twisted = sheet(face_on(net(2, 1, [](int i, int j) { return 3.0 * i * j; })), "F1:twisted");
  const g::RebuiltSurface kept = g::rebuild_surface(*twisted, {}, within(kTolerance, g::Continuity::G1));
  CHECK(kept.faces.at(0).outcome == g::RebuildOutcome::Fewest);
  CHECK(kept.faces.at(0).after_u == 2);
  CHECK(kept.faces.at(0).after_v == 2);
}

void test_refusals() {
  // Up and down at every control point: it needs them all.
  const occ::handle<Geom_BSplineSurface> wavy =
      net(8, 3, [](int i, int j) { return (i + j) % 2 == 0 ? 4.0 : -4.0; });
  const g::ShapePtr waves = sheet(face_on(wavy), "F1:waves");
  CHECK(throws_with([&] { (void)g::rebuild_surface(*waves, {}, within(0.001, g::Continuity::G1)); },
                    "no face with fewer control points stays within the tolerance"));
  CHECK(throws_with([&] { (void)g::rebuild_surface(*waves, {}, within(0.001, g::Continuity::G1)); },
                    "F1:waves (8 x 8 control points)"));

  // A round hole cut through the face.
  const TopoDS_Shape drill =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(45, 45, -50), gp_Dir(0, 0, 1)), 8.0, 100.0).Shape();
  BRepAlgoAPI_Cut cut(face_on(wavy), drill);
  TopExp_Explorer left(cut.Shape(), TopAbs_FACE);
  CHECK(left.More());
  const g::ShapePtr holed = sheet(TopoDS::Face(left.Current()), "F1:holed");
  CHECK(throws_with([&] { (void)g::rebuild_surface(*holed, {}, within(1.0, g::Continuity::G0)); },
                    "this face is trimmed"));
  CHECK(throws_with([&] { (void)g::rebuild_surface(*holed, {}, within(1.0, g::Continuity::G0)); }, "F1:holed"));

  const TopoDS_Shape block = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  const g::Shape solid(block, std::vector<g::Shape::NamedFace>{});
  CHECK(throws_with([&] { (void)g::rebuild_surface(solid, {}, within(kTolerance, g::Continuity::G1)); }, "solid"));
  CHECK(throws_with([&] { (void)g::rebuild_surface(*waves, {}, within(0.0, g::Continuity::G1)); }, "tolerance"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(rebuild_surface) {
  mitcad::geometry::enable_input_checks(true);
  test::guarded("reported blend", test::test_reported_blend);
  test::guarded("blend in a sewn body", test::test_blend_in_a_sewn_body);
  test::guarded("closed blend", test::test_closed_blend);
  test::guarded("needless knots", test::test_needless_knots);
  test::guarded("chosen net", test::test_chosen_net);
  test::guarded("what stays", test::test_what_stays);
  test::guarded("refusals", test::test_refusals);
  for (const std::string& change : mitcad::geometry::input_changes()) {
    std::fprintf(stderr, "an input changed: %s\n", change.c_str());
    ++test::failures;
  }
  if (test::failures == 0) {
    std::puts("test_rebuild_surface: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
