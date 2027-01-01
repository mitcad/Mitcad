// SPDX-License-Identifier: MIT
// Port patch 7711 (mitcad#7711): the last step of a section line's walk, to
// the border of a face, stays on its own line, also where another line meets
// the border close by.
//
// Two bent tubes of radius 1 (tori bent to 38 mm), all tolerances 4e-6 mm, one
// bent downwards, the other upwards and turned by 45 degrees, touch and cross
// exactly on top and below. The first one is rolled about its axis, so that its
// seam passes the point on top 0.01 mm beside it and crosses both section lines
// there, 0.03 mm apart. The walk along the one ended on the other: Common was
// empty, and Fuse and Cut were not valid, with vertices more than 3 mm wide. At
// 60 degrees it failed too, and at 45 and 30 with the turned tube as a B-spline.
//
// The turned tube's own seam goes through the point below, or is a quarter turn
// round, clear of both points. Two groups of pairs need a later patch beside this
// one (mitcad#8070): the B-spline at 45 degrees with its seam through the point
// (port patch 7527), and all pairs at 60 degrees with the first seam 0.02 mm aside
// (port patch 7632: a line that ends behind that seam was taken for the piece from
// the point to the seam, which was then not walked).
//
// The patch has two limits, and a pair of tubes on each side of both.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Builder.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

const double kPi        = 3.14159265358979323846;
const double kTolerance = 4.0e-6;

TopoDS_Shape result_of(BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object,
                       const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.SetRunParallel(true);
  operation.Build();
  CHECK(operation.IsDone());
  return operation.IsDone() ? operation.Shape() : TopoDS_Shape();
}

// How many edges do not have two faces.
int badly_used_edges(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  std::vector<int> uses(static_cast<std::size_t>(edges.Extent()) + 1, 0);
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      ++uses[static_cast<std::size_t>(edges.FindIndex(edge.Current()))];
    }
  }
  return static_cast<int>(std::count_if(uses.begin() + 1, uses.end(), [](int n) { return n != 2; }));
}

TopoDS_Shape within(const TopoDS_Shape& shape) {
  ShapeFix_ShapeTolerance().SetTolerance(shape, kTolerance);
  return shape;
}

// A tube of radius 1 bent to 38 mm round the axis `round` through (0, 0,
// middle), cut out by a box of 2x by 2y about the origin; its seam is `seam`
// round the tube from the outer side.
TopoDS_Shape bent_tube(double middle, const gp_Dir& round, const gp_Dir& along, double x, double y,
                       double seam) {
  const gp_Ax2       axes(gp_Pnt(0.0, 0.0, middle), round, along);
  const TopoDS_Shape whole = BRepPrimAPI_MakeTorus(axes, 38.0, 1.0, seam, seam + 2.0 * kPi).Shape();
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-x, -y, -3.0), 2.0 * x, 2.0 * y, 6.0).Shape();
  BRepAlgoAPI_Common common;
  return result_of(common, whole, window);
}

// Along x and bent downwards, its seam `aside` mm from the top.
TopoDS_Shape first_tube(double aside) {
  const TopoDS_Shape tube = bent_tube(-38.0, gp::DY(), gp::DX(), 5.0, 2.0, 0.0);
  if (tube.IsNull()) {
    return tube;
  }
  gp_Trsf roll;
  roll.SetRotation(gp_Ax1(gp::Origin(), gp::DX()), aside);
  return BRepBuilderAPI_Transform(tube, roll, true).Shape();
}

// Bent upwards along y, then turned by `degrees` about z; its seam is `seam`
// round the tube from the bottom.
TopoDS_Shape second_tube(double degrees, double seam) {
  const TopoDS_Shape tube = bent_tube(38.0, gp::DX(), gp::DZ(), 2.0, 4.0, seam);
  if (tube.IsNull()) {
    return tube;
  }
  gp_Trsf turn;
  turn.SetRotation(gp::OZ(), degrees * kPi / 180.0);
  return BRepBuilderAPI_Transform(tube, turn, true).Shape();
}

