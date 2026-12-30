// SPDX-License-Identifier: MIT
// Port patch 7330 (mitcad#7330): the wall of a ruled loft whose faces go on
// smoothly in each other, open at its ends.
//
// Lofts in eight faces, 18 high, from a rectangle with round corners (64 x 26,
// radius 4): up to a circle of radius 19.05 whose pieces run in the same
// proportion to the rectangle's sides (the reported case), and up to turned
// copies of the rectangle's own outline, 1.3 to 0.15 times as large. Both
// flat ends are taken away and the rest is offset, with the arc and the sharp
// join. For the patch's two limits (mitcad#7724): lofts on both sides of the
// tenth a face is run on to, one of an outline so round that its wall needs a
// face far past the end, the reported loft ten times as large, and the rule
// for a curve's parameters itself on both sides of its distance.
// The offset of a seam has to run past an end to reach its plane. There each
// face was extended at a rate of its own, so that two smooth faces were no
// longer tangent along the seam, their offsets came apart, and the seam's curve
// on the second face ended where the loft did or did not reach the end's plane.
//
// The volumes expected are those of the OCCT lab, integrated to 1e-6 and within
// 5e-4 of the walls' meshes there; here the mesh is measured.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_Mode.hxx>
#include <BRepOffset_Tool.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kX = 28.0; // the corners' centres
constexpr double kY = 9.0;
constexpr double kCorner = 4.0;

// A rectangle with round corners: the corners' centres and their radius.
struct Rounded {
  double x;
  double y;
  double corner;
};
constexpr Rounded kLong = {kX, kY, kCorner};
constexpr Rounded kNearlyRound = {2.0, 1.0, 14.0};
constexpr double kHeight = 18.0;

// A circle's arc as a rational quadratic.
TopoDS_Edge arc(double x, double y, double z, double radius, double from, double to) {
  const double half = 0.5 * (to - from);
  const double middle = 0.5 * (from + to);
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles(1) = gp_Pnt(x + radius * std::cos(from), y + radius * std::sin(from), z);
  poles(2) = gp_Pnt(x + radius * std::cos(middle) / std::cos(half), y + radius * std::sin(middle) / std::cos(half), z);
  poles(3) = gp_Pnt(x + radius * std::cos(to), y + radius * std::sin(to), z);
  NCollection_Array1<double> weights(1, 3);
  weights(1) = weights(3) = 1.0;
  weights(2) = std::cos(half);
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> mults(1, 2);
  mults(1) = mults(2) = 3;
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, weights, knots, mults, 2);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

TopoDS_Wire outline(double scale, double z, double degrees = 0.0, const Rounded& form = kLong) {
  const double x = scale * form.x;
  const double y = scale * form.y;
  const double r = scale * form.corner;
  BRepBuilderAPI_MakeWire wire;
  wire.Add(arc(x, -y, z, r, -kPi / 2.0, 0.0));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(x + r, -y, z), gp_Pnt(x + r, y, z)).Edge());
  wire.Add(arc(x, y, z, r, 0.0, kPi / 2.0));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(x, y + r, z), gp_Pnt(-x, y + r, z)).Edge());
  wire.Add(arc(-x, y, z, r, kPi / 2.0, kPi));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-x - r, y, z), gp_Pnt(-x - r, -y, z)).Edge());
  wire.Add(arc(-x, -y, z, r, kPi, 1.5 * kPi));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-x, -y - r, z), gp_Pnt(x, -y - r, z)).Edge());
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), degrees * kPi / 180.0);
  return TopoDS::Wire(BRepBuilderAPI_Transform(wire.Wire(), turn, true).Shape());
}

// The circle in eight pieces, each running at its ends at one proportion of the
// speed of the outline's piece below it (a rational quadratic arc's is twice
// its radius times the sine of half its angle).
TopoDS_Wire circle(double radius, double z) {
  const double long_side = 2.0 * kX;
  const double short_side = 2.0 * kY;
  const double corner = kCorner * std::sqrt(2.0);
  double low = 0.0;
  double high = 1.0 / long_side;
  for (int i = 0; i < 60; ++i) {
    const double c = 0.5 * (low + high);
    const double sum = std::asin(long_side * c) + std::asin(short_side * c) + 2.0 * std::asin(corner * c);
    (sum > kPi / 2.0 ? high : low) = c;
  }
  const double half_long = std::asin(long_side * low);
  const double half_short = std::asin(short_side * low);
  const double half_corner = std::asin(corner * low);
  BRepBuilderAPI_MakeWire wire;
  double at = -half_short - 2.0 * half_corner;
  for (const double half :
       {half_corner, half_short, half_corner, half_long, half_corner, half_short, half_corner, half_long}) {
    wire.Add(arc(0.0, 0.0, z, radius, at, at + 2.0 * half));
    at += 2.0 * half;
  }
  return wire.Wire();
}

