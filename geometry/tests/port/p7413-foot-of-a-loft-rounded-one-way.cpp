// SPDX-License-Identifier: MIT
// Port patch 7413: the rounding of a loft's foot runs one way along the edge
// (mitcad#7413).
//
// The body: a loft along two rails that bulge and close in again. Its foot is
// a rounded rectangle, 76 x 63 mm, in two halves that meet at the rails, in the
// middle of its short sides; each half is one spline of five arcs joined C1:
// two sides bowed by a hair, a corner on either side of the third. A rounding's
// guide takes such a half as a C2 approximation through 101 points, and at
// some sizes that left the half's ends 0.2 to 0.5 rad off the half's own
// direction. The kink where the halves meet was smoothed into a bend, and
// sections whose contacts lie past its centre ran back: 0.018 mm over the
// joint, at both ends of one half of the rounding.
//
// Checked on each half of a blend: along both contacts the tangent, and in its
// middle the normal, never swing by a right angle or more between two places
// a hundredth of a millimetre or so apart.
//
// Without the patch, corners of 6.5 mm: the loft's rounding is valid and turns
// back, that of upright walls on the same foot is not valid, and the loft's
// chamfer, the other caller of the guide, is not built. The approximation is
// kept where it lies within its tolerance, 0.001 mm, of the half between the
// points beside its ends: corners of 7 mm (0.0004) are inside, a foot of
// 120 x 60 mm with corners of 9 mm (0.0039) is outside.
//
// The other way round, an edge may leave its own points' way: where a boolean
// cut it, it can end in a hook. The approximation that passes over the hook is
// kept (geometry.port.7273 has bodies with smaller ones).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepLib.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"
#include "tube_into_a_foot.hpp"

