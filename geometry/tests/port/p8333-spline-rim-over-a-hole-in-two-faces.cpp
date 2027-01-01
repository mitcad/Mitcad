// SPDX-License-Identifier: MIT
// Port patch 8333: a closed spline rim that a hole breaks, rounded wider than the
// hole reaches into the face, the hole's seam inside the body (W-333).
//
// The outline of port patch 3972's test, a closed spline through eight points,
// extruded 25, with a hole of 1.6, 10 deep, that breaks its top rim: at
// (-26.8, -4.8), or at (29.8, 0) over the point the outline closes at, which it
// reaches 1.8 in from. The rounding is walked, not an analytic blend as the disc's of
// 7976, and its two ends meet over the hole. With the hole's seam inside the body its
// wall is two faces, and with 3.2 the solid was not valid; at the closing point it was
// not with the seam off the body either, and with 2.4 some were valid and 0.06 mm3 too
// large. The wall bulges past its mouth where the seam is at 90 and -90 degrees there.
//
// Beside those: 1.85 and 1.75, just more and less than the hole's reach; the outline
// closed but not periodic, as an imported one is; both holes, so that the rim is two
// contours that meet over each; the rim chamfered at the closing point.
//
// Each result is one valid solid with the volume of the whole rim dressed first and
// the holes cut after it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHeight = 25.0;
constexpr double kHole   = 1.6;
constexpr double kDepth  = 10.0;

struct At {
  double x, y;
};
const At kSide{-26.8, -4.8};
const At kClosing{29.8, 0.0};

struct Dress {
  double size;
  bool   chamfer;
};

TopoDS_Shape plate(bool periodic) {
  const At points[] = {{30, 0},  {22.7, 15.1},   {0, 18},  {-22.7, 15.1},
                       {-30, 0}, {-19.7, -13.1}, {0, -22}, {19.7, -13.1}};
  const occ::handle<NCollection_HArray1<gp_Pnt>> through = new NCollection_HArray1<gp_Pnt>(1, 8);
  for (int i = 0; i < 8; ++i) {
    through->SetValue(i + 1, gp_Pnt(points[i].x, points[i].y, 0.0));
  }
  GeomAPI_Interpolate interpolate(through, true, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const occ::handle<Geom_BSplineCurve> outline = interpolate.Curve();
  if (!periodic) {
    outline->SetNotPeriodic();
  }
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(outline).Edge();
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  return BRepPrimAPI_MakePrism(base, gp_Vec(0.0, 0.0, kHeight)).Shape();
}

// The body less the holes, their seams at `seam` degrees from the x axis.
TopoDS_Shape less_holes(TopoDS_Shape body, const std::vector<At>& holes, double seam) {
  const double turn = seam * test::kPi / 180.0;
  for (const At& at : holes) {
    const gp_Ax2 axes(gp_Pnt(at.x, at.y, kHeight - kDepth), gp_Dir(0, 0, 1),
                      gp_Dir(std::cos(turn), std::sin(turn), 0.0));
    body = BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeCylinder(axes, kHole, kDepth).Shape()).Shape();
  }
  return body;
}

// The outline's edges on the top, not the holes'.
std::vector<TopoDS_Edge> rim_of(const TopoDS_Shape& body, const std::vector<At>& holes) {
  return port::edges_where(body, [&](const gp_Pnt& p) {
    bool rim = std::abs(p.Z() - kHeight) < 1e-6;
    for (const At& at : holes) {
      rim = rim && std::abs(std::hypot(p.X() - at.x, p.Y() - at.y) - kHole) > 1e-5;
    }
    return rim;
  });
}

TopoDS_Shape dressed(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& rim, const Dress& dress) {
  return dress.chamfer ? port::chamfered(body, rim, dress.size) : port::rounded(body, rim, dress.size);
}

void check_rim(bool periodic, const std::vector<At>& holes, const Dress& dress, const std::vector<double>& seams) {
  const TopoDS_Shape whole = plate(periodic);
  const TopoDS_Shape first = dressed(whole, rim_of(whole, {}), dress);
  CHECK(port::valid(first));
  if (first.IsNull()) {
    return;
  }
  const double wanted = port::volume_of(less_holes(first, holes, 0.0));
  for (const double seam : seams) {
    const TopoDS_Shape body = less_holes(whole, holes, seam);
    CHECK(port::valid(body));
    const TopoDS_Shape result = dressed(body, rim_of(body, holes), dress);
    const bool         valid  = port::valid(result);
    const double       volume = result.IsNull() ? 0.0 : port::volume_of(result);
    std::printf("%d hole(s) from (%.1f, %.1f), outline %s, %s %.2f, seam at %.0f: %s, volume %.6f of %.6f\n",
                static_cast<int>(holes.size()), holes.front().x, holes.front().y, periodic ? "periodic" : "closed",
                dress.chamfer ? "chamfer" : "rounding", dress.size, seam, valid ? "valid" : "not valid", volume, wanted);
    CHECK(valid);
    CHECK(!result.IsNull() && port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3);
  }
}

void test_spline_rim_over_a_hole() {
  check_rim(true, {kSide}, {3.2, false}, {0.0, 90.0, 180.0, -90.0, -60.0});
}

void test_spline_rim_over_a_hole_at_its_closing_point() {
  check_rim(true, {kClosing}, {3.2, false}, {0.0, 90.0, 135.0, 180.0, -90.0});
  check_rim(true, {kClosing}, {1.85, false}, {90.0, 180.0});
  check_rim(true, {kClosing}, {1.75, false}, {180.0});
  check_rim(false, {kClosing}, {3.2, false}, {0.0, 90.0, 180.0});
  check_rim(true, {kClosing}, {3.2, true}, {0.0, 90.0, 180.0});
}

void test_spline_rim_in_two_contours() {
  check_rim(true, {kSide, kClosing}, {3.2, false}, {0.0, 90.0, 180.0});
}

} // namespace

MITCAD_PORT_TEST("8333", test_spline_rim_over_a_hole);
MITCAD_PORT_TEST("8333", test_spline_rim_over_a_hole_at_its_closing_point);
MITCAD_PORT_TEST("8333", test_spline_rim_in_two_contours);
