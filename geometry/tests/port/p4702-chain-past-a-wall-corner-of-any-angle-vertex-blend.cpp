// SPDX-License-Identifier: MIT
// Port patch 4702: a chain rounded past a wall's convex corner of any
// angle that is rounded with less than the radius, closed by the vertex
// blend whose arc spans the corner's angle (mitcad#4702, after mitcad#343
// and mitcad#4650).
//
// The body: a base 22 x 17, 2 high, with an arm on it, 5 wide (y from 0 to
// 5) and 10 high, ending flush with the base's sides at x = 0 and x = 22;
// each end of the arm bevelled at 45 degrees from 6 above the base to its
// top, the edges between the end and the bevel rounded with 0.5, those
// between the bevel and the top with 1. The arm's wall edges along its
// outline rounded with 2.5, half its width, in two tangent chains (one per
// wall, each from the base up one end, over the bevel and the top, down
// the other end): neither corner's walls are square to each other, so the
// corners were walked over (the contact folding back), the folded piece
// filled between its neighbours, not the vertex blend.
//
// Checked with OCCT alone, BRepFilletAPI_MakeFillet: each chain alone and
// both at once (a full round of the arm) with radius 2.5, valid, one
// solid, what both remove the sum of what each removes alone (each takes
// material on its side of the arm's middle plane), and every rational face
// of the result is the vertex blend V of the corner it closes: each of its
// points P, seen from the corner's ball C (R inside the wall and both
// faces beside the corner) as C + sin(t) R m + cos(t) (X - C), m towards
// the wall, puts X on the corner rounding's section in the arm's middle
// plane (rk from its axis), within 1e-6. Before, the corners were not
// rational (filled), and none was found.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <Geom_BSplineSurface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>

#include "port_test.hpp"

namespace {

constexpr double kLength = 22.0;
constexpr double kBase = 2.0;
constexpr double kBevel = 8.0; // where the bevel starts on the ends
constexpr double kTop = 12.0;
constexpr double kWidth = 5.0;
constexpr double kLow = 0.5;  // the end and bevel's rounding
constexpr double kHigh = 1.0; // the bevel and top's rounding
constexpr double kRadius = 2.5;

bool at(double a, double b) {
  return std::abs(a - b) < 1e-5;
}

// The base with the arm on it, its faces in one plane merged.
TopoDS_Shape arm_on_base() {
  const double inset = kTop - kBevel; // the bevel's run along x
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(0.0, 0.0, kBase));
  outline.Add(gp_Pnt(kLength, 0.0, kBase));
  outline.Add(gp_Pnt(kLength, 0.0, kBevel));
  outline.Add(gp_Pnt(kLength - inset, 0.0, kTop));
  outline.Add(gp_Pnt(inset, 0.0, kTop));
  outline.Add(gp_Pnt(0.0, 0.0, kBevel));
  outline.Close();
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape arm = BRepPrimAPI_MakePrism(profile, gp_Vec(0.0, kWidth, 0.0)).Shape();
  const TopoDS_Shape base = BRepPrimAPI_MakeBox(gp_Pnt(0.0, -6.0, 0.0), gp_Pnt(kLength, 11.0, kBase)).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(base, arm).Shape(), true, true, true);
  unify.Build();
  return unify.Shape();
}

// The body before the rounding: the bevels' edges rounded.
TopoDS_Shape body_before() {
  const double inset = kTop - kBevel;
  const TopoDS_Shape arm = arm_on_base();
  const std::vector<TopoDS_Edge> low = port::edges_where(arm, [](const gp_Pnt& p) {
    return at(p.Y(), 0.5 * kWidth) && at(p.Z(), kBevel) && (at(p.X(), 0.0) || at(p.X(), kLength));
  });
  CHECK(low.size() == 2);
  const TopoDS_Shape lowered = port::rounded(arm, low, kLow);
  const std::vector<TopoDS_Edge> high = port::edges_where(lowered, [inset](const gp_Pnt& p) {
    return at(p.Y(), 0.5 * kWidth) && at(p.Z(), kTop) && (at(p.X(), inset) || at(p.X(), kLength - inset));
  });
  CHECK(high.size() == 2);
  return port::rounded(lowered, high, kHigh);
}

// One edge of each chain (the rounding follows the tangent chain): the
// top's edge on the wall y = 0 (chain 0) or y = 5 (chain 1).
std::vector<TopoDS_Edge> chain_edges(const TopoDS_Shape& body, const std::vector<int>& chains) {
  std::vector<TopoDS_Edge> out;
  for (const int k : chains) {
    const std::vector<TopoDS_Edge> found = port::edges_where(body, [k](const gp_Pnt& p) {
      return at(p.X(), 0.5 * kLength) && at(p.Y(), k == 0 ? 0.0 : kWidth) && at(p.Z(), kTop);
    });
    CHECK(found.size() == 1);
    out.insert(out.end(), found.begin(), found.end());
  }
  return out;
}

