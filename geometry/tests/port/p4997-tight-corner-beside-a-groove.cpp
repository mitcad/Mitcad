// SPDX-License-Identifier: MIT
// Port patch 4997: a rounding past a wall's corner tighter than its ball,
// where the wall on the corner's other side is a cylinder along the corner
// (mitcad#4997). A tab's end face is rounded round its outline with 1; the
// tab's walls are rounded at the top with 0.5 and run on into a groove, so
// that the outline is one chain: a wall's line, the top arc (tighter than
// the ball), the groove's arc, the other top arc and the other wall's line.
// No ball of 1 rolls round the top arcs. The `.f3d` designs store each
// corner as the arc's own ball (radius 0.5) rolled between the wall's
// rounding (a cylinder) and the groove's (a torus), from the arc's section
// in the plane x = 2 down to where the two roundings' contacts on the end
// face meet; the cylinder runs up to the arc's height, the top arc's
// cylinder is cut at x = 2. Before, the chain was walked round the arc and
// each corner was a spline patch of the walk's (1.3584 mm2) that reached
// 0.013 past the wall's plane.
//
// The body: a tab x 0..3, y 9.25..12.75 from z = -5 up to the walls' top
// z = -1.871, arcs of 0.5 about (9.75, -1.871) and (12.25, -1.871) over the
// long top edges, running on into a groove of radius 1.75 about y = 11,
// z = 0. The ball of 1 touching the end face, the wall y = 9.25 and the
// groove has its centre C at (2, 10.25, -sqrt 7).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Surface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kR   = 1.0;                // the rounding's radius
constexpr double kRk  = 0.5;                // the top arcs' radius
constexpr double kTop = -1.87082869338697; // where the tab's walls end

// The tab: a prism along x of its profile in the plane x = 0.
TopoDS_Shape tab() {
  const double a = 2.15982729701117; // the top arcs' angle from the walls
  const gp_Pnt w1(0.0, 9.25, kTop), w2(0.0, 12.75, kTop);
  const gp_Pnt t1(0.0, 9.75, kTop + kRk), t2(0.0, 12.25, kTop + kRk);
  const gp_Pnt g1(0.0, 9.75 - kRk * std::cos(a), kTop + kRk * std::sin(a));
  const gp_Pnt g2(0.0, 12.25 + kRk * std::cos(a), kTop + kRk * std::sin(a));
  const double rg = std::hypot(g1.Y() - 11.0, g1.Z()); // the groove's radius, 1.75
  const gp_Pnt gm(0.0, 11.0, -rg);
  const gp_Pnt b1(0.0, 9.25, -5.0), b2(0.0, 12.75, -5.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(b1, w1).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(w1, t1, g1).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(g1, gm, g2).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(g2, t2, w2).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(w2, b2).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(b2, b1).Edge());
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(), gp_Vec(3.0, 0.0, 0.0)).Shape();
}

double area_of(const TopoDS_Face& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// The B-spline faces of the result (the corners) and their areas; the
// largest distance of points of them from the arc's own ball rolled between
// the wall's cylinder (its centre kR - kRk from the cylinder's axis, the
// upright through (2, 10.25)) and the groove's torus (kR - kRk from its tube
// circle, radius 2.75 about (11, 0) in x = 2), and their smallest y.
void corners(const TopoDS_Shape& shape, std::vector<double>& areas, double& off_ball, double& y_min) {
  off_ball = 0.0;
  y_min    = 1e9;
  // The rolled ball's centres on the side y < 11.
  std::vector<gp_Pnt> centres;
  const double        rho = kR - kRk;
  for (int i = 0; i <= 4000; ++i) {
    const double x = 2.0 + rho * i / 4000.0;
    const double q = std::sqrt(std::max(0.0, rho * rho - (x - 2.0) * (x - 2.0)));
    const double y = 10.25 - q;
    const double r = 2.75 - q;
    centres.emplace_back(x, y, -std::sqrt(r * r - (y - 11.0) * (y - 11.0)));
  }
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face          face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface  s(face);
    if (s.GetType() != GeomAbs_BSplineSurface) {
      continue;
    }
    areas.push_back(area_of(face));
    for (int i = 0; i <= 10; ++i) {
      for (int j = 0; j <= 10; ++j) {
        const double u = s.FirstUParameter() + (s.LastUParameter() - s.FirstUParameter()) * i / 10.0;
        const double v = s.FirstVParameter() + (s.LastVParameter() - s.FirstVParameter()) * j / 10.0;
        gp_Pnt       p = s.Value(u, v);
        if (p.Y() > 11.0) {
          p.SetY(22.0 - p.Y()); // (the corner at y = 12.75, mirrored)
        }
        y_min     = std::min(y_min, p.Y());
        double dc = 1e9;
        for (const gp_Pnt& c : centres) {
          dc = std::min(dc, c.Distance(p));
        }
        off_ball = std::max(off_ball, std::abs(dc - kRk));
      }
    }
  }
}

