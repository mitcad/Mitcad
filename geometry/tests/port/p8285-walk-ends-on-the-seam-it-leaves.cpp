// SPDX-License-Identifier: MIT
// Port patch 8285 (W-285): a walk along a section's line that leaves a face through
// the border it stands on ends there, also where another line meets the border
// close by.
//
// Two bent tubes as B-spline surfaces, one bent downwards, the other upwards and
// turned, touch and cross on top and below. The seam of the first passes the
// point on top a little beside it and crosses both section lines there. The
// boolean starts its walks in those crossings. A walk that went out over the seam from
// its start was ended on the other line's crossing: a piece along the seam in place of
// none, and the short pieces from the seam to the point were lost. Common was
// empty or more than twice too large, a valid solid each time.
//
// Reported with a tube's parameter stretched to a range of 804; the same happens
// without a stretch. Pairs with one torus are in the tests of 7527, 7632 and 7711.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <GeomAPI_IntCS.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <IntSurf_LineOn2S.hxx>
#include <IntSurf_PntOn2S.hxx>
#include <IntWalk_PWalking.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTolerance = 4.0e-6; // mm, of all faces, edges and vertices

struct Tubes {
  double radius;    // mm, of both
  double bends[2];  // mm, to which each is bent
  double degrees;   // the second one's turn
  double aside;     // rad, of the first one's seam from the point on top
  double stretch;   // of the parameter round the tubes, 1 for a range of 2 pi
  double in_common; // mm3
};

// A tube bent round the axis `round` through (0, 0, middle), cut out by a box of 2x
// by 2y about the origin; its side is one B-spline.
TopoDS_Shape bent_tube(double middle, const gp_Dir& round, const gp_Dir& along, double x, double y, double radius,
                       double stretch) {
  const gp_Ax3                           axes(gp_Pnt(0.0, 0.0, middle), round, along);
  const occ::handle<Geom_BSplineSurface> side =
      GeomConvert::SurfaceToBSplineSurface(new Geom_ToroidalSurface(axes, std::abs(middle), radius));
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
  return BRepAlgoAPI_Common(whole, window).Shape();
}

TopoDS_Shape moved(const TopoDS_Shape& tube, const gp_Ax1& axis, double angle) {
  gp_Trsf turn;
  turn.SetRotation(axis, angle);
  const TopoDS_Shape shape = BRepBuilderAPI_Transform(tube, turn, true).Shape();
  ShapeFix_ShapeTolerance().SetTolerance(shape, kTolerance);
  return shape;
}

// Along x and bent downwards.
TopoDS_Shape first_of(const Tubes& t) {
  return moved(bent_tube(-t.bends[0], gp::DY(), gp::DX(), 5.0, 2.0, t.radius, t.stretch), gp_Ax1(gp::Origin(), gp::DX()),
               t.aside);
}

// Bent upwards along y, then turned about z.
TopoDS_Shape second_of(const Tubes& t) {
  return moved(bent_tube(t.bends[1], gp::DX(), gp::DZ(), 2.0, 4.0, t.radius, t.stretch), gp::OZ(),
               t.degrees * test::kPi / 180.0);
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

// The volume of a result that is valid, with two faces at every edge and no
// wide vertex.
double held_by(const TopoDS_Shape& shape) {
  CHECK(port::valid(shape));
  if (shape.IsNull()) {
    return 0.0;
  }
  CHECK(badly_used_edges(shape) == 0);
  CHECK(port::max_tolerance(shape) <= 1.0e-4);
  return port::volume_of(shape);
}

void say(const Tubes& t, const char* order, double common) {
  std::printf("radius %g bent to %g and %g, %g degrees, seam %g aside, stretched %g times%s: common %.4f of %.4f\n", t.radius,
              t.bends[0], t.bends[1], t.degrees, t.aside, t.stretch, order, common, t.in_common);
}

// Common, Fuse and Cut in both orders.
void check_tubes(const Tubes& t) {
  const TopoDS_Shape tubes[2] = {first_of(t), second_of(t)};
  const double       alone[2] = {port::volume_of(tubes[0]), port::volume_of(tubes[1])};
  for (const int i : {0, 1}) {
    const TopoDS_Shape& object = tubes[i];
    const TopoDS_Shape& tool   = tubes[1 - i];
    const double        common = held_by(BRepAlgoAPI_Common(object, tool).Shape());
    const double        fuse   = held_by(BRepAlgoAPI_Fuse(object, tool).Shape());
    const double        cut    = held_by(BRepAlgoAPI_Cut(object, tool).Shape());
    say(t, i == 1 ? ", reversed" : "", common);
    CHECK(std::abs(common - t.in_common) <= 1.0e-3);
    CHECK(std::abs(fuse + common - alone[0] - alone[1]) <= 2.0e-3);
    CHECK(std::abs(cut + common - alone[i]) <= 2.0e-3);
  }
}

void test_seam_beside_the_point_of_two_splines() {
  check_tubes({1.0, {38.0, 38.0}, 45.0, 0.01, 1.0, 7.5354});
  check_tubes({1.0, {38.0, 38.0}, 60.0, -0.01, 1.0, 10.6037});
  check_tubes({1.0, {38.0, 38.0}, 30.0, 0.02, 1.0, 6.1571});
}

// The case as it was reported: the first tube is the object.
void test_long_parameter_range_round_the_tubes() {
  const Tubes  t      = {1.0, {38.0, 38.0}, 45.0, 0.01, 128.0, 7.5354};
  const double common = held_by(BRepAlgoAPI_Common(first_of(t), second_of(t)).Shape());
  say(t, "", common);
  CHECK(std::abs(common - t.in_common) <= 1.0e-3);
}

// Thin tubes, each with a bend of its own.
void test_tubes_of_unlike_bends() {
  check_tubes({0.5, {10.0, 25.0}, 45.0, 0.01, 1.0, 0.9413});
  check_tubes({0.5, {10.0, 25.0}, 60.0, -0.015, 1.0, 1.3200});
}

// The limit: the walk ends in its last point where the surfaces part, halfway to the
// other solution, by more than its tolerance. With the seam 0.0038 and 0.0039 mm
// aside that is 0.97 and 1.02 times the tolerance, as test 7711 works out.
void test_gap_just_inside_and_just_outside_the_tolerance() {
  for (const double aside : {0.0038, 0.0039}) {
    check_tubes({1.0, {38.0, 38.0}, 45.0, aside, 1.0, 7.5354});
  }
}

TopoDS_Face side_of(const TopoDS_Shape& tube) {
  for (TopExp_Explorer face(tube, TopAbs_FACE); face.More(); face.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(face.Current()), false).GetType() != GeomAbs_Plane) {
      return TopoDS::Face(face.Current());
    }
  }
  return TopoDS_Face();
}

