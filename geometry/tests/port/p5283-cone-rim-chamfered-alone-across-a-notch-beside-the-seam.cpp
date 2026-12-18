// SPDX-License-Identifier: MIT
// Port patch 5283: a rim chamfered alone across a round notch, beside the
// side face's seam or across its closing point (mitcad#5283, follow-up of
// mitcad#3470).
//
// A cone frustum of 25 to 10 over 50 and a round notch (a cylinder of radius
// 1.2, 10 deep) centred on its top's rim, the rim alone chamfered across the
// top and 1 down. Port patch 3470 joins the rim's two free ends over the
// notch as one bevel (ChFi3d_JoinAcrossNotches) and carries the rim's
// analytic bevel across the cone's seam onto an end. Together, with the
// notch's near side just past the seam's end (the stress corpus' place),
// both ends' pieces were on one surface of the data structure, and the
// joined ring became one face closed on itself: an invalid solid. With the
// notch away from the seam the walked join over a narrow face took the two
// ends instead, walking the whole analytic piece again: a B-spline bevel
// round the rim, valid but short of the exact volume (0.21 at 2 across).
//
// A spline plate (1 thick, its outline one closed B-spline) with a round
// notch of 0.48 at the outline's closing point, its rim alone chamfered 0.4
// across the top and 0.2 down: the rim is one walked piece, and its free
// ends' corners left the notch filled and the solid open.
//
// Each result is one valid solid with the exact volume: the notched body's
// common with the whole rim's chamfer (near the notch, for the plate).

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The cone of 25 to 10 over 50 (its seam at +x, as MitCad's cone).
TopoDS_Shape cone() {
  return BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ(), gp::DX()), 25.0, 10.0, 50.0).Shape();
}

// `shape` cut by a round notch of radius r, `depth` deep from the top at
// height h, its axis through (x, y); its faces merged as MitCad's cut leaves
// them.
TopoDS_Shape notched(const TopoDS_Shape& shape, double x, double y, double h, double r, double depth) {
  const TopoDS_Shape notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, h - depth), gp::DZ(), gp::DX()), r, depth).Shape();
  BRepAlgoAPI_Cut cut(shape, notch);
  cut.SimplifyResult();
  return cut.Shape();
}

TopoDS_Face top_of(const TopoDS_Shape& shape, double h) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - h) < 1e-6
        && std::abs(std::abs(surface.Plane().Axis().Direction().Z()) - 1.0) < 1e-9) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

// The edges of `shape` on the top at height h, the notch's arc (radius r)
// left out.
std::vector<TopoDS_Edge> rim_of(const TopoDS_Shape& shape, double h, double r) {
  std::vector<TopoDS_Edge> edges;
  for (const TopoDS_Edge& edge :
       port::edges_where(shape, [h](const gp_Pnt& m) { return std::abs(m.Z() - h) < 1e-6; })) {
    const BRepAdaptor_Curve curve(edge);
    if (!(curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - r) < 1e-9)) {
      edges.push_back(edge);
    }
  }
  return edges;
}

// The edges chamfered `across` across the top and `down` down (tangent
// chains as MitCad takes them); a null shape when it fails.
TopoDS_Shape chamfered(const TopoDS_Shape& shape, const std::vector<TopoDS_Edge>& edges, double h, double across,
                       double down) {
  const TopoDS_Face top = top_of(shape, h);
  CHECK(!top.IsNull());
  BRepFilletAPI_MakeChamfer chamfer(shape);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(across, down, edge, top);
    }
  }
  return port::built(chamfer, "chamfer");
}

void check_rim_alone(double a, const char* where, std::initializer_list<double> widths) {
  const TopoDS_Shape body = notched(cone(), 10.0 * std::cos(a), 10.0 * std::sin(a), 50.0, 1.2, 10.0);
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> rim = rim_of(body, 50.0, 1.2);
  CHECK(!rim.empty());
  const TopoDS_Shape whole = cone();
  for (const double across : widths) {
    const TopoDS_Shape result    = chamfered(body, rim, 50.0, across, 1.0);
    const TopoDS_Shape whole_rim = chamfered(whole, rim_of(whole, 50.0, 1.2), 50.0, across, 1.0);
    CHECK(!whole_rim.IsNull());
    const TopoDS_Shape exact = BRepAlgoAPI_Common(body, whole_rim).Shape();
    const bool ok = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
    std::printf("rim alone %.1f across, the notch %s: %s\n", across, where,
                ok ? "one valid solid" : "not one valid solid");
    CHECK(ok);
    if (!ok) {
      continue;
    }
    const double taken = port::volume_of(body) - port::volume_of(result);
    const double want  = port::volume_of(body) - port::volume_of(exact);
    std::printf("  took %.8g, exact %.8g\n", taken, want);
    CHECK(want > 0.0);
    CHECK(std::abs(taken - want) <= 1e-5 * want);
  }
}

