// SPDX-License-Identifier: MIT
// Port patch 5449: a piece of a rounding's walk on past its spine's end
// that lies wholly past the end is cut before its singular section
// (mitcad#5449, a follow-up of mitcad#5445).
//
// A floor at z = 45 rises to a top at z = 47 through a concave cylinder of
// radius 2 and a convex one of radius 1 (an S-profile, extruded along y); a
// rib 3 thick stands on the floor, its end faces on the concave slopes. The
// rib's foot along its wall at y = -4.5 (a line and the two arcs up the
// slopes, one tangent chain) is rounded with 1.5. Past each end of the
// chain the ball rolls on up the S-profile while its contact on the wall
// runs on past the wall's end; the walk on is made in pieces, and the
// second starts past the spine's end. Its contact on the slope reaches the
// top's edge in the edge's middle, so the run-on of port patch 1580 walks it
// on to the guide's end, into the singular section, where the guide's
// parameter all but stands still while the contacts move on. That piece was
// not cut there (ChFi3d_CutRunOnExtension measured the contacts' speed only
// at a point at or before the spine's end, and the piece has none), and the
// approximation of its surface cut it up to its limit: about 5800 questions
// for a user break and half a second before the piece at one end failed.
// With the patch it is cut where its contacts run eight times as fast as at
// its first point: about 150 questions. The build fails at the corners where
// the rib's ends stand on the slopes either way (the reported design's
// rounding failed there too; the fillet goes another way); its contour is
// computed. The questions are counted, not the time. With the rib's other
// end on the flat floor, only the end on the slope runs on (walked
// backwards): without the patch the failed approximation gave the walk on
// up there and the rounding came out as a solid that is not valid; with it
// the build fails at that corner, never with an invalid result.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Geom_Circle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

constexpr double kRadius = 1.5; // the rounding's
// Far more than the patched build asks (about 150), far fewer than the
// unpatched one (about 5800).
constexpr long long kMostQuestions = 1000;

// A progress indicator that never asks for a break and counts how often it
// was asked.
class CountQuestions final : public Message_ProgressIndicator {
public:
  bool UserBreak() override {
    ++m_asked;
    return false;
  }

  void Show(const Message_ProgressScope&, const bool) override {}

  long long asked() const { return m_asked; }

private:
  long long m_asked = 0;
};

TopoDS_Vertex vertex_at(double x, double z) { return BRepBuilderAPI_MakeVertex(gp_Pnt(x, -10.0, z)).Vertex(); }