void test_tight_corner_beside_a_groove() {
  const TopoDS_Shape body = tab();
  CHECK(port::valid(body));
  // The end face's five edges above the bottom.
  const std::vector<TopoDS_Edge> outline =
    port::edges_where(body, [](const gp_Pnt& q) { return std::abs(q.X() - 3.0) < 1e-7 && q.Z() > -4.999; });
  CHECK(outline.size() == 5);
  const TopoDS_Shape rounded = port::rounded(body, outline, kR);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return;
  }
  std::vector<double> areas;
  double              off_ball = 0.0, y_min = 0.0;
  corners(rounded, areas, off_ball, y_min);
  std::printf("five edges rounded 1: valid %d, %d faces, volume %.6f, %d corner patches (%.5f, %.5f mm2), "
              "off the rolled ball %.6f, smallest y %.6f\n",
              port::valid(rounded) ? 1 : 0, port::count_of(rounded, TopAbs_FACE), port::volume_of(rounded),
              static_cast<int>(areas.size()), areas.empty() ? 0.0 : areas.front(),
              areas.size() < 2 ? 0.0 : areas.back(), off_ball, y_min);
  CHECK(port::valid(rounded));
  // The corners: the arc's own ball rolled between the roundings (1.1617
  // mm2 each in the OCCT lab; the walk's patch was 1.3584 and left the wall).
  CHECK(areas.size() == 2);
  for (const double a : areas) {
    CHECK(std::abs(a - 1.1617) < 2e-3);
  }
  CHECK(off_ball < 1e-3);
  CHECK(y_min > 9.25 - 1e-3);
  // (33.9441 in the OCCT lab; 33.9172 with the walk's patches.)
  CHECK(std::abs(port::volume_of(rounded) - 33.9441) < 2e-3);
  // (The roundings' approximation tolerance, 1e-4: the corners fitted to a
  // tenth of it, their points their real gaps, not 1e-3.)
  CHECK(port::max_tolerance(rounded) < 2e-4);
}

// The same corner beside a convex cylinder (geometry.suite.fillet_overflow's
// rib, mitcad#328, mitcad#4867): a rib x 0..40, y 9.5..10.5, z 5..15 on a
// plate, its top the cylinder of radius 2 about (y, z) = (11.5, 15 - sqrt 3)
// from the side y = 9.5 to the far edge (10.5, 15); the far edge rounded
// with 0.3 (K, its axis at (10.2, 14.3634)), then the rib's end face x = 0
// round its outline with 0.4: the side's line, the top's arc, K's arc (the
// corner, tighter than the ball) and the far side's line. The ends that
// SplitAtTightCorners made at K were first cut by K (ChFi3d_KPartCutToEnd),
// so that no corner was built and the roundings' contacts on the end face
// crossed each other (the fillet failed); the corner is now K's own ball
// rolled between the far side's cylinder and the top's torus, inside the
// far side's plane. With port patch 4991 before this one in the chain, a
// corner beside a convex cylinder is 4991's (ChFi3d_TightArcCurved, its
// sections interpolated, its points' tolerance 1e-3); this one takes it
// where that one does not, the groove above.
TopoDS_Shape rib_on_plate() {
  const double h  = std::sqrt(3.0);
  const double zc = 15.0 - h;
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(
             GC_MakeArcOfCircle(gp_Pnt(0.0, 9.5, zc), gp_Pnt(0.0, 11.5 - h, zc + 1.0), gp_Pnt(0.0, 10.5, 15.0)).Value())
             .Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 10.5, 15.0), gp_Pnt(0.0, 10.5, 5.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 10.5, 5.0), gp_Pnt(0.0, 9.5, 5.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 9.5, 5.0), gp_Pnt(0.0, 9.5, zc)).Edge());
  const TopoDS_Shape rib =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(), gp_Vec(40.0, 0.0, 0.0)).Shape();
  const TopoDS_Shape      plate = BRepPrimAPI_MakeBox(gp_Pnt(0.0, -5.0, 0.0), 50.0, 20.0, 5.0).Shape();
  BRepAlgoAPI_Fuse        fuse(plate, rib);
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  return unify.Shape();
}

