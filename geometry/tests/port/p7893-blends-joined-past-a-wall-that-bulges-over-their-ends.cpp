// SPDX-License-Identifier: MIT
// Port patch 7893: two rims beside a boss that stands more than half on the
// strip, rounded or chamfered together past it (mitcad#7893).
//
// A strip 9 wide and 12 high (x from -20 to 20, y from -9 to 0) with a floor 3
// high beside it, and a boss of radius 1 about (0, -0.2), 20 high: the strip's
// rim along the floor is two edges, one on each side of the boss, whose foot
// reaches to y = -1.2. A blend of 1.5 runs on past the foot. The boss's side is
// widest at y = -0.2, below the rim, 0.02 past each of the sections at which the
// two blends end (x = 0.98): the cut of the blend by the boss's side runs over
// the ends' own faces there. Without the patch it was refused as a cut of the
// piece between them, and the ends failed as corners.
//
// The boss's seam lies on its free side, in the middle of the foot, beside it,
// and in the bulge, past the section of the blend's end, where the cut goes more
// than half round the boss from the other end to the seam. The volume by
// sections: at the depth t into the strip from the rim the blend takes a column
// c(t) high beside the boss,
//   integral over t of 0 to r of (40 - 2 sqrt(max(0, 1 - (t - 0.2)^2))) c(t) dt,
//   c(t) = r - sqrt(r^2 - (r - t)^2) rounded, r - t chamfered.
//
// A second surface, and a ring: two such bosses at the edge of a disc of radius
// 20, whose rims are two arcs. Joined over both gaps the blend goes all round,
// and as one face it was closed on itself with no seam, an invalid solid. At the
// radius q = 20 - t the bosses, their axes at 19.8, take an angle of 4 f(q) from
// the column c(t):
//   integral over t of 0 to r of (2 pi - 4 f(q)) q c(t) dt,
//   cos f(q) = min(1, (q^2 + 19.8^2 - 1) / (2 * 19.8 q)).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kTop    = 12.0;
constexpr double kInside = 0.2; // the boss's axis, inside the rim
constexpr double kSize   = 1.5;

TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  if (a.IsNull() || b.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Fuse join(a, b);
  if (!join.IsDone() || join.HasErrors()) {
    return TopoDS_Shape();
  }
  join.SimplifyResult(true, true);
  return join.Shape();
}

// A boss of radius 1, 20 high, its seam at `turn` degrees from the x axis.
TopoDS_Shape boss_at(double x, double y, double turn) {
  const double a = turn * kPi / 180.0;
  const gp_Ax2 axes(gp_Pnt(x, y, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
  return BRepPrimAPI_MakeCylinder(axes, 1.0, 20.0).Shape();
}

// The integral over the depth t from 0 to kSize of width(t) c(t).
template <typename Width>
double taken(bool chamfer, const Width& width) {
  // (t = size (1 - cos a), smooth at both ends.)
  constexpr int steps = 20000;
  double        sum   = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double a      = (i + 0.5) * 0.5 * kPi / steps;
    const double t      = kSize * (1.0 - std::cos(a));
    const double column = chamfer ? kSize - t : kSize * (1.0 - std::sin(a));
    sum += width(t) * column * kSize * std::sin(a);
  }
  return sum * 0.5 * kPi / steps;
}

TopoDS_Shape dressed(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& rims, bool chamfer) {
  return chamfer ? port::chamfered(body, rims, kSize) : port::rounded(body, rims, kSize);
}

void check_result(const TopoDS_Shape& result, const char* what, double seam, bool chamfer, double wanted,
                  double within) {
  CHECK(port::valid(result));
  if (result.IsNull()) {
    return;
  }
  const double volume = port::volume_of(result);
  std::printf("%s, seam at %.0f, %s: volume %.6f of %.6f, %d faces\n", what, seam, chamfer ? "chamfer" : "fillet",
              volume, wanted, port::count_of(result, TopAbs_FACE));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(std::abs(volume - wanted) <= within);
}

void test_rims_of_a_strip() {
  const TopoDS_Shape web = joined(BRepPrimAPI_MakeBox(gp_Pnt(-20, -9, 0), gp_Pnt(20, 0, kTop)).Shape(),
                                  BRepPrimAPI_MakeBox(gp_Pnt(-20, 0, 0), gp_Pnt(20, 20, 3)).Shape());
  const auto width = [](double t) {
    return 40.0 - 2.0 * std::sqrt(std::max(0.0, 1.0 - (t - kInside) * (t - kInside)));
  };
  for (const double seam : {90.0, -90.0, -150.0, -10.0}) {
    const TopoDS_Shape body = joined(web, boss_at(0, -kInside, seam));
    CHECK(port::valid(body));
    if (body.IsNull()) {
      continue;
    }
    const double                   before = port::volume_of(body);
    const std::vector<TopoDS_Edge> rims   = port::edges_where(
      body, [](const gp_Pnt& p) { return std::abs(p.Z() - kTop) < 1e-6 && std::abs(p.Y()) < 1e-6; });
    CHECK(rims.size() == 2);
    for (const bool chamfer : {false, true}) {
      check_result(dressed(body, rims, chamfer), "strip", seam, chamfer, before - taken(chamfer, width), 1e-3);
    }
    // The input as it was.
    CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
  }
}

// The disc's own seam at `seam` degrees from the x axis; each boss's seam
// towards the disc's axis, on the foot between the rims.
void check_rims_of_a_disc(const char* what, double seam) {
  constexpr double radius = 20.0, axis = radius - kInside;
  const double       a = seam * kPi / 180.0;
  const gp_Ax2       axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
  const TopoDS_Shape disc = joined(BRepPrimAPI_MakeCylinder(axes, radius, kTop).Shape(),
                                   BRepPrimAPI_MakeBox(gp_Pnt(-25, -25, 0), gp_Pnt(25, 25, 3)).Shape());
  const TopoDS_Shape body = joined(joined(disc, boss_at(0, axis, -90.0)), boss_at(-axis, 0, 0.0));
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double                   before = port::volume_of(body);
  const std::vector<TopoDS_Edge> rims   = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - kTop) < 1e-6 && std::abs(std::hypot(p.X(), p.Y()) - radius) < 1e-6;
  });
  CHECK(rims.size() == 2);
  const auto width = [](double t) {
    const double q = radius - t;
    return (2.0 * kPi - 4.0 * std::acos(std::min(1.0, (q * q + axis * axis - 1.0) / (2.0 * axis * q)))) * q;
  };
  for (const bool chamfer : {false, true}) {
    // (The cut by a boss is a curve on a torus or a cone here, not on a cylinder
    // or a plane: the same body dressed whole before the bosses are joined comes
    // out up to 0.0012 off.)
    check_result(dressed(body, rims, chamfer), what, seam, chamfer, before - taken(chamfer, width), 5e-3);
  }
}

// The disc's seam under the first boss.
void test_rims_of_a_disc() { check_rims_of_a_disc("disc", 90.0); }

// The disc's seam in the middle of the shorter rim.
void test_rims_of_a_disc_across_its_seam() { check_rims_of_a_disc("disc, a rim across its seam", 135.0); }

} // namespace

MITCAD_PORT_TEST("7893", test_rims_of_a_strip);
MITCAD_PORT_TEST("7893", test_rims_of_a_disc);
MITCAD_PORT_TEST("7893", test_rims_of_a_disc_across_its_seam);
