// SPDX-License-Identifier: MIT
// Port patch 7814: blend ends joined over a wall whose own seam starts at its
// foot between them (mitcad#7814). The reported boss, a cylinder, is in the test
// of port patch 7758, both rims together.
//
// A tapered boss: a strip 9 wide and 12 high (x from -20 to 20, y from -9 to 0)
// with a floor 3 high beside it, and a boss about (0, 8), 20 high, its radius 10
// at the foot and 7.5 at the top, the seam at -80 degrees from the x axis. The
// strip's rim along the floor is two edges, one on each side of the boss; both
// are rounded, and both chamfered, by 1.5. Without the patch the boss's side had
// an open wire (8299.3 mm3 for 10580.9 rounded). The volume by sections: at the
// depth t into the strip from the rim and the height z, the blend takes the
// strip outside the boss of radius R(z) = 10 - z / 8:
//   integral of 2 (20 - sqrt(max(0, R(z)^2 - (8 + t)^2))) dz dt
//   over t from 0 to r and z from 12 - c(t) to 12,
//   c(t) = r - sqrt(r^2 - (r - t)^2) rounded, r - t chamfered.
//
// The two ends of one stripe: the top rim of a cone (radii 25 and 10, 50 high)
// with a round notch of 1.2, the notch's seam on its side towards the cone's
// axis, chamfered 1.3 across the top and 1 down. It was not valid, with a face
// too many; it is the whole rim chamfered and the notch cut after it.
//
// The seam beside a rim's end, on the strip with a boss of radius 9, whose foot
// meets the rim at x = 4.1231: 0.01 inside the gap between the two rims and
// 0.000002 outside it the blend is right. The cut is split at a seam more than
// 0.000001 inside; at 0.000002 and 0.0000005 the blend is refused or not valid,
// and must not come out valid with another volume.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

TopoDS_Shape merged(BRepAlgoAPI_BooleanOperation& operation) {
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  operation.SimplifyResult(true, true);
  return operation.Shape();
}

// A strip with a boss about (0, 8), 20 high, of the radii `low` at its foot and
// `high` at its top, its seam at the angle a from the x axis.
TopoDS_Shape strip_with_boss(double low, double high, double a) {
  const TopoDS_Shape strip = BRepPrimAPI_MakeBox(gp_Pnt(-20, -9, 0), gp_Pnt(20, 0, 12)).Shape();
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(-20, 0, 0), gp_Pnt(20, 20, 3)).Shape();
  const gp_Ax2       axes(gp_Pnt(0, 8, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
  const TopoDS_Shape boss = low == high ? BRepPrimAPI_MakeCylinder(axes, low, 20.0).Shape()
                                        : BRepPrimAPI_MakeCone(axes, low, high, 20.0).Shape();
  BRepAlgoAPI_Fuse   web(strip, floor);
  const TopoDS_Shape body = merged(web);
  if (body.IsNull()) {
    return body;
  }
  BRepAlgoAPI_Fuse fuse(body, boss);
  return merged(fuse);
}

// (The boss's radius at the strip's top, and what it gains for each mm down.)
double taken_beside_a_boss(double size, bool chamfer, double at_top, double taper) {
  // (t = r (1 - cos a), smooth at both ends.)
  constexpr int steps = 4000, heights = 40;
  double        sum   = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double a      = (i + 0.5) * 0.5 * kPi / steps;
    const double t      = size * (1.0 - std::cos(a));
    const double column = chamfer ? size - t : size * (1.0 - std::sin(a));
    double       width  = 0.0;
    for (int k = 0; k < heights; ++k) {
      const double radius = at_top + taper * column * (k + 0.5) / heights;
      width += 2.0 * (20.0 - std::sqrt(std::max(0.0, radius * radius - (8.0 + t) * (8.0 + t)))) / heights;
    }
    sum += width * column * size * std::sin(a);
  }
  return sum * 0.5 * kPi / steps;
}