void test_tight_corner_beside_a_round_top() {
  const TopoDS_Shape body = rib_on_plate();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> far_edge = port::edges_where(body, [](const gp_Pnt& q) {
    return std::abs(q.Y() - 10.5) < 1e-7 && std::abs(q.Z() - 15.0) < 1e-7;
  });
  CHECK(far_edge.size() == 1);
  const TopoDS_Shape far = port::rounded(body, far_edge, 0.3);
  CHECK(!far.IsNull());
  if (far.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> end_edge = port::edges_where(far, [](const gp_Pnt& q) {
    return std::abs(q.X()) < 1e-7 && std::abs(q.Y() - 9.5) < 1e-7 && q.Z() > 5.0 + 1e-7 && q.Z() < 13.0;
  });
  CHECK(end_edge.size() == 1);
  const TopoDS_Shape ends = port::rounded(far, end_edge, 0.4);
  CHECK(!ends.IsNull());
  if (ends.IsNull()) {
    return;
  }
  // The corner: the B-spline face at the end face's top.
  int    n_corner = 0;
  double area = 0.0, y_max = -1e9;
  for (TopExp_Explorer f(ends, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face         face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface s(face);
    if (s.GetType() != GeomAbs_BSplineSurface) {
      continue;
    }
    ++n_corner;
    area = area_of(face);
    for (int i = 0; i <= 10; ++i) {
      for (int j = 0; j <= 10; ++j) {
        const double u = s.FirstUParameter() + (s.LastUParameter() - s.FirstUParameter()) * i / 10.0;
        const double v = s.FirstVParameter() + (s.LastVParameter() - s.FirstVParameter()) * j / 10.0;
        y_max          = std::max(y_max, s.Value(u, v).Y());
      }
    }
  }
  std::printf("rib's end face rounded 0.4 beside its rounded far edge: valid %d, %d faces, removed %.6f, "
              "%d corner patches (%.6f mm2), largest y %.6f, tolerance %.2e\n",
              port::valid(ends) ? 1 : 0, port::count_of(ends, TopAbs_FACE),
              port::volume_of(far) - port::volume_of(ends), n_corner, area, y_max, port::max_tolerance(ends));
  CHECK(port::valid(ends));
  CHECK(port::count_of(ends, TopAbs_FACE) == 15);
  // (0.3453 mm2 in the OCCT lab, the box of its points from y = 9.9706 to
  // 10.5; the walk's patch round K was 0.3890 and reached 0.007 past the far
  // side's plane y = 10.5.)
  CHECK(n_corner == 1);
  CHECK(std::abs(area - 0.3453) < 1e-3);
  CHECK(y_max < 10.5 + 1e-4);
  // (0.67 in the OCCT lab, as with the walk's patch to that precision.)
  CHECK(std::abs(port::volume_of(far) - port::volume_of(ends) - 0.67) < 5e-3);
  // (4991's corner: 1e-3 on its points, 1e-4 on its edges in the OCCT lab;
  // the bound of 4991's own port test.)
  CHECK(port::max_tolerance(ends) < 2e-3);
}

// A tube wall's end face as wide as the ball (the band of a stored design's
// end plate, mitcad#4997's second round): the end face z = 5 a band 1 wide,
// its outer outline two lines y = 0 (x from -6 and 6 to the corners) with
// corners of 0.5 into a notch of radius 1.6 about the z axis, its inner
// outline 1 inside it (lines y = -1, an arc of 2.6 about the z axis), the
// band closed at x = -6 and 6, a prism 5 deep. The outer outline rounded
// with 1: the corners are tighter than the ball beside a concave cylinder
// along them, as the groove above, but the ball's contacts on the end face
// run along its inner edges. Taken as rolled corners, the chain was split
// at them and the wall's run alone failed its walk past the corner (the
// whole rounding failed, where the chain walked round the corners as one
// had built it); such corners are not taken.
TopoDS_Shape band() {
  const double kx = std::sqrt(2.1 * 2.1 - kRk * kRk); // the corners' axes, x
  const double f  = 1.6 / 2.1;                         // their tangent points on the notch
  const double xi = std::sqrt(2.6 * 2.6 - 1.0);       // the inner arc's ends, x
  const double s  = std::sqrt(0.5);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-6.0, -1.0, 5.0), gp_Pnt(-6.0, 0.0, 5.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-6.0, 0.0, 5.0), gp_Pnt(-kx, 0.0, 5.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(gp_Pnt(-kx, 0.0, 5.0),
                                                      gp_Pnt(-kx + kRk * s, -kRk + kRk * s, 5.0),
                                                      gp_Pnt(-kx * f, -kRk * f, 5.0))
                                     .Value())
             .Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(
             GC_MakeArcOfCircle(gp_Pnt(-kx * f, -kRk * f, 5.0), gp_Pnt(0.0, -1.6, 5.0), gp_Pnt(kx * f, -kRk * f, 5.0))
               .Value())
             .Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(gp_Pnt(kx * f, -kRk * f, 5.0),
                                                      gp_Pnt(kx - kRk * s, -kRk + kRk * s, 5.0),
                                                      gp_Pnt(kx, 0.0, 5.0))
                                     .Value())
             .Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(kx, 0.0, 5.0), gp_Pnt(6.0, 0.0, 5.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(6.0, 0.0, 5.0), gp_Pnt(6.0, -1.0, 5.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(6.0, -1.0, 5.0), gp_Pnt(xi, -1.0, 5.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(
             GC_MakeArcOfCircle(gp_Pnt(xi, -1.0, 5.0), gp_Pnt(0.0, -2.6, 5.0), gp_Pnt(-xi, -1.0, 5.0)).Value())
             .Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-xi, -1.0, 5.0), gp_Pnt(-6.0, -1.0, 5.0)).Edge());
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(), gp_Vec(0.0, 0.0, -5.0)).Shape();
}