double mesh_volume(const TopoDS_Shape& shape, double size) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, true, false).Shape();
  const BRepMesh_IncrementalMesh mesh(copy, 0.005 * size, false, 5.0 * kPi / 180.0);
  GProp_GProps props;
  BRepGProp::VolumeProperties(copy, props, false, false, true);
  return props.Mass();
}

struct Wall {
  double offset; // inside where negative
  double volume;
};

// How many faces of the loft are run on past both ends as they are all the way
// (still of degree 1 along the rulings): where a tenth is reached, the kernel's
// own extension goes the rest, at a higher degree.
int faces_run_on_whole(const TopoDS_Shape& body) {
  int whole = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    if (occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(face)).IsNull()) {
      continue;
    }
    TopoDS_Face longer;
    BRepOffset_Tool::EnLargeFace(face, longer, true, false, true, true, true, 1, -1.0, -1.0, -1.0, -1.0, 1, 1, 0.0,
                                 true);
    const occ::handle<Geom_BSplineSurface> surface = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(longer));
    CHECK(!surface.IsNull());
    whole += !surface.IsNull() && surface->VDegree() == 1 ? 1 : 0;
  }
  return whole;
}

// `size`: how many times as large as the reported loft, for the mesh.
// Returns the loft.
TopoDS_Shape check_walls(const char* what, const TopoDS_Wire& foot, const TopoDS_Wire& end,
                         const std::vector<Wall>& walls, double size = 1.0,
                         const std::vector<GeomAbs_JoinType>& joins = {GeomAbs_Arc, GeomAbs_Intersection}) {
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(foot);
  loft.AddWire(end);
  loft.Build();
  CHECK(loft.IsDone());
  if (!loft.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape body = loft.Shape();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 10);
  NCollection_List<TopoDS_Shape> open;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    if (box.CornerMax().Z() - box.CornerMin().Z() < 0.1) {
      open.Append(f.Current());
    }
  }
  CHECK(open.Extent() == 2);
  for (const GeomAbs_JoinType join : joins) {
    for (const Wall& wall : walls) {
      TopoDS_Shape made;
      try {
        OCC_CATCH_SIGNALS
        BRepOffsetAPI_MakeThickSolid maker;
        maker.MakeThickSolidByJoin(body, open, wall.offset, 1.0e-6, BRepOffset_Skin, false, false, join);
        if (maker.IsDone()) {
          made = maker.Shape();
        }
      } catch (const Standard_Failure& failure) {
        std::printf("%s wall %g: %s\n", what, wall.offset, failure.what());
      }
      CHECK(!made.IsNull());
      if (made.IsNull()) {
        continue;
      }
      const double volume = mesh_volume(made, size);
      const double widest = port::max_tolerance(made);
      std::printf("%s, %s join, wall %g: valid %d, faces %d, widest %.2g, volume %.2f of %.2f\n", what,
                  join == GeomAbs_Arc ? "arc" : "sharp", wall.offset, port::valid(made) ? 1 : 0,
                  port::count_of(made, TopAbs_FACE), widest, volume, wall.volume);
      CHECK(port::valid(made));
      // The loft's eight faces, their offsets and the two ends.
      CHECK(port::count_of(made, TopAbs_FACE) == 18);
      // (0.0022 at most; without the patch the arc joins had 0.018 to 0.9)
      CHECK(widest < 5.0e-3);
      CHECK(std::abs(volume - wall.volume) < 1.0e-3 * wall.volume);
      CHECK(port::valid(body));
    }
  }
  return body;
}

void test_wall_of_a_loft_to_a_circle_open_at_both_ends() {
  check_walls("to a circle", outline(1.0, 2.0), circle(19.05, 2.0 + kHeight),
              {{-1.0, 2747.4}, {-2.0, 5345.3}, {1.0, 2898.1}});
}

void test_wall_of_a_loft_to_its_outline_turned() {
  check_walls("to itself turned", outline(1.0, 2.0), outline(1.3, 2.0 + kHeight, -20.0),
              {{-1.0, 3841.2}, {-2.0, 7530.0}});
}