void test_rims_joined_over_a_tapered_boss() {
  constexpr double   size = 1.5;
  const TopoDS_Shape body = strip_with_boss(10.0, 7.5, -80.0 * kPi / 180.0);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double                   before = port::volume_of(body);
  const std::vector<TopoDS_Edge> rims   = port::edges_where(
    body, [](const gp_Pnt& p) { return std::abs(p.Z() - 12.0) < 1e-6 && std::abs(p.Y()) < 1e-6; });
  CHECK(rims.size() == 2);
  for (const bool chamfer : {false, true}) {
    const TopoDS_Shape result = chamfer ? port::chamfered(body, rims, size) : port::rounded(body, rims, size);
    CHECK(port::valid(result));
    if (result.IsNull()) {
      continue;
    }
    const double wanted = before - taken_beside_a_boss(size, chamfer, 8.5, 0.125);
    const double volume = port::volume_of(result);
    std::printf("tapered boss, %s: volume %.6f of %.6f, %d faces\n", chamfer ? "chamfer" : "fillet", volume, wanted,
                port::count_of(result, TopAbs_FACE));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(port::count_of(result, TopAbs_SHELL) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3);
  }
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

void test_seam_beside_a_rims_end() {
  constexpr double size = 1.5, boss = 9.0;
  const double     foot = std::sqrt(boss * boss - 64.0);
  for (const double inside : {0.01, 2.0e-6, 5.0e-7, -2.0e-6}) {
    const TopoDS_Shape body = strip_with_boss(boss, boss, -std::acos((foot - inside) / boss));
    CHECK(port::valid(body));
    if (body.IsNull()) {
      continue;
    }
    // (Not the bit of the boss's foot between a rim's end and the seam.)
    const std::vector<TopoDS_Edge> rims = port::edges_where(body, [foot](const gp_Pnt& p) {
      return std::abs(p.Z() - 12.0) < 1e-6 && std::abs(p.Y()) < 1e-6 && std::abs(p.X()) > foot + 1.0;
    });
    CHECK(rims.size() == 2);
    const bool made = inside == 0.01 || inside < 0.0;
    for (const bool chamfer : {false, true}) {
      const TopoDS_Shape result = chamfer ? port::chamfered(body, rims, size) : port::rounded(body, rims, size);
      const bool         valid  = !result.IsNull() && port::valid(result);
      std::printf("seam %.7f inside the gap, %s: %s\n", inside, chamfer ? "chamfer" : "fillet",
                  valid ? "valid" : "refused");
      CHECK(valid || !made);
      if (valid) {
        const double wanted = port::volume_of(body) - taken_beside_a_boss(size, chamfer, boss, 0.0);
        CHECK(port::count_of(result, TopAbs_SOLID) == 1);
        CHECK(std::abs(port::volume_of(result) - wanted) <= 1e-3);
      }
    }
  }
}

// The top rim of the cone chamfered, 1.3 across the top and 1 down.
TopoDS_Shape top_rim_chamfered(const TopoDS_Shape& body) {
  TopoDS_Face top;
  for (TopExp_Explorer ex(body, TopAbs_FACE); ex.More(); ex.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(ex.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - 50.0) < 1e-6) {
      top = TopoDS::Face(ex.Current());
    }
  }
  const std::vector<TopoDS_Edge> rim = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - 50.0) < 1e-6 && std::abs(std::hypot(p.X(), p.Y()) - 10.0) < 1e-6;
  });
  CHECK(!top.IsNull() && !rim.empty());
  if (top.IsNull()) {
    return TopoDS_Shape();
  }
  BRepFilletAPI_MakeChamfer chamfer(body);
  for (const TopoDS_Edge& edge : rim) {
    chamfer.Add(1.3, 1.0, edge, top);
  }
  return port::built(chamfer, "chamfer");
}

void test_one_rim_joined_over_a_notch() {
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(25.0, 10.0, 50.0).Shape();
  const gp_Ax2 axes(gp_Pnt(10.0 * std::cos(0.12001), 10.0 * std::sin(0.12001), 40.0), gp_Dir(0, 0, 1),
                    gp_Dir(-1, 0, 0));
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(axes, 1.2, 10.0).Shape();
  BRepAlgoAPI_Cut    cut(cone, notch);
  const TopoDS_Shape body  = merged(cut);
  const TopoDS_Shape whole = top_rim_chamfered(cone);
  CHECK(port::valid(body));
  CHECK(port::valid(whole));
  if (body.IsNull() || whole.IsNull()) {
    return;
  }
  const TopoDS_Shape result = top_rim_chamfered(body);
  BRepAlgoAPI_Cut    after(whole, notch);
  CHECK(port::valid(result));
  CHECK(after.IsDone() && !after.HasErrors());
  if (result.IsNull() || !after.IsDone()) {
    return;
  }
  const double wanted = port::volume_of(after.Shape());
  const double volume = port::volume_of(result);
  std::printf("notched cone: volume %.6f of %.6f, %d faces\n", volume, wanted, port::count_of(result, TopAbs_FACE));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(std::abs(volume - wanted) <= 1e-3);
}

} // namespace

MITCAD_PORT_TEST("7814", test_rims_joined_over_a_tapered_boss);
MITCAD_PORT_TEST("7814", test_one_rim_joined_over_a_notch);
MITCAD_PORT_TEST("7814", test_seam_beside_a_rims_end);
