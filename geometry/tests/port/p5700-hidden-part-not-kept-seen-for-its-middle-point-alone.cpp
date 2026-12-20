// SPDX-License-Identifier: MIT
// Port patch 5700 (mitcad#5700): OCCT's exact hidden-line removal keeps a
// hidden part of an edge seen only when its middle point and the points a
// quarter of the way in from its ends all lie outside the hiding face.
//
// A drawing's end view of a reported valve body drew the round body's
// outline seen inside the hexagon flange in front of it, from where it
// crosses each upper slanted side of the hexagon up to the top flat, which
// it meets almost tangentially. The test rebuilds that view with OCCT
// alone: a hexagon prism (corners 10 from its axis on x, flats at the top
// and bottom) in front of a cylinder along the view or a ball, both round
// (0, -3), the outline's top 3e-8 above the top flat (less than the 2D
// intersections' tolerance, 1e-7). The intersector meets the flat at one
// touching point, no crossing, so the part of the outline under the hexagon
// ran from one slanted side to the other, its middle at the top just
// outside the flat; HLRBRep_Hider checked that middle point alone and kept
// the whole part seen. Expected: no point of a seen line more than 0.05
// inside the hexagon, and the outline's part inside it among the hidden
// lines.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Tool.hxx>
#include <HLRAlgo_Projector.hxx>
#include <HLRBRep_Algo.hxx>
#include <HLRBRep_HLRToShape.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kCorner = 10.0;
constexpr double kDrop = 3.0;
constexpr double kGap = 3e-8;

double flat() { return kCorner * std::sqrt(3.0) / 2.0; }

// How far (x, y) of the view lies inside the hexagon (negative outside).
double inside(double x, double y) {
  double least = 1e300;
  for (int k = 0; k < 6; ++k) {
    const double a = (30.0 + 60.0 * k) * kPi / 180.0;
    least = std::min(least, flat() - (x * std::cos(a) + y * std::sin(a)));
  }
  return least;
}

TopoDS_Shape hexagon(double z0, double z1) {
  BRepBuilderAPI_MakePolygon polygon;
  for (int k = 0; k < 6; ++k) {
    const double a = 60.0 * k * kPi / 180.0;
    polygon.Add(gp_Pnt(kCorner * std::cos(a), kCorner * std::sin(a), z0));
  }
  polygon.Close();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, z1 - z0)).Shape();
}

struct Lines {
  int seen_inside = 0;   // points of seen lines inside the hexagon
  int hidden_inside = 0; // points of hidden lines on the outline inside it
};

// The points of the lines of `compound` more than 0.05 inside the hexagon;
// with `on_outline`, only those on the outline's circle.
int points_inside(const TopoDS_Shape& compound, bool on_outline) {
  if (compound.IsNull()) {
    return 0;
  }
  const double radius = flat() + kGap + kDrop;
  int count = 0;
  for (TopExp_Explorer it(compound, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    for (int k = 0; k <= 64; ++k) {
      const gp_Pnt p = curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 64);
      if (inside(p.X(), p.Y()) <= 0.05) {
        continue;
      }
      if (on_outline && std::abs(std::hypot(p.X(), p.Y() + kDrop) - radius) > 1e-4) {
        continue;
      }
      ++count;
    }
  }
  return count;
}

// The shapes' lines seen along -z (the eye toward +z).
Lines end_view(const std::vector<TopoDS_Shape>& shapes) {
  occ::handle<HLRBRep_Algo> algo = new HLRBRep_Algo();
  for (const TopoDS_Shape& shape : shapes) {
    algo->Add(shape);
  }
  algo->Projector(HLRAlgo_Projector(gp_Ax2(gp::Origin(), gp::DZ(), gp::DX())));
  algo->Update();
  algo->Hide();
  HLRBRep_HLRToShape out(algo);
  Lines lines;
  for (const TopoDS_Shape& seen : {out.VCompound(), out.OutLineVCompound(), out.Rg1LineVCompound()}) {
    lines.seen_inside += points_inside(seen, false);
  }
  for (const TopoDS_Shape& hidden : {out.HCompound(), out.OutLineHCompound()}) {
    lines.hidden_inside += points_inside(hidden, true);
  }
  return lines;
}

void check(const char* name, const Lines& lines) {
  std::fprintf(stderr, "%s: %d points of seen lines inside the hexagon, %d of hidden outline\n", name,
               lines.seen_inside, lines.hidden_inside);
  CHECK(lines.seen_inside == 0);
  CHECK(lines.hidden_inside > 0);
}

// A cylinder along the view (z -30 to 0) behind the hexagon prism (z -2 to
// 6), the two apart: before the patch the cylinder's rims were drawn seen
// whole, their arc inside the hexagon too.
void test_cylinder_outline_grazing_a_hexagon_flat() {
  const TopoDS_Shape cylinder =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, -kDrop, -30.0), gp::DZ()), flat() + kGap + kDrop, 30.0).Shape();
  check("cylinder behind the hexagon", end_view({hexagon(-2.0, 6.0), cylinder}));
}

// A ball (centre z -14) behind the hexagon prism (z -6 to 6), fused to it:
// before the patch the ball's outline was drawn seen whole.
void test_ball_outline_grazing_a_hexagon_flat() {
  const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(gp_Pnt(0.0, -kDrop, -14.0), flat() + kGap + kDrop).Shape();
  const TopoDS_Shape fused = BRepAlgoAPI_Fuse(hexagon(-6.0, 6.0), ball).Shape();
  check("ball fused to the hexagon", end_view({fused}));
}

} // namespace

MITCAD_PORT_TEST("5700", test_cylinder_outline_grazing_a_hexagon_flat);
MITCAD_PORT_TEST("5700", test_ball_outline_grazing_a_hexagon_flat);