// Up to a small end the rulings run together, towards a crossing past it: there
// a face is run on as it is only until its poles' distances are a tenth of what
// they are at the end. The length asked for takes the loft to 0.22 of its
// outline to 0.101 to 0.152 of them, the one to 0.21 to 0.045 to 0.100. (Where
// that went for one face and not for the next, the sharp wall of the loft to
// 0.15 was lost.)
void test_wall_of_a_loft_narrowing_to_its_open_end() {
  const TopoDS_Shape inside =
      check_walls("to 0.22 of itself turned", outline(1.0, 2.0), outline(0.22, 2.0 + kHeight, 15.0), {{-0.2, 498.6}});
  CHECK(faces_run_on_whole(inside) == 8);
  const TopoDS_Shape outside =
      check_walls("to 0.21 of itself turned", outline(1.0, 2.0), outline(0.21, 2.0 + kHeight, 15.0), {{-0.2, 497.0}});
  CHECK(faces_run_on_whole(outside) < 8);
  check_walls("to 0.15 of itself turned", outline(1.0, 2.0), outline(0.15, 2.0 + kHeight, 15.0), {{-0.2, 487.0}});
}

// What the tenth is for: the wall reaches the end's plane from a place past the
// end, the farther the more the rulings lean. Of this loft, 5 high from a nearly
// round outline to 0.15 of it, it needs a face to 0.43 of what it is at the end;
// left to the kernel's extension from 0.9 on, there was no sharp wall.
void test_wall_that_needs_a_face_far_past_its_end() {
  check_walls("nearly round, to 0.15", outline(1.0, 2.0, 0.0, kNearlyRound), outline(0.15, 7.0, 10.0, kNearlyRound),
              {{-0.538, 406.3}});
}

// The seam's curve lies on its edge as near on a loft ten times as large; its
// parameters, an approximation, come out ten times less exact. Judged by these
// it was left as it was, and the wall had edges 0.012 wide.
void test_wall_of_a_large_loft_to_a_circle() {
  check_walls("to a circle, ten times as large", outline(10.0, 2.0), circle(190.5, 2.0 + 10.0 * kHeight),
              {{-10.0, 2747450.0}}, 10.0, {GeomAbs_Intersection});
}

// A curve gets the edge's parameters where all of its points lie on the edge,
// within twice the tolerance, and is left as it is where one does not.
void test_parameters_of_a_curve_on_and_off_its_edge() {
  const double tolerance = 1.0e-4;
  const occ::handle<Geom_Surface> plane = new Geom_Plane(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  NCollection_Array1<gp_Pnt2d> poles(1, 3);
  poles(1) = gp_Pnt2d(0.0, 0.0);
  poles(2) = gp_Pnt2d(4.0, 0.0); // (5 would run at the edge's own rate)
  poles(3) = gp_Pnt2d(10.0, 0.0);
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 10.0;
  NCollection_Array1<int> mults(1, 2);
  mults(1) = mults(2) = 3;
  const occ::handle<Geom2d_Curve> uneven = new Geom2d_BSplineCurve(poles, knots, mults, 2);
  for (const double off : {1.9 * tolerance, 2.1 * tolerance}) {
    const occ::handle<Geom_Curve> edge = new Geom_Line(gp_Pnt(0.0, 0.0, off), gp_Dir(1.0, 0.0, 0.0));
    double apart = 0.0;
    const occ::handle<Geom2d_Curve> made =
        BRepOffset_Tool::AtParametersOf(edge, 0.0, 10.0, plane, uneven, tolerance, apart);
    std::printf("a curve %.3g off its edge: %s, then %.3g apart\n", off, made == uneven ? "left" : "re-timed", apart);
    if (off < 2.0 * tolerance) {
      CHECK(made != uneven);
      CHECK(apart < 1.1 * off);
    } else {
      CHECK(made == uneven);
      CHECK(apart > 0.4); // half a unit at the middle, as before
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7330", test_wall_of_a_loft_to_a_circle_open_at_both_ends);
MITCAD_PORT_TEST("7330", test_wall_of_a_loft_to_its_outline_turned);
MITCAD_PORT_TEST("7330", test_wall_of_a_loft_narrowing_to_its_open_end);
MITCAD_PORT_TEST("7330", test_wall_that_needs_a_face_far_past_its_end);
MITCAD_PORT_TEST("7330", test_wall_of_a_large_loft_to_a_circle);
MITCAD_PORT_TEST("7330", test_parameters_of_a_curve_on_and_off_its_edge);
