// SPDX-License-Identifier: MIT
// A concave rounding along an acute corner whose edge turns towards the ball
// (mitcad#1396), with OCCT's fillet alone. A plate and a rail standing on it,
// the rail's foot rounded with 2, run into an end wall standing at 45 degrees
// to the rail; the wall's foot along the plate, the rail's foot rounding and
// the rail's side is rounded with R. The rounding's edge on the wall turns
// round the foot rounding (an ellipse whose radius of curvature is 1.41 at
// the rail's side), while the ball, in the acute corner, lies 2.6 R from it:
// the walk's sections, square to the edge, turned back past the ball, and the
// walk over the foot rounding failed at once (the port's patch 1440 walks it
// along the balls' centres, third_party/vcpkg-ports).
//
// The blend over the foot rounding is the rolling ball's: every point of it
// lies R from the path of the ball's centre (the wall's offset plane cut by
// the foot rounding's axis cylinder of radius 2 - R), at radii 1, 1.5 and
// 1.9.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GC_MakeSegment.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using EdgeFaces = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// The plate (0 <= x <= 26.5, 0 <= z <= 3) and the rail on it (23.5 <= x <=
// 26.5, up to z = 43), the rail's foot rounded with 2 (its axis x = 21.5, z
// = 5), run along y into the end wall y >= x + kWall.
constexpr double kPlate = 3.0;
constexpr double kRailIn = 23.5;
constexpr double kRailOut = 26.5;
constexpr double kFoot = 2.0;
constexpr double kTop = 43.0;
constexpr double kWall = 117.272078;
constexpr double kAxisX = kRailIn - kFoot;
constexpr double kAxisZ = kPlate + kFoot;

TopoDS_Edge segment(const gp_Pnt& a, const gp_Pnt& b) {
  return BRepBuilderAPI_MakeEdge(GC_MakeSegment(a, b).Value()).Edge();
}

TopoDS_Shape body() {
  // The cross-section in the plane y = 0, extruded along y.
  const double            s = std::sqrt(0.5);
  const gp_Pnt            p0(0., 0., 0.), p1(kRailOut, 0., 0.), p2(kRailOut, 0., kTop), p3(kRailIn, 0., kTop);
  const gp_Pnt            p4(kRailIn, 0., kAxisZ), p5(kAxisX, 0., kPlate), p6(0., 0., kPlate);
  const gp_Pnt            pm(kAxisX + kFoot * s, 0., kAxisZ - kFoot * s);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(segment(p0, p1));
  wire.Add(segment(p1, p2));
  wire.Add(segment(p2, p3));
  wire.Add(segment(p3, p4));
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(p4, pm, p5).Value()).Edge());
  wire.Add(segment(p5, p6));
  wire.Add(segment(p6, p0));
  const TopoDS_Face  section = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape rail    = BRepPrimAPI_MakePrism(section, gp_Vec(0., 160., 0.)).Shape();
  // The end wall: above the plane y = x + kWall over the plate and the rail.
  BRepBuilderAPI_MakePolygon plan;
  plan.Add(gp_Pnt(0., kWall, 0.));
  plan.Add(gp_Pnt(kRailOut, kWall + kRailOut, 0.));
  plan.Add(gp_Pnt(kRailOut, kWall + 60., 0.));
  plan.Add(gp_Pnt(0., kWall + 60., 0.));
  plan.Close();
  const TopoDS_Face  foot = BRepBuilderAPI_MakeFace(plan.Wire(), true).Face();
  const TopoDS_Shape wall = BRepPrimAPI_MakePrism(foot, gp_Vec(0., 0., kTop)).Shape();
  BRepAlgoAPI_Fuse   fuse(rail, wall);
  if (!fuse.IsDone()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape(), true, true, false);
  unify.Build();
  return unify.Shape();
}

// The edges of the wall (the plane x - y + kWall = 0) with the plate's top,
// the foot rounding and the rail's inner side.
std::vector<TopoDS_Edge> chain_edges(const TopoDS_Shape& shape) {
  EdgeFaces map;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, map);
  std::vector<TopoDS_Edge> out;
  for (int i = 1; i <= map.Extent(); ++i) {
    if (map(i).Extent() != 2) {
      continue;
    }
    bool wall = false, other = false;
    for (NCollection_List<TopoDS_Shape>::Iterator it(map(i)); it.More(); it.Next()) {
      const BRepAdaptor_Surface s(TopoDS::Face(it.Value()), false);
      if (s.GetType() == GeomAbs_Plane) {
        const gp_Pln p = s.Plane();
        const gp_Dir n = p.Axis().Direction();
        if (std::abs(std::abs(n.X()) - std::sqrt(0.5)) < 1e-9 && std::abs(n.Z()) < 1e-9) {
          wall = true;
        } else if (std::abs(std::abs(n.Z()) - 1.) < 1e-9 && std::abs(p.Location().Z() - kPlate) < 1e-9) {
          other = true;
        } else if (std::abs(std::abs(n.X()) - 1.) < 1e-9 && std::abs(p.Location().X() - kRailIn) < 1e-9) {
          other = true;
        }
      } else if (s.GetType() == GeomAbs_Cylinder && std::abs(s.Cylinder().Radius() - kFoot) < 1e-9) {
        other = true;
      }
    }
    if (wall && other) {
      out.push_back(TopoDS::Edge(map.FindKey(i)));
    }
  }
  return out;
}

