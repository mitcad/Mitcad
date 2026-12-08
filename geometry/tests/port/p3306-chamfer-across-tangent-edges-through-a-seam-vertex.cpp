// SPDX-License-Identifier: MIT
// Port patch 3306: a chamfer across tangent edges runs on through a vertex
// between two of them (mitcad#3306).
//
// A cylinder of radius 60, 100 high, its top's rim rounded 6, a square
// notch 14 wide reaching 4 into the top centred on the rim at +Y. The edge
// between the top and the rounding (tangent all along) is chamfered 2
// across the top and 1 down the rounding (SetTangentEdges). With the
// cylinder's seam away from the notch, the notch cuts that edge into two,
// meeting at the vertex where the rounding's seam runs down from the top;
// OCCT stopped the contour there (the faces of both edges tangent at the
// vertex, as where a rounding vanishes), gave each edge a stripe of its own
// and failed at their corner. With the seam under the notch (one edge) it
// built. Each now builds one valid solid taking away the bevel's section
// (between its chord, the top and the rounding's arc) revolved about the
// axis outside the notch's slab |x| < 7, where the bevel ends on the
// notch's walls.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

constexpr double kRadius = 60.0;
constexpr double kHeight = 100.0;
constexpr double kRound  = 6.0;
constexpr double kHalf   = 7.0; // the notch's half width
constexpr double kAcross = 2.0;
constexpr double kDown   = 1.0;

// The planar face of `shape` in the plane z = `z`.
TopoDS_Face top_of(const TopoDS_Shape& shape, double z) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1e-9 &&
        std::abs(surface.Plane().Location().Z() - z) < 1e-6) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

// The notched body, the cylinder's seam along `seam`.
TopoDS_Shape notched(const gp_Dir& seam) {
  const TopoDS_Shape cylinder =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp::Origin(), gp::DZ(), seam), kRadius, kHeight).Shape();
  const TopoDS_Shape rounded = port::rounded(
      cylinder, port::edges_where(cylinder, [](const gp_Pnt& m) { return std::abs(m.Z() - kHeight) < 1e-6; }),
      kRound);
  if (rounded.IsNull()) {
    return rounded;
  }
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-kHalf, 50.0, 50.0), 2.0 * kHalf, 14.0, 60.0).Shape();
  return BRepAlgoAPI_Cut(rounded, notch).Shape();
}

// The top's edges along the rim, at the rounding's radius 54 (not the
// notch's sides and back, within 53.6 of the axis). By the edge's middle
// point's radius: the rim of one edge, from the notch round to it, has its
// middle at -Y, within the notch's slab |x| < 7.
std::vector<TopoDS_Edge> rim_edges(const TopoDS_Face& top) {
  return port::edges_where(top, [](const gp_Pnt& m) {
    return std::abs(std::hypot(m.X(), m.Y()) - (kRadius - kRound)) < 1e-3;
  });
}

// What the chamfer takes away (see above), by strips along the radius.
double exact_taken() {
  const double rim   = kRadius - kRound;
  const double turn  = 2.0 * std::asin(kDown / (2.0 * kRound)); // the chord's arc on the rounding
  const double rho1  = rim + kRound * std::sin(turn);
  const double z1    = kHeight - kRound + kRound * std::cos(turn);
  const double rho0  = rim - kAcross;
  const int    n     = 200000;
  double       sum   = 0.0;
  for (int i = 0; i < n; ++i) {
    const double rho   = rho0 + (rho1 - rho0) * (i + 0.5) / n;
    const double chord = kHeight + (z1 - kHeight) * (rho - rho0) / (rho1 - rho0);
    const double above =
        rho <= rim ? kHeight : kHeight - kRound + std::sqrt(kRound * kRound - (rho - rim) * (rho - rim));
    sum += (above - chord) * rho * (2.0 * kPi - 2.0 * std::asin(kHalf / rho));
  }
  return sum * (rho1 - rho0) / n;
}

void check_rim(const char* what, const gp_Dir& seam, int edges_expected) {
  const TopoDS_Shape body = notched(seam);
  CHECK(!body.IsNull() && port::valid(body));
  const TopoDS_Face top = body.IsNull() ? TopoDS_Face() : top_of(body, kHeight);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> rim = rim_edges(top);
  CHECK(static_cast<int>(rim.size()) == edges_expected);
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : rim) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(kAcross, kDown, edge, top);
    }
  }
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  const bool ok = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
  }
  CHECK(ok);
  if (!ok) {
    return;
  }
  const double taken    = port::volume_of(body) - port::volume_of(result);
  const double expected = exact_taken();
  std::printf("%s: took %.6f, expected %.6f\n", what, taken, expected);
  // (The walked bevel and its ends on the walls: within 2e-3, as the rim of
  // one edge, which built before the patch, takes 5e-4 more.)
  CHECK(std::abs(taken - expected) <= 2e-3 * expected);
}

// The seam at +X and at -Y: the rim two edges meeting at the seam's vertex.
void test_rim_of_two_edges() {
  check_rim("seam at +X", gp::DX(), 2);
  check_rim("seam at -Y", gp_Dir(0.0, -1.0, 0.0), 2);
}

// The seam under the notch: the rim one edge (as before the patch).
void test_rim_of_one_edge() {
  check_rim("seam under the notch", gp::DY(), 1);
}

MITCAD_PORT_TEST("3306", test_rim_of_two_edges);
MITCAD_PORT_TEST("3306", test_rim_of_one_edge);

} // namespace