namespace {

// The foot's half sizes, its corners' radius, the radius of its short sides'
// bow, and the angle its long sides start at from flat.
struct Foot {
  double x, y, corner, bow, flat;
};

// One section on the way up: the foot times (x, y), at height z.
struct Level {
  double x, y, z;
};

// The loft's rails, their four poles, and upright walls.
const std::vector<Level> kRails   = {{1.0, 1.0, 0.0}, {1.35, 1.3, 40.0}, {1.25, 1.2, 80.0}, {0.8, 0.8, 114.0}};
const std::vector<Level> kUpright = {{1.0, 1.0, 0.0}, {1.0, 1.0, 40.0}};

// The side over one half of the foot, from (side * x, 0) round to
// (-side * x, 0): one cubic for each arc, each as long in the parameter as it
// is along its handles, so that the arcs join C1.
TopoDS_Face half_side(const Foot& foot, double side, const std::vector<Level>& levels) {
  struct Arc {
    double x, y, radius, from, to;
  };
  const double rise = std::asin((foot.y - foot.corner) / foot.bow);
  const double turn = 0.5 * test::kPi;
  const double cx   = foot.x - foot.bow + (foot.bow - foot.corner) * std::cos(rise);
  const double cy   = (foot.bow - foot.corner) * std::sin(rise);
  const double flat = (cx + foot.corner * std::sin(foot.flat)) / std::sin(foot.flat);
  const double fy   = cy + (foot.corner - flat) * std::cos(foot.flat);
  const Arc    arcs[] = {{foot.x - foot.bow, 0.0, foot.bow, 0.0, rise},
                         {cx, cy, foot.corner, rise, turn - foot.flat},
                         {0.0, fy, flat, turn - foot.flat, turn + foot.flat},
                         {-cx, cy, foot.corner, turn + foot.flat, 2.0 * turn - rise},
                         {foot.bow - foot.x, 0.0, foot.bow, 2.0 * turn - rise, 2.0 * turn}};
  std::vector<gp_Pnt>        around = {gp_Pnt(foot.x, 0.0, 0.0)};
  NCollection_Array1<double> uknots(1, 6);
  NCollection_Array1<int>    umults(1, 6);
  uknots(1) = 0.0;
  umults(1) = 4;
  for (int i = 0; i < 5; ++i) {
    const Arc&   arc    = arcs[i];
    const double handle = 4.0 / 3.0 * std::tan((arc.to - arc.from) / 4.0) * arc.radius;
    const auto   at     = [&arc](double angle, double along) {
      return gp_Pnt(arc.x + arc.radius * std::cos(angle) - along * std::sin(angle),
                    arc.y + arc.radius * std::sin(angle) + along * std::cos(angle), 0.0);
    };
    around.push_back(at(arc.from, handle));
    around.push_back(at(arc.to, -handle));
    around.push_back(i == 4 ? gp_Pnt(-foot.x, 0.0, 0.0) : at(arc.to, 0.0));
    uknots(i + 2) = uknots(i + 1) + 3.0 * handle;
    umults(i + 2) = i == 4 ? 4 : 2;
  }
  // (Joined C1: the points between the pieces are no poles.)
  std::vector<gp_Pnt> poles;
  for (int i = 0; i < static_cast<int>(around.size()); ++i) {
    if (i == 0 || i + 1 == static_cast<int>(around.size()) || i % 3 != 0) {
      poles.push_back(around[i]);
    }
  }
  const int                  nu = static_cast<int>(poles.size()), nv = static_cast<int>(levels.size());
  NCollection_Array2<gp_Pnt> net(1, nu, 1, nv);
  for (int i = 1; i <= nu; ++i) {
    for (int j = 1; j <= nv; ++j) {
      const Level& level = levels[j - 1];
      net(i, j)          = gp_Pnt(side * poles[i - 1].X() * level.x, side * poles[i - 1].Y() * level.y, level.z);
    }
  }
  NCollection_Array1<double> vknots(1, 2);
  NCollection_Array1<int>    vmults(1, 2);
  vknots(1) = 0.0;
  vknots(2) = 1.0;
  vmults(1) = vmults(2) = nv;
  const occ::handle<Geom_BSplineSurface> surface = new Geom_BSplineSurface(net, uknots, vknots, umults, vmults, 3, nv - 1);
  return BRepBuilderAPI_MakeFace(surface, Precision::Confusion()).Face();
}

// The plane face over the edges of `shell` at height z.
TopoDS_Face cap(const TopoDS_Shape& shell, double z) {
  NCollection_List<TopoDS_Shape> edges;
  for (const TopoDS_Edge& edge : port::edges_where(shell, [z](const gp_Pnt& p) { return std::abs(p.Z() - z) < 1e-6; })) {
    edges.Append(edge);
  }
  BRepBuilderAPI_MakeWire wire;
  wire.Add(edges);
  return BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
}

TopoDS_Shape body_on(const Foot& foot, const std::vector<Level>& levels) {
  BRepBuilderAPI_Sewing sides(1e-6);
  sides.Add(half_side(foot, 1.0, levels));
  sides.Add(half_side(foot, -1.0, levels));
  sides.Perform();
  const TopoDS_Shape    open = sides.SewedShape();
  BRepBuilderAPI_Sewing whole(1e-6);
  whole.Add(open);
  whole.Add(cap(open, 0.0));
  whole.Add(cap(open, levels.back().z));
  whole.Perform();
  const TopoDS_Shape    closed = whole.SewedShape();
  const TopExp_Explorer shell(closed, TopAbs_SHELL);
  if (!shell.More()) {
    return TopoDS_Shape();
  }
  TopoDS_Solid solid = BRepBuilderAPI_MakeSolid(TopoDS::Shell(shell.Current())).Solid();
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

// How often the blend's surface turns: along both its contacts by the tangent,
// in its middle by the normal. A blend's sections run across U, the edge
// along V.
int turns_of(const occ::handle<Geom_Surface>& surface) {
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  surface->Bounds(u0, u1, v0, v1);
  constexpr int kSteps = 16000; // under a hundredth of a millimetre along the longest half
  int           turns  = 0;
  for (int side = 0; side < 3; ++side) {
    const double u = side == 0 ? u0 : side == 1 ? u1 : 0.5 * (u0 + u1);
    gp_Vec       before;
    for (int i = 0; i <= kSteps; ++i) {
      gp_Pnt p;
      gp_Vec du, dv;
      surface->D1(u, v0 + (v1 - v0) * i / kSteps, p, du, dv);
      const gp_Vec now = side == 2 ? du.Crossed(dv) : dv;
      if (i > 0 && now.Dot(before) <= 0.0) {
        ++turns;
      }
      before = now;
    }
  }
  return turns;
}

// The foot's blends (rounding or chamfer): valid, one on each half, and
// neither turning back.
bool runs_one_way(const char* what, const TopoDS_Shape& body, const TopoDS_Shape& blended, double height) {
  if (!port::valid(body) || !port::valid(blended)) {
    std::printf("%s: body %s, blended %s\n", what, port::valid(body) ? "valid" : "not valid",
                port::valid(blended) ? "valid" : "not valid");
    return false;
  }
  int blends = 0, turns = 0;
  for (TopExp_Explorer f(blended, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    double             low = 1e9, high = -1e9;
    for (TopExp_Explorer v(face, TopAbs_VERTEX); v.More(); v.Next()) {
      const double z = BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Z();
      low            = std::min(low, z);
      high           = std::max(high, z);
    }
    if (low < 1e-3 && high > 1e-3 && high < height) {
      ++blends;
      turns += turns_of(BRep_Tool::Surface(face));
    }
  }
  std::printf("%s: valid, %d blends, %d turns, volume %.3f\n", what, blends, turns, port::volume_of(blended));
  return blends == 2 && turns == 0;
}

std::vector<TopoDS_Edge> foot_of(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z()) < 1e-6; });
}