// The fillet of the edges with one radius, as MitCad's dressup calls it.
TopoDS_Shape round_edges(const TopoDS_Shape& shape, const std::vector<TopoDS_Edge>& edges, double radius) {
  BRepFilletAPI_MakeFillet                               fillet(shape);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (const TopoDS_Edge& e : edges) {
    selected.Add(e);
  }
  fillet.StopChainsAtTurns(selected);
  for (const TopoDS_Edge& e : edges) {
    if (fillet.Contour(e) == 0) {
      fillet.Add(radius, e);
    }
  }
  fillet.CarryChainsAcrossNotches();
  try {
    fillet.Build();
  } catch (const Standard_Failure& failure) {
    std::printf("the rounding threw: %s\n", failure.what());
    return TopoDS_Shape();
  }
  if (!fillet.IsDone()) {
    std::printf("the rounding failed: %d faulty contours\n", fillet.NbFaultyContours());
    return TopoDS_Shape();
  }
  return fillet.Shape();
}

// Whether every edge bounds two faces (a seam its face twice).
bool closed(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> uses;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopAbs_Orientation o = e.Current().Orientation();
      if (BRep_Tool::Degenerated(TopoDS::Edge(e.Current())) || o == TopAbs_INTERNAL || o == TopAbs_EXTERNAL) {
        continue;
      }
      const int i = uses.FindIndex(e.Current());
      if (i == 0) {
        uses.Add(e.Current(), 1);
      } else {
        ++uses(i);
      }
    }
  }
  for (int i = 1; i <= uses.Extent(); ++i) {
    if (uses(i) != 2) {
      return false;
    }
  }
  return true;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

// The ball's centre over the foot rounding at angle a (0 at the plate, pi/2
// at the rail's side): 2 - R from the rounding's axis, R off the wall.
gp_Pnt centre(double radius, double a) {
  const double x = kAxisX + (kFoot - radius) * std::sin(a);
  const double z = kAxisZ - (kFoot - radius) * std::cos(a);
  // (R along the wall's normal (1, -1, 0) / sqrt 2 off the wall y = x + kWall.)
  return gp_Pnt(x, x + kWall - radius * std::sqrt(2.), z);
}

// The distance from a point to the path of the ball's centre over the foot
// rounding (and a little past its ends).
double off_centre_path(double radius, const gp_Pnt& p) {
  double best = 1e100;
  int    k    = 0;
  for (int i = 0; i <= 400; ++i) {
    const double d = p.Distance(centre(radius, (-0.05 + 1.1 * i / 400.) * kPi / 2.));
    if (d < best) {
      best = d;
      k    = i;
    }
  }
  double a = (-0.05 + 1.1 * (k - 1) / 400.) * kPi / 2., b = (-0.05 + 1.1 * (k + 1) / 400.) * kPi / 2.;
  for (int it = 0; it < 100; ++it) {
    const double c1 = b - 0.618034 * (b - a), c2 = a + 0.618034 * (b - a);
    if (p.Distance(centre(radius, c1)) < p.Distance(centre(radius, c2))) {
      b = c2;
    } else {
      a = c1;
    }
  }
  return p.Distance(centre(radius, 0.5 * (a + b)));
}

void check_radius(const TopoDS_Shape& shape, double radius) {
  const std::vector<TopoDS_Edge> edges = chain_edges(shape);
  CHECK(edges.size() == 3);
  const TopoDS_Shape result = round_edges(shape, edges, radius);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(BRepCheck_Analyzer(result).IsValid());
  CHECK(closed(result));
  CHECK(volume_of(result) > volume_of(shape));
  // The blend over the foot rounding: its points R from the centre's path.
  int    walked = 0;
  double worst  = 0.;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face         face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface s(face);
    if (s.GetType() != GeomAbs_BSplineSurface) {
      continue;
    }
    ++walked;
    double u0 = 0., u1 = 0., v0 = 0., v1 = 0.;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (int i = 0; i <= 10; ++i) {
      for (int j = 0; j <= 10; ++j) {
        const gp_Pnt p = s.Value(u0 + (u1 - u0) * i / 10., v0 + (v1 - v0) * j / 10.);
        worst          = std::max(worst, std::abs(off_centre_path(radius, p) - radius));
      }
    }
  }
  std::printf("radius %.2f: %d walked faces, their points off the ball by %.2e mm at most; material added %.6f mm3\n",
              radius,
              walked,
              worst,
              volume_of(result) - volume_of(shape));
  CHECK(walked >= 1);
  CHECK(worst <= 1e-4);
}

void test_rounding_round_the_foot() {
  const TopoDS_Shape shape = body();
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  for (const double radius : {1.0, 1.5, 1.9}) {
    check_radius(shape, radius);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_acute_turn) {
  test::guarded("test_rounding_round_the_foot", test::test_rounding_round_the_foot);
  if (test::failures == 0) {
    std::puts("test_fillet_acute_turn: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
