// SPDX-License-Identifier: MIT
// Port patch 3470: a cone's rim chamfered with a round notch's edge beside
// the cone's seam, and the rim chamfered alone across the notch
// (mitcad#3470).
//
// A cone frustum of 25 to 10 over 50 and a round notch (a cylinder of radius
// 1.2, 10 deep) centred on its top's rim, the notch's near side just past
// the cone's seam (the stress corpus' cones, also forty times as large).
//
// The rim and the notch's edge on the top chamfered 2 across the top and 1
// down: the rim's analytic bevel ended at the seam and a walked piece of
// 0.05 went on to the notch's wall; the corner of the two bevels looked for
// their contacts' crossing on that end piece only, and they cross 0.16 rad
// back ("compute of chamfer failed"; MitCad: "the distance may be too large
// for the edges"). The analytic bevel is now carried across the seam.
//
// The rim chamfered alone (the notch 0.3 rad away from the seam), wider
// across the top than the notch's radius: the walks past its two free ends
// ran on over the notch with their contact on the cone in the notch, and
// the solid was invalid (wider) or the ends failed. The two ends are now
// joined over the notch as one bevel, the notch's wall cutting it.
//
// Each result is one valid solid with the exact volume: the whole rim's
// chamfer with the notch (and for the notch's edge its bevel, a
// countersink cone) cut out.

#include <cmath>
#include <cstdio>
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

// The cone of 25 to 10 over 50 scaled by `k`, the notch's axis at angle `a`
// from the cone's seam (+x) on the top's rim.
struct Case {
  double k;
  double a;
};

TopoDS_Shape cone(const Case& c) {
  // (The frames as MitCad's cone and cylinder: the seams at +x.)
  return BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ(), gp::DX()), 25.0 * c.k, 10.0 * c.k,
                              50.0 * c.k)
    .Shape();
}

gp_Pnt notch_axis(const Case& c, double z) {
  return gp_Pnt(10.0 * c.k * std::cos(c.a), 10.0 * c.k * std::sin(c.a), z);
}

TopoDS_Shape notch(const Case& c) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(notch_axis(c, 40.0 * c.k), gp::DZ(), gp::DX()), 1.2 * c.k, 10.0 * c.k)
    .Shape();
}

// The notched body, its faces merged as MitCad's cut leaves them.
TopoDS_Shape body(const Case& c) {
  BRepAlgoAPI_Cut cut(cone(c), notch(c));
  cut.SimplifyResult();
  return cut.Shape();
}

// The planar face of `shape` in the top's plane.
TopoDS_Face top_of(const TopoDS_Shape& shape, const Case& c) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - 50.0 * c.k) < 1e-6 * c.k) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

bool is_notch_arc(const TopoDS_Edge& edge, const Case& c) {
  const BRepAdaptor_Curve curve(edge);
  return curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - 1.2 * c.k) < 1e-9 * c.k;
}

// The edges of `shape` on the top, with the notch's arc or without it.
std::vector<TopoDS_Edge> top_edges(const TopoDS_Shape& shape, const Case& c, bool with_arc) {
  std::vector<TopoDS_Edge> edges;
  for (const TopoDS_Edge& edge :
       port::edges_where(shape, [&](const gp_Pnt& m) { return std::abs(m.Z() - 50.0 * c.k) < 1e-6 * c.k; })) {
    if (with_arc || !is_notch_arc(edge, c)) {
      edges.push_back(edge);
    }
  }
  return edges;
}

// The edges chamfered `across` across the top and `down` down the other
// face (tangent chains as MitCad takes them); a null shape when it fails.
TopoDS_Shape chamfered(const TopoDS_Shape& shape, const Case& c, const std::vector<TopoDS_Edge>& edges,
                       double across, double down) {
  const TopoDS_Face top = top_of(shape, c);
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

// One valid solid that took the volume the exact shape takes from the body.
void check_exact(const char* what, const TopoDS_Shape& notched, const TopoDS_Shape& result,
                 const TopoDS_Shape& exact) {
  const bool ok = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
  }
  CHECK(ok);
  if (!ok) {
    return;
  }
  const double taken = port::volume_of(notched) - port::volume_of(result);
  const double want  = port::volume_of(notched) - port::volume_of(exact);
  std::printf("%s: took %.8g, exact %.8g\n", what, taken, want);
  CHECK(want > 0.0);
  CHECK(std::abs(taken - want) <= 1e-6 * want);
}

// The rim and the notch's edge, the notch's near side just past the seam
// (the notch's axis 0.12001 rad from it, the notch 0.120072 rad wide at the
// rim), chamfered 2 across and 1 down; at 1 and 40 times the size.
void test_rim_and_notch_beside_the_seam() {
  for (const double k : {1.0, 40.0}) {
    const Case         c{k, 0.12001};
    const TopoDS_Shape notched = body(c);
    CHECK(port::valid(notched));
    const std::vector<TopoDS_Edge> edges = top_edges(notched, c, true);
    CHECK(edges.size() >= 2);
    const TopoDS_Shape result = chamfered(notched, c, edges, 2.0 * k, 1.0 * k);
    // The exact result: the notched body's common with the whole rim's
    // chamfer, less the notch's bevel (a cone from radius 1.2 at z = 49 to
    // 3.2 at z = 50, its apex at z = 48.4).
    const TopoDS_Shape whole     = cone(c);
    const TopoDS_Shape whole_rim = chamfered(whole, c, top_edges(whole, c, true), 2.0 * k, 1.0 * k);
    CHECK(!whole_rim.IsNull());
    const TopoDS_Shape countersink =
      BRepPrimAPI_MakeCone(gp_Ax2(notch_axis(c, 48.4 * k), gp::DZ(), gp::DX()), 0.0, 4.2 * k, 2.1 * k).Shape();
    const TopoDS_Shape exact =
      BRepAlgoAPI_Cut(BRepAlgoAPI_Common(notched, whole_rim).Shape(), countersink).Shape();
    check_exact(k == 1.0 ? "rim and notch beside the seam" : "rim and notch beside the seam, 40 times", notched,
                result, exact);
  }
}

// The rim alone, the notch 0.3 rad away from the seam, chamfered 1.5, 2 and
// 3 across the top (wider than the notch's radius) and 1 down.
void test_rim_alone_across_the_notch() {
  const Case         c{1.0, 0.42};
  const TopoDS_Shape notched = body(c);
  CHECK(port::valid(notched));
  const std::vector<TopoDS_Edge> rim = top_edges(notched, c, false);
  CHECK(!rim.empty() && rim.size() < top_edges(notched, c, true).size());
  const TopoDS_Shape whole = cone(c);
  for (const double across : {1.5, 2.0, 3.0}) {
    const TopoDS_Shape result    = chamfered(notched, c, rim, across, 1.0);
    const TopoDS_Shape whole_rim = chamfered(whole, c, top_edges(whole, c, true), across, 1.0);
    CHECK(!whole_rim.IsNull());
    const TopoDS_Shape exact = BRepAlgoAPI_Common(notched, whole_rim).Shape();
    char               what[64];
    std::snprintf(what, sizeof(what), "rim alone %.1f across the notch", across);
    check_exact(what, notched, result, exact);
  }
}

} // namespace

MITCAD_PORT_TEST("3470", test_rim_and_notch_beside_the_seam);
MITCAD_PORT_TEST("3470", test_rim_alone_across_the_notch);