// Common, Fuse and Cut in both orders: valid, every edge of two faces, no wide
// vertex, and volumes that agree with each other and with `in_common` mm3.
void check_pair(const char* what, double degrees, double in_common, const TopoDS_Shape& tube,
                const TopoDS_Shape& other_tube) {
  const TopoDS_Shape one        = within(tube);
  const TopoDS_Shape other      = within(other_tube);
  const double       volumes[2] = {port::volume_of(one), port::volume_of(other)};
  for (const bool reversed : {false, true}) {
    const TopoDS_Shape& first  = reversed ? other : one;
    const TopoDS_Shape& second = reversed ? one : other;
    BRepAlgoAPI_Common  common;
    BRepAlgoAPI_Fuse    fuse;
    BRepAlgoAPI_Cut     cut;
    const TopoDS_Shape  shapes[3] = {result_of(common, first, second), result_of(fuse, first, second),
                                     result_of(cut, first, second)};
    double              held[3]   = {0.0, 0.0, 0.0};
    double              widest    = 0.0;
    for (int i = 0; i < 3; ++i) {
      if (shapes[i].IsNull()) {
        return;
      }
      held[i] = port::volume_of(shapes[i]);
      widest  = std::max(widest, port::max_tolerance(shapes[i]));
      CHECK(port::valid(shapes[i]));
      CHECK(badly_used_edges(shapes[i]) == 0);
    }
    std::printf("%s at %.0f degrees%s: common %.4f, fuse %.4f, cut %.4f, tolerance %.1e\n", what, degrees,
                reversed ? ", reversed" : "", held[0], held[1], held[2], widest);
    CHECK(widest <= 1.0e-4);
    CHECK(std::abs(held[0] - in_common) <= 1.0e-3);
    CHECK(std::abs(held[1] + held[0] - volumes[0] - volumes[1]) <= 2.0e-3);
    CHECK(std::abs(held[2] + held[0] - volumes[reversed ? 1 : 0]) <= 2.0e-3);
  }
}

void test_walk_to_a_seam_that_two_lines_cross_close_by() {
  struct Case {
    bool   spline;    // the turned tube, else a torus
    bool   clear;     // its seam a quarter turn round, else through the point below
    double degrees;   // its turn
    double aside;     // of the other tube's seam from the point on top
    double in_common; // mm3
  };
  const Case cases[] = {
      {false, false, 45.0, 0.01, 7.5354}, {false, false, 60.0, 0.01, 10.6037}, {true, true, 45.0, -0.01, 7.5354},
      {true, true, 30.0, 0.01, 6.1571},   {true, false, 45.0, 0.01, 7.5354},   {false, false, 60.0, 0.02, 10.6037},
      {true, false, 60.0, 0.02, 10.6037}, {false, true, 60.0, 0.02, 10.6037},  {true, true, 60.0, 0.02, 10.6037},
  };
  for (const Case& pair : cases) {
    const TopoDS_Shape first  = first_tube(pair.aside);
    const TopoDS_Shape second = second_tube(pair.degrees, pair.clear ? 0.5 * kPi : 0.0);
    if (first.IsNull() || second.IsNull()) {
      return; // told by result_of
    }
    if (pair.spline) {
      check_pair("a B-spline and a torus", pair.degrees, pair.in_common,
                 BRepBuilderAPI_NurbsConvert(second, true).Shape(), first);
    } else {
      check_pair("two tori", pair.degrees, pair.in_common, second, first);
    }
  }
}

// How far the point is from the side of the second tube turned by `degrees`,
// below 0 inside it.
double off_second_tube(const gp_Pnt& point, double degrees) {
  const double turn   = degrees * kPi / 180.0;
  const double along  = point.Y() * std::cos(turn) - point.X() * std::sin(turn);
  const double across = point.X() * std::cos(turn) + point.Y() * std::sin(turn);
  return std::hypot(std::hypot(along, point.Z() - 38.0) - 38.0, across) - 1.0;
}

// How far the surfaces part halfway between the two places next to the point on
// top where the first tube's seam, `aside` mm from it, meets the section's lines.
double gap_halfway(double degrees, double aside) {
  const auto off_at = [&](double x) {
    const double height = std::sqrt(39.0 * 39.0 - x * x) - 38.0;
    return off_second_tube(gp_Pnt(x, -height * std::sin(aside), height * std::cos(aside)), degrees);
  };
  double deepest = 0.0;
  for (int i = -10000; i <= 10000; ++i) {
    deepest = off_at(1.0e-5 * i) < off_at(deepest) ? 1.0e-5 * i : deepest;
  }
  double sum = 0.0;
  for (const double border : {-0.2, 0.2}) {
    double inside = deepest, outside = border;
    for (int i = 0; i < 60; ++i) {
      const double middle = 0.5 * (inside + outside);
      (off_at(middle) < 0.0 ? inside : outside) = middle;
    }
    sum += inside;
  }
  return std::abs(off_at(0.5 * sum));
}