// An arc in the plane y = -10 about (x, z) of radius r, its axis along +y and
// its parameter 0 along +x (so t runs from +x towards -z), from t0 to t1.
TopoDS_Edge arc(double x, double z, double r, double t0, double t1) {
  const gp_Circ circle(gp_Ax2(gp_Pnt(x, -10.0, z), gp_Dir(0.0, 1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), r);
  const occ::handle<Geom_TrimmedCurve> curve = new Geom_TrimmedCurve(new Geom_Circle(circle), t0, t1);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

// The floor rising to the top through the S-profile on both sides,
// extruded 20 along y, with the rib standing on it from x = rib_from to
// x = 17.875 (on the slope; rib_from -17.875 puts its other end on the
// other slope, -10 on the flat floor).
TopoDS_Shape floor_with_rib(double rib_from = -17.875) {
  const double r2 = 2.0 * std::sqrt(2.0);
  const double cx = 19.0 - r2; // the concave cylinders' axes at x = +-cx, z = 47
  const double s3 = std::asin(1.0 / 3.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(vertex_at(25.0, 40.0), vertex_at(25.0, 47.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(vertex_at(25.0, 47.0), vertex_at(19.0, 47.0)).Edge());
  wire.Add(arc(19.0, 46.0, 1.0, kPi + s3, 1.5 * kPi));
  wire.Add(arc(cx, 47.0, 2.0, s3, 0.5 * kPi));
  wire.Add(BRepBuilderAPI_MakeEdge(vertex_at(cx, 45.0), vertex_at(-cx, 45.0)).Edge());
  wire.Add(arc(-cx, 47.0, 2.0, 0.5 * kPi, kPi - s3));
  wire.Add(arc(-19.0, 46.0, 1.0, 1.5 * kPi, 2.0 * kPi - s3));
  wire.Add(BRepBuilderAPI_MakeEdge(vertex_at(-19.0, 47.0), vertex_at(-25.0, 47.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(vertex_at(-25.0, 47.0), vertex_at(-25.0, 40.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(vertex_at(-25.0, 40.0), vertex_at(25.0, 40.0)).Edge());
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire()).Face();
  const TopoDS_Shape base = BRepPrimAPI_MakePrism(profile, gp_Vec(0.0, 20.0, 0.0)).Shape();
  const TopoDS_Shape rib = BRepPrimAPI_MakeBox(gp_Pnt(rib_from, -4.5, 44.0), 17.875 - rib_from, 3.0, 20.0).Shape();
  BRepAlgoAPI_Fuse fuse(base, rib);
  if (!fuse.IsDone()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  return unify.Shape();
}

void test_run_on_piece_cut_before_its_singular_section() {
  const TopoDS_Shape body = floor_with_rib();
  CHECK(port::valid(body));
  // The rib's foot along its wall at y = -4.5: the line on the floor.
  const std::vector<TopoDS_Edge> foot = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.X()) < 1.0e-6 && std::abs(p.Y() + 4.5) < 1.0e-6 && std::abs(p.Z() - 45.0) < 1.0e-6;
  });
  std::printf("floor with a rib: %d faces, %zu foot edges\n", port::count_of(body, TopAbs_FACE), foot.size());
  CHECK(foot.size() == 1);
  if (foot.size() != 1) {
    return;
  }

  BRepFilletAPI_MakeFillet fillet(body, ChFi3d_Rational);
  fillet.SetParams(1.0e-2, 1.0e-4, 1.0e-5, 1.0e-4, 1.0e-5, 1.0e-3);
  fillet.Add(kRadius, foot.front());
  std::printf("the foot's chain: %d edges\n", fillet.NbEdges(1));
  CHECK(fillet.NbEdges(1) == 3);
  const occ::handle<CountQuestions> questions = new CountQuestions();
  try {
    OCC_CATCH_SIGNALS
    fillet.Build(questions->Start());
  } catch (const Standard_Failure& failure) {
    std::printf("the rounding threw: %s\n", failure.what());
    CHECK(false);
    return;
  }
  std::printf("the foot rounded: %s, %d faulty vertices, %d faulty contours, %lld questions for a user break\n",
              fillet.IsDone() ? "built" : "failed", fillet.NbFaultyVertices(), fillet.NbFaultyContours(),
              questions->asked());
  // Its contour computed, its run-on pieces cut before their singular
  // sections: no approximation cut up to its limit.
  CHECK(fillet.NbFaultyContours() == 0);
  CHECK(questions->asked() > 0);
  CHECK(questions->asked() < kMostQuestions);
  // The input as it was.
  CHECK(port::valid(body));
}

// The rib's other end on the flat floor: only the end on the slope runs on,
// walked backwards. Without the patch that piece's approximation failed, the
// walk on was given up there, and the rounding came out as a solid that is
// not valid; with it the piece is cut and the build fails at that corner, as
// at the end walked forwards. Never an invalid result.
void test_one_end_on_the_slope_never_invalid() {
  const TopoDS_Shape body = floor_with_rib(-10.0);
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> foot = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.X() - 3.0857864376269) < 1.0e-3 && std::abs(p.Y() + 4.5) < 1.0e-6 &&
           std::abs(p.Z() - 45.0) < 1.0e-6;
  });
  std::printf("floor with a rib ending on the flat floor: %d faces, %zu foot edges\n",
              port::count_of(body, TopAbs_FACE), foot.size());
  CHECK(foot.size() == 1);
  if (foot.size() != 1) {
    return;
  }
  BRepFilletAPI_MakeFillet fillet(body, ChFi3d_Rational);
  fillet.SetParams(1.0e-2, 1.0e-4, 1.0e-5, 1.0e-4, 1.0e-5, 1.0e-3);
  fillet.Add(kRadius, foot.front());
  const TopoDS_Shape result = port::built(fillet, "fillet");
  std::printf("the foot rounded: %s\n", result.IsNull() ? "not built" : port::valid(result) ? "valid" : "NOT VALID");
  CHECK(result.IsNull() || port::valid(result));
  CHECK(port::valid(body));
}

} // namespace

MITCAD_PORT_TEST("5449", test_run_on_piece_cut_before_its_singular_section);
MITCAD_PORT_TEST("5449", test_one_end_on_the_slope_never_invalid);