// Another caller: the walker alone, started where the first seam meets the second
// tube on top, from either end of the parameter. No step of it runs along the seam.
void test_walk_from_the_seam_takes_no_step_along_it() {
  const Tubes                            t       = {1.0, {38.0, 38.0}, 45.0, 0.01, 1.0, 7.5354};
  const occ::handle<Geom_Surface>        one     = BRep_Tool::Surface(side_of(first_of(t)));
  const occ::handle<Geom_Surface>        other   = BRep_Tool::Surface(side_of(second_of(t)));
  const occ::handle<GeomAdaptor_Surface> on_one  = new GeomAdaptor_Surface(one);
  const occ::handle<GeomAdaptor_Surface> on_other = new GeomAdaptor_Surface(other);
  const double                           ends[2] = {on_one->FirstVParameter(), on_one->LastVParameter()};
  GeomAPI_IntCS                          crossings(one->VIso(ends[0]), other);
  CHECK(crossings.IsDone());
  int starts = 0;
  for (int i = 1; crossings.IsDone() && i <= crossings.NbPoints(); ++i) {
    const gp_Pnt start = crossings.Point(i);
    if (start.Z() < 0.9 || std::abs(start.X()) > 0.1) {
      continue; // not beside the point on top
    }
    double u = 0.0, v = 0.0, w = 0.0;
    crossings.Parameters(i, u, v, w);
    for (const double end : ends) {
      NCollection_Array1<double> from(1, 4);
      from(1) = w;
      from(2) = end;
      from(3) = u;
      from(4) = v;
      const double     tolerance = 2.0 * kTolerance + 1.0e-7; // as the boolean's
      IntWalk_PWalking walk(on_one, on_other, tolerance, tolerance, 0.01, 0.001);
      walk.Perform(from);
      CHECK(walk.IsDone());
      if (!walk.IsDone()) {
        continue;
      }
      ++starts;
      double longest = 0.0;
      for (int k = 2; k <= walk.NbPoints(); ++k) {
        double u1 = 0.0, v1 = 0.0, before = 0.0;
        walk.Value(k - 1).ParametersOnS1(u1, before);
        walk.Value(k).ParametersOnS1(u1, v1);
        if (std::abs(before - end) < 1.0e-9 && std::abs(v1 - end) < 1.0e-9) {
          longest = std::max(longest, walk.Value(k - 1).Value().Distance(walk.Value(k).Value()));
        }
      }
      std::printf("walk from (%.4f, %.4f), parameter %.4f: %d points, longest step along the seam %.1e mm\n", start.X(),
                  start.Y(), end, walk.NbPoints(), longest);
      CHECK(longest <= kTolerance);
    }
  }
  CHECK(starts == 4);
}

} // namespace

MITCAD_PORT_TEST("8285", test_seam_beside_the_point_of_two_splines);
MITCAD_PORT_TEST("8285", test_long_parameter_range_round_the_tubes);
MITCAD_PORT_TEST("8285", test_tubes_of_unlike_bends);
MITCAD_PORT_TEST("8285", test_gap_just_inside_and_just_outside_the_tolerance);
MITCAD_PORT_TEST("8285", test_walk_from_the_seam_takes_no_step_along_it);