// A corner of the outline in the plane y = const: the ball's centre C (in
// x and z, R inside both faces beside it), the rounding's axis O and its
// radius rk.
struct Corner {
  double cx, cz, ox, oz, rk;
};

std::vector<Corner> corners() {
  const double s = std::sqrt(0.5);
  // The bevel at the +x end: x + z = kLength + kBevel, its outward normal
  // (1, 0, 1) s; at the -x end mirrored.
  const auto low = [&](double rk) {
    const double x = kLength - rk;
    return std::pair<double, double>(x, kLength + kBevel - x - rk / s);
  };
  const auto high = [&](double rk) {
    const double z = kTop - rk;
    return std::pair<double, double>(kLength + kBevel - z - rk / s, z);
  };
  const auto [clx, clz] = low(kRadius);
  const auto [olx, olz] = low(kLow);
  const auto [chx, chz] = high(kRadius);
  const auto [ohx, ohz] = high(kHigh);
  return {{clx, clz, olx, olz, kLow},
          {kLength - clx, clz, kLength - olx, olz, kLow},
          {chx, chz, ohx, ohz, kHigh},
          {kLength - chx, chz, kLength - ohx, ohz, kHigh}};
}

// The rational faces of `made` and the largest distance of their points'
// X (see the header) from the nearest corner rounding's section.
int vertex_blends(const TopoDS_Shape& made, double& worst) {
  const std::vector<Corner> cs = corners();
  int count = 0;
  worst = 0.0;
  for (TopExp_Explorer ex(made, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face& face = TopoDS::Face(ex.Current());
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() != GeomAbs_BSplineSurface) {
      continue;
    }
    const occ::handle<Geom_BSplineSurface> bs = surface.BSpline();
    if (bs.IsNull() || !(bs->IsURational() || bs->IsVRational())) {
      continue;
    }
    ++count;
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (int i = 1; i < 6; ++i) {
      for (int j = 1; j < 6; ++j) {
        const gp_Pnt p = surface.Value(u0 + (u1 - u0) * i / 6.0, v0 + (v1 - v0) * j / 6.0);
        // The wall it closes towards, and the nearest corner.
        const double my = p.Y() < 0.5 * kWidth ? -1.0 : 1.0;
        const Corner* c = &cs.front();
        for (const Corner& k : cs) {
          if (std::hypot(p.X() - k.cx, p.Z() - k.cz) < std::hypot(p.X() - c->cx, p.Z() - c->cz)) {
            c = &k;
          }
        }
        const double sy = (p.Y() - 0.5 * kWidth) * my / kRadius; // sin(t)
        const double ct = std::sqrt(std::max(0.0, 1.0 - sy * sy));
        if (ct < 0.1) {
          continue; // (near the wall's point the division magnifies noise)
        }
        const double xx = c->cx + (p.X() - c->cx) / ct;
        const double xz = c->cz + (p.Z() - c->cz) / ct;
        worst = std::max(worst, std::abs(std::hypot(xx - c->ox, xz - c->oz) - c->rk));
      }
    }
  }
  return count;
}

void test_chain_past_a_wall_corner_of_any_angle_vertex_blend() {
  const TopoDS_Shape body = body_before();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_SOLID) == 1);
  const double before = port::volume_of(body);
  double alone[2] = {0.0, 0.0};
  for (int k = 0; k < 2; ++k) {
    const TopoDS_Shape made = port::rounded(body, chain_edges(body, {k}), kRadius);
    const bool ok = !made.IsNull() && port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
    alone[k] = ok ? before - port::volume_of(made) : -1.0;
    double worst = 0.0;
    const int blends = ok ? vertex_blends(made, worst) : 0;
    std::printf("chain %d alone: %s, removed %.6f, %d vertex blends, worst %.2e\n", k,
                made.IsNull() ? "not built" : ok ? "valid" : "not valid", alone[k], blends, worst);
    CHECK(ok);
    CHECK(blends == 4);
    CHECK(worst < 1e-6);
  }
  const TopoDS_Shape made = port::rounded(body, chain_edges(body, {0, 1}), kRadius);
  const bool ok = !made.IsNull() && port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
  const double removed = ok ? before - port::volume_of(made) : -1.0;
  double worst = 0.0;
  const int blends = ok ? vertex_blends(made, worst) : 0;
  std::printf("both chains: %s, removed %.6f (the chains alone %.6f), %d vertex blends, worst %.2e\n",
              made.IsNull() ? "not built" : ok ? "valid" : "not valid", removed, alone[0] + alone[1], blends,
              worst);
  CHECK(ok);
  CHECK_NEAR_TOL(removed, alone[0] + alone[1], 1e-6);
  CHECK(blends == 8);
  CHECK(worst < 1e-6);
}

} // namespace

MITCAD_PORT_TEST("4702", test_chain_past_a_wall_corner_of_any_angle_vertex_blend);