// The notch's axis 0.12001 rad from the seam: its near side just past the
// seam's end (the notch is 0.120072 rad wide at the rim). At 1.2 across,
// the notch's radius, the top's contact touches the notch's innermost point;
// at 1.1 the notch takes the top's contact too. With port patch 5338 both
// are exact (mitcad#5338): before, at 1.2 the rim was walked and its end
// over the notch closed by a corner, valid but 0.017 over the exact volume,
// and at 1.1 the solid was invalid.
void test_rim_alone_beside_the_seam() { check_rim_alone(0.12001, "beside the seam", {1.1, 1.2, 1.3, 2.0, 3.0}); }

// The notch 0.05 rad from the seam.
void test_rim_alone_near_the_seam() { check_rim_alone(0.17, "near the seam", {1.2, 1.3, 2.0, 3.0}); }

// The notch 0.3 rad away from the seam.
void test_rim_alone_away_from_the_seam() { check_rim_alone(0.42, "away from the seam", {1.2, 1.3, 2.0, 3.0}); }

// The spline plate: its outline a closed cubic B-spline (clamped, closing at
// (500, 0)), 1 thick.
TopoDS_Shape plate() {
  const double xy[11][2] = {{500.0, 0.0},
                            {497.57717286550189, 24.408742026855318},
                            {271.28641300038203, 141.15679919328019},
                            {0.0, 52.830877387892812},
                            {-271.28641300038191, 141.15679919328022},
                            {-576.99031436478583, -16.562130973217403},
                            {-236.44921176585279, -84.621695498091256},
                            {0.0, -126.35390207682782},
                            {236.44921176585305, -84.621695498091242},
                            {503.1096088675597, -31.327716109804115},
                            {500.0, 0.0}};
  const double k[9] = {0.0, 0.06880783975396905, 0.2516492871986325, 0.43449073464329596, 0.503298574397265,
                       0.59161088756643943, 0.75164928719863255, 0.91168768683082557, 1.0};
  NCollection_Array1<gp_Pnt> poles(1, 11);
  for (int i = 0; i < 11; i++) {
    poles.SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
  }
  NCollection_Array1<double> knots(1, 9);
  NCollection_Array1<int>    mults(1, 9);
  for (int i = 0; i < 9; i++) {
    knots.SetValue(i + 1, k[i]);
    mults.SetValue(i + 1, (i == 0 || i == 8) ? 4 : 1);
  }
  const occ::handle<Geom_BSplineCurve> outline = new Geom_BSplineCurve(poles, knots, mults, 3);
  const TopoDS_Wire wire = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(outline).Edge()).Wire();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire, true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
}

// The notch of 0.48 (half its depth) across the outline's closing point.
void test_plate_rim_alone_across_the_closing_point() {
  const TopoDS_Shape whole = plate();
  CHECK(port::valid(whole));
  const TopoDS_Shape body = notched(whole, 499.9744497348959, 0.238623641359963, 1.0, 0.24, 0.5);
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> rim = rim_of(body, 1.0, 0.24);
  CHECK(rim.size() == 1);
  const TopoDS_Shape result = chamfered(body, rim, 1.0, 0.4, 0.2);
  const bool ok = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("plate rim alone across the closing point: %s\n", ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
  if (!ok) {
    return;
  }
  const TopoDS_Shape whole_rim = chamfered(whole, rim_of(whole, 1.0, 0.24), 1.0, 0.4, 0.2);
  CHECK(!whole_rim.IsNull());
  const TopoDS_Shape exact = BRepAlgoAPI_Common(body, whole_rim).Shape();
  // Near the notch: a box of 2 by 3 round it.
  const TopoDS_Shape box  = BRepPrimAPI_MakeBox(gp_Pnt(498.5, -1.5, -0.1), 2.0, 3.0, 1.2).Shape();
  const double       got  = port::volume_of(BRepAlgoAPI_Common(result, box).Shape());
  const double       want = port::volume_of(BRepAlgoAPI_Common(exact, box).Shape());
  std::printf("  near the notch %.10g, exact %.10g\n", got, want);
  CHECK(want > 4.0);
  CHECK(std::abs(got - want) <= 1e-5 * want);
}

} // namespace

MITCAD_PORT_TEST("5283", test_rim_alone_beside_the_seam);
MITCAD_PORT_TEST("5283", test_rim_alone_near_the_seam);
MITCAD_PORT_TEST("5283", test_rim_alone_away_from_the_seam);
MITCAD_PORT_TEST("5283", test_plate_rim_alone_across_the_closing_point);
