// SPDX-License-Identifier: MIT
// Port patch 5660: the rounding over slot mouths (port patch 1210,
// BRepFilletAPI_MakeFillet::BuildOverSlotMouths) cuts what lies past each
// blend's end in the slab through a mouth with the blend's own surface (a
// copy of it where the surface is periodic, prolonged past the contact
// away from the top only), so that the pieces it leaves in the slab lie on
// the blend's surface and go on from its face as one surface. Before, the
// tool was the blend's surface prolonged by GeomLib::ExtendSurfByLength
// both along and across (a torus approximated by a B-spline of its own
// first), and the pieces were faces of a B-spline surface of their own
// beside each blend, which a merge of faces on one surface left apart: a
// reported design's outer rim rounding had two strips of 0.57 mm2 at each
// mouth where the file has none (mitcad#5660).
//
// The lip of patch 1210's test: a disk of radius 93.5 from z = 300.33 to
// the top z = 307.5, its lower outer edge rounded with 5, and eight fins
// 1.5 thick standing out 1.5 from the wall, from z = 301.5 up, each one's
// top a cylinder of radius 0.75 whose crest lies on the top's height. The
// rim's eight arcs rounded with 2.5 (tori): built, valid, one solid; no
// face reaching the top lies on a B-spline surface (the pieces past the
// blends lie on copies of the blends' tori: 24 tori of tube radius 2.5
// reach the top, the eight blends and two pieces at each mouth); and with
// the faces on one surface merged (ShapeUpgrade_UnifySameDomain), at least
// as many of those faces as there are mouths are gone (OCCT lab: 9 left,
// 15 of the 16 pieces joined with their blends; 8, every piece joined, since
// the merge joins the pieces of one torus whatever their 2D curves' error,
// the third patch of 6423). Without the
// patch the pieces lie on B-spline surfaces of their own and none joins.

#include <cmath>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRim     = 93.5;   // the lip's radius
constexpr double kTop     = 307.5;  // its top
constexpr double kBottom  = 300.33; // its underside
constexpr double kUnder   = 5.0;    // the rounding of its lower outer edge
constexpr double kRho     = 0.75;   // the fins' tops' radius, their half thickness
constexpr double kOut     = 1.5;    // how far a fin stands out of the wall
constexpr double kFinFoot = 301.5;  // the fins' bottom
constexpr double kRound   = 2.5;    // the rim's rounding
constexpr int    kFins    = 8;

// The lip with its fins (as patch 1210's test builds it).
TopoDS_Shape lip_with_fins() {
  const TopoDS_Shape disk =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, kBottom), gp_Dir(0, 0, 1)), kRim, kTop - kBottom).Shape();
  const std::vector<TopoDS_Edge> foot = port::edges_where(disk, [](const gp_Pnt& m) {
    return std::abs(m.Z() - kBottom) < 1e-7 && std::hypot(m.X(), m.Y()) > kRim - 1e-6;
  });
  TopoDS_Shape body = port::rounded(disk, foot, kUnder);
  CHECK(port::valid(body));
  const double            axis = kTop - kRho, x0 = kRim - 3.0;
  BRepBuilderAPI_MakeWire profile;
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(x0, -kRho, kFinFoot), gp_Pnt(x0, kRho, kFinFoot)).Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(x0, kRho, kFinFoot), gp_Pnt(x0, kRho, axis)).Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(
                GC_MakeArcOfCircle(gp_Pnt(x0, kRho, axis), gp_Pnt(x0, 0, kTop), gp_Pnt(x0, -kRho, axis)).Value())
                .Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(x0, -kRho, axis), gp_Pnt(x0, -kRho, kFinFoot)).Edge());
  const TopoDS_Shape prism =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire(), true).Face(), gp_Vec(3.0 + kOut, 0, 0)).Shape();
  const TopoDS_Shape wall = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 280), gp_Dir(0, 0, 1)), kRim, 40).Shape();
  const TopoDS_Shape fin  = BRepAlgoAPI_Cut(prism, wall).Shape();
  for (int k = 0; k < kFins; ++k) {
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 2.0 * test::kPi * k / kFins);
    body = BRepAlgoAPI_Fuse(body, BRepBuilderAPI_Transform(fin, turn, true).Shape()).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(body, true, true, true);
  unify.Build();
  return unify.Shape();
}

// The faces of shape reaching within 0.5 of the top, by their surface's
// kind: B-spline ones, and tori of tube radius kRound.
struct AtTheTop {
  int splines = 0;
  int tori    = 0;
};

AtTheTop faces_at_the_top(const TopoDS_Shape& shape) {
  AtTheTop out;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    Bnd_Box            box;
    BRepBndLib::AddOptimal(face, box, false, false);
    double x0, y0, z0, x1, y1, z1;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z1 < kTop - 0.5) {
      continue;
    }
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() == GeomAbs_BSplineSurface) {
      ++out.splines;
    } else if (surface.GetType() == GeomAbs_Torus && std::abs(surface.Torus().MinorRadius() - kRound) < 1e-7) {
      ++out.tori;
    }
  }
  return out;
}

void test_slot_mouth_pieces_on_the_blends_own_surface() {
  const TopoDS_Shape body = lip_with_fins();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> rim = port::edges_where(body, [](const gp_Pnt& m) {
    return std::abs(m.Z() - kTop) < 1e-6 && std::abs(std::hypot(m.X(), m.Y()) - kRim) < 1e-6;
  });
  CHECK(static_cast<int>(rim.size()) == kFins);
  const TopoDS_Shape result = port::rounded(body, rim, kRound);
  CHECK(port::valid(result));
  if (!port::valid(result)) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  const AtTheTop rounded = faces_at_the_top(result);
  CHECK(rounded.splines == 0);
  CHECK(rounded.tori > kFins);
  ShapeUpgrade_UnifySameDomain unify(result, true, true, true);
  unify.Build();
  CHECK(port::valid(unify.Shape()));
  const AtTheTop merged = faces_at_the_top(unify.Shape());
  CHECK(merged.splines == 0);
  CHECK(merged.tori >= kFins);
  CHECK(rounded.tori - merged.tori >= kFins);
}

} // namespace

MITCAD_PORT_TEST("5660", test_slot_mouth_pieces_on_the_blends_own_surface);
