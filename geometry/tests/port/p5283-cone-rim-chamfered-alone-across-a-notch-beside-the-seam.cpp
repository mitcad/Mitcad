// SPDX-License-Identifier: MIT
// Port patch 5283: a rim chamfered alone across a round notch beside the side
// face's seam (mitcad#5283, follow-up of mitcad#3470).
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
// With the notch away from the seam geometry.port.3470 chamfers the rim alone,
// and a spline plate's rim alone across a notch at its outline's closing point
// is in geometry.port.4923.
//
// Each result is one valid solid with the exact volume: the notched body's
// common with the whole rim's chamfer.

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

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

} // namespace

MITCAD_PORT_TEST("5283", test_rim_alone_beside_the_seam);
