// SPDX-License-Identifier: MIT
// Port patch 3427: a guide wholly before its spine's start (or wholly past
// its end) at an end another blend meets is built in order (mitcad#3427).
//
// A cone frustum of 25 to 10 over 50, a round notch (a cylinder of radius
// 1.2, 10 deep) centred on its top's rim 0.3 rad away from the cone's seam,
// and the rim and the notch's edge on the top chamfered 2 across the top and
// 1 down. The rim's bevel runs on past its edge's ends at the notch (its
// contact on the cone reaches the notch's wall beyond the vertex), and the
// guide of the walk before that was wholly before the spine's start, where
// the notch's bevel meets it. ChFi3d_PerformElSpine trimmed the rim's edge
// from its start to a parameter before that start, a trim that ran
// backwards; its extension then ended after the guide's end and
// Geom_BSplineCurve::Segment refused the reversed range ("compute of chamfer
// failed"; MitCad: "the distance may be too large for the edges").
//
// The result is one valid solid with the mitred chamfer's volume: the whole
// rim's chamfer with the notch and the notch's bevel (a countersink cone)
// cut out.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kNotchRadius = 1.2;
constexpr double kAcross      = 2.0;
constexpr double kDown        = 1.0;

// The notch's axis: on the top's rim, 0.3 rad (and the notch's own half
// width) away from the cone's seam.
gp_Pnt notch_axis(double z) {
  const double a = 0.3 + (kNotchRadius + 1e-4) / 10.0;
  return gp_Pnt(10.0 * std::cos(a), 10.0 * std::sin(a), z);
}

TopoDS_Shape cone() {
  // (The frames as DRAW's pcone and pcylinder: the seams at +x.)
  return BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ(), gp::DX()), 25.0, 10.0, 50.0).Shape();
}

TopoDS_Shape notch() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(notch_axis(40.0), gp::DZ(), gp::DX()), kNotchRadius, 10.0).Shape();
}

// The planar face of `shape` in the plane z = 50.
TopoDS_Face top_of(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - 50.0) < 1e-6) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

// The edges of `shape` on the top, each chamfered kAcross across the top and
// kDown down the other face (tangent chains as MitCad takes them); a null
// shape when it fails.
TopoDS_Shape chamfered(const TopoDS_Shape& shape, const std::vector<TopoDS_Edge>& edges) {
  const TopoDS_Face top = top_of(shape);
  CHECK(!top.IsNull());
  BRepFilletAPI_MakeChamfer chamfer(shape);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(kAcross, kDown, edge, top);
    }
  }
  return port::built(chamfer, "chamfer");
}

std::vector<TopoDS_Edge> top_edges(const TopoDS_Shape& shape) {
  return port::edges_where(shape, [](const gp_Pnt& m) { return std::abs(m.Z() - 50.0) < 1e-6; });
}

void test_cone_rim_and_round_notch_chamfered() {
  const TopoDS_Shape body = BRepAlgoAPI_Cut(cone(), notch()).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = top_edges(body);
  // (The rim, split at the seam's vertex, and the notch's arc.)
  bool has_arc = false;
  for (const TopoDS_Edge& edge : edges) {
    const BRepAdaptor_Curve curve(edge);
    has_arc = has_arc ||
              (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - kNotchRadius) < 1e-9);
  }
  CHECK(edges.size() == 3 && has_arc);
  const TopoDS_Shape result = chamfered(body, edges);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("cone rim and notch chamfered: not one valid solid\n");
  }
  CHECK(ok);

  // The exact result: the whole rim of the cone chamfered, then the notch and
  // its bevel cut out (a cone from radius 1.2 at z = 49 to 3.2 at z = 50,
  // its apex at z = 48.4).
  const TopoDS_Shape whole       = cone();
  const TopoDS_Shape whole_rim   = chamfered(whole, top_edges(whole));
  const TopoDS_Shape countersink =
    BRepPrimAPI_MakeCone(gp_Ax2(notch_axis(48.4), gp::DZ(), gp::DX()), 0.0, 4.2, 2.1).Shape();
  CHECK(!whole_rim.IsNull());
  const TopoDS_Shape exact = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(whole_rim, notch()).Shape(), countersink).Shape();
  const double       taken = port::volume_of(body) - port::volume_of(result);
  const double       want  = port::volume_of(body) - port::volume_of(exact);
  std::printf("cone rim and notch chamfered: took %.8f, exact %.8f\n", taken, want);
  CHECK(want > 50.0);
  CHECK(std::abs(taken - want) <= 1e-6 * want);
}

} // namespace

MITCAD_PORT_TEST("3427", test_cone_rim_and_round_notch_chamfered);