void test_band_as_wide_as_the_ball() {
  const TopoDS_Shape body = band();
  CHECK(port::valid(body));
  // The outer outline's five edges: on the end face, reaching above y = -1.6
  // and not the band's closing edges at x = -6 and 6.
  const std::vector<TopoDS_Edge> outline = port::edges_where(body, [](const gp_Pnt& q) {
    return std::abs(q.Z() - 5.0) < 1e-7 && std::abs(std::abs(q.X()) - 6.0) > 1e-7 && q.Y() > -1.6 - 1e-7
           && std::hypot(q.X(), q.Y()) > 1.6 - 1e-7 && (q.Y() > -1e-7 || std::hypot(q.X(), q.Y()) < 2.2);
  });
  CHECK(outline.size() == 5);
  const TopoDS_Shape rounded = port::rounded(body, outline, kR);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return;
  }
  std::printf("band 1 wide, outer outline rounded 1: valid %d, %d faces, volume %.6f\n", port::valid(rounded) ? 1 : 0,
              port::count_of(rounded, TopAbs_FACE), port::volume_of(rounded));
  CHECK(port::valid(rounded));
  // (16 faces, 64.3716 in the OCCT lab.)
  CHECK(port::count_of(rounded, TopAbs_FACE) == 16);
  CHECK(std::abs(port::volume_of(rounded) - 64.3716) < 2e-3);
}

void test_tight_corners_beside_a_cylinder() {
  test_tight_corner_beside_a_groove();
  test_tight_corner_beside_a_round_top();
  test_band_as_wide_as_the_ball();
}

} // namespace

MITCAD_PORT_TEST("4997", test_tight_corners_beside_a_cylinder);