// The second limit: two lines meet the border where the surfaces part by more
// than the walk's tolerance halfway between them. The walk's tolerance is that of
// both faces and the 1e-7 mm of the boolean.
void test_gap_just_inside_and_just_outside_the_tolerance() {
  const double       tolerance = 2.0 * kTolerance + 1.0e-7;
  const TopoDS_Shape second    = second_tube(45.0, 0.0);
  for (const double aside : {0.0038, 0.0039}) {
    const double share = gap_halfway(45.0, aside) / tolerance;
    std::printf("seam %.4f mm aside: the gap is %.3f of the tolerance\n", aside, share);
    CHECK(aside < 0.00385 ? share > 0.95 && share < 0.99 : share > 1.01 && share < 1.05);
    const TopoDS_Shape first = first_tube(aside);
    if (first.IsNull() || second.IsNull()) {
      return; // told by result_of
    }
    check_pair("two tori next to the second limit", 45.0, 7.5354, second, first);
  }
}

// A bent tube as `bent_tube` makes it, its side one B-spline whose parameter round
// the tube has a range `stretch` times as long.
TopoDS_Shape stretched_tube(double middle, const gp_Dir& round, const gp_Dir& along, double x, double y,
                            double stretch) {
  const gp_Ax3                           axes(gp_Pnt(0.0, 0.0, middle), round, along);
  const occ::handle<Geom_BSplineSurface> side =
      GeomConvert::SurfaceToBSplineSurface(new Geom_ToroidalSurface(axes, 38.0, 1.0));
  side->SetUNotPeriodic();
  side->SetVNotPeriodic();
  NCollection_Array1<double> knots(1, side->NbVKnots());
  for (int i = 1; i <= side->NbVKnots(); ++i) {
    knots(i) = stretch * side->VKnot(i);
  }
  side->SetVKnots(knots);
  BRep_Builder builder;
  TopoDS_Shell shell;
  TopoDS_Solid whole;
  builder.MakeShell(shell);
  builder.Add(shell, BRepBuilderAPI_MakeFace(side, 1.0e-7).Face());
  shell.Closed(true);
  builder.MakeSolid(whole);
  builder.Add(whole, shell);
  if (port::volume_of(whole) < 0.0) {
    whole.Reverse();
  }
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-x, -y, -3.0), 2.0 * x, 2.0 * y, 6.0).Shape();
  BRepAlgoAPI_Common common;
  return result_of(common, whole, window);
}

// The first limit: the two solutions on the border are two from twice the walk's
// tolerance times the number of steps to the border. The walk's first guess runs
// ahead by the ratio of a face's two ranges, and the number of steps grows with it:
// about 24 times the stretch here. With plain tubes the two are at least twice as
// far apart as the limit. In the walk of these two pairs, traced, their distance is
// 1.05 and 0.98 of it, and the surfaces part by more than the tolerance.
void test_distance_just_outside_and_just_inside_the_steps() {
  for (const double stretch : {28.0, 30.0}) {
    gp_Trsf roll, turn;
    roll.SetRotation(gp_Ax1(gp::Origin(), gp::DX()), 0.0041);
    turn.SetRotation(gp::OZ(), 0.25 * kPi);
    const TopoDS_Shape along  = stretched_tube(-38.0, gp::DY(), gp::DX(), 5.0, 2.0, stretch);
    const TopoDS_Shape across = stretched_tube(38.0, gp::DX(), gp::DZ(), 2.0, 4.0, stretch);
    if (along.IsNull() || across.IsNull()) {
      return; // told by result_of
    }
    BRepAlgoAPI_Common common;
    const TopoDS_Shape shape = result_of(common, within(BRepBuilderAPI_Transform(across, turn, true).Shape()),
                                         within(BRepBuilderAPI_Transform(along, roll, true).Shape()));
    if (shape.IsNull()) {
      return;
    }
    const double held = port::volume_of(shape);
    std::printf("stretched %.0f times: common %.4f, tolerance %.1e\n", stretch, held, port::max_tolerance(shape));
    CHECK(port::valid(shape));
    CHECK(badly_used_edges(shape) == 0);
    CHECK(port::max_tolerance(shape) <= 1.0e-4);
    CHECK(std::abs(held - 7.5354) <= 2.0e-3);
  }
}

} // namespace

MITCAD_PORT_TEST("7711", test_walk_to_a_seam_that_two_lines_cross_close_by);
MITCAD_PORT_TEST("7711", test_gap_just_inside_and_just_outside_the_tolerance);
MITCAD_PORT_TEST("7711", test_distance_just_outside_and_just_inside_the_steps);