constexpr Foot kFoot = {38.0, 31.5, 6.5, 38000.0, 0.001};

void test_foot_of_a_loft_rounded_one_way() {
  const TopoDS_Shape             body = body_on(kFoot, kRails);
  const std::vector<TopoDS_Edge> foot = foot_of(body);
  CHECK(foot.size() == 2);
  CHECK(runs_one_way("loft, rounded 5", body, port::rounded(body, {foot.at(0)}, 5.0), 20.0));
}

void test_foot_of_upright_walls_rounded_one_way() {
  const TopoDS_Shape             body = body_on(kFoot, kUpright);
  const std::vector<TopoDS_Edge> foot = foot_of(body);
  CHECK(foot.size() == 2);
  CHECK(runs_one_way("upright walls, rounded 5", body, port::rounded(body, {foot.at(0)}, 5.0), 20.0));
}

void test_foot_of_a_loft_chamfered_one_way() {
  const TopoDS_Shape             body = body_on(kFoot, kRails);
  const std::vector<TopoDS_Edge> foot = foot_of(body);
  CHECK(foot.size() == 2);
  CHECK(runs_one_way("loft, chamfered 3", body, port::chamfered(body, {foot.at(0)}, 3.0), 20.0));
}

// A foot of 300 x 200 mm with corners of 3 mm: more poles than points, so that
// each half is a curve through all its points. Not built without the patch.
void test_large_foot_with_tight_corners_rounded_one_way() {
  const TopoDS_Shape             body = body_on(Foot{150.0, 100.0, 3.0, 150000.0, 0.001}, kUpright);
  const std::vector<TopoDS_Edge> foot = foot_of(body);
  CHECK(foot.size() == 2);
  CHECK(runs_one_way("large upright walls, rounded 2", body, port::rounded(body, {foot.at(0)}, 2.0), 20.0));
}

// Within the approximation's tolerance beside its ends, and a little outside.
void test_foot_on_either_side_of_the_limit() {
  for (const Foot& size : {Foot{38.0, 31.5, 7.0, 38000.0, 0.001}, Foot{60.0, 30.0, 9.0, 60000.0, 0.001}}) {
    const TopoDS_Shape             body = body_on(size, kRails);
    const std::vector<TopoDS_Edge> foot = foot_of(body);
    CHECK(foot.size() == 2);
    CHECK(runs_one_way(size.corner < 8.0 ? "loft, corners 7" : "loft, corners 9", body,
                       port::rounded(body, {foot.at(0)}, 5.0), 20.0));
  }
}

// The guide goes on along an edge of the foot's cut that ends in a hook: 1 rad
// off within the last hundredth of a millimetre, and 0.0011 mm from the
// approximation, which is more than its tolerance. Made to follow the hook, the
// guide gave a smaller one's rounding (geometry.port.7273) a face whose wire
// crosses itself.
void test_a_hook_at_a_cut_edges_end_is_passed_over() {
  namespace foot = port::foot;
  foot::check_end(foot::kTwo, foot::Arcs::Forwards, foot::Cut::TwoPieces, 2e-3);
  foot::check_end(foot::kTwo, foot::Arcs::Back, foot::Cut::TwoPieces, 2e-3);
}

} // namespace

MITCAD_PORT_TEST("7413", test_foot_of_a_loft_rounded_one_way);
MITCAD_PORT_TEST("7413", test_foot_of_upright_walls_rounded_one_way);
MITCAD_PORT_TEST("7413", test_foot_of_a_loft_chamfered_one_way);
MITCAD_PORT_TEST("7413", test_foot_on_either_side_of_the_limit);
MITCAD_PORT_TEST("7413", test_large_foot_with_tight_corners_rounded_one_way);
MITCAD_PORT_TEST("7413", test_a_hook_at_a_cut_edges_end_is_passed_over);
