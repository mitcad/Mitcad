// SPDX-License-Identifier: MIT
// Port patch 7898: the flat cap of a groove along an arc, its edge rounded far
// from the origin, is the body it is at the origin.
//
// A block 60 x 80 x 10 with a round tube cut from its top along an arc; the edge
// of the tube's flat end, 1.5 deep in the block, is rounded. The rounding rolls
// on the end's top edge up to the point where the ball touches the block's top.
// The section's equations have a double root there. Moved by 40000 along X and
// rounded with 3 the body was not valid, with a tolerance of 1; at 100000 with 5
// there was none.
//
// The volume added is compared with the one at the origin, the body moved back:
// a mesh's volume loses its digits far away.
//
// What is taken for the double root must be no more than the rounding makes of it
// (mitcad#8147): a section beside one has a large derivative, but a right one.
// With a limit too wide for that, a fin's foot on a nut, both its edges rounded
// together, was refused at more radii near 2.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBlend_SurfRstConstRad.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BlendFunc_SectionShape.hxx>
#include <Blend_Point.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_Array1.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>
#include <math_Vector.hxx>

#include "port_test.hpp"

namespace {

// The radii of the arc and of the tube cut along it.
struct Groove {
  double arc;
  double tube;
};

const Groove kFirst{40.0, 10.0};
const Groove kWide{50.0, 12.0};

constexpr double kTop    = 10.0; // the block's
constexpr double kBottom = 8.5;  // the groove's
constexpr double kStart  = -0.1; // the angles about the arc's axis at which the tube
constexpr double kEnd    = 0.6;  // starts, outside the block, and ends

// The lowest point of the tube's flat end, the middle of the edge rounded.
gp_Pnt foot_of_end(const Groove& sizes) {
  return gp_Pnt(sizes.arc * (1.0 - std::cos(kEnd)), -sizes.arc * std::sin(kEnd), kBottom);
}

TopoDS_Shape grooved(const Groove& sizes) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -40.0, 0.0), 60.0, 40.0, kTop).Shape();
  const gp_Ax2       axis(gp_Pnt(sizes.arc, 0.0, kBottom + sizes.tube), gp_Dir(0.0, 0.0, 1.0),
                          gp_Dir(-std::cos(kStart), -std::sin(kStart), 0.0));
  const TopoDS_Shape tube = BRepPrimAPI_MakeTorus(axis, sizes.arc, sizes.tube, kEnd - kStart).Shape();
  return BRepAlgoAPI_Cut(block, tube).Shape();
}

TopoDS_Shape moved(const TopoDS_Shape& shape, double x) {
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(x, 0.0, 0.0));
  return BRepBuilderAPI_Transform(shape, shift, true).Shape();
}

// The volume of the part near the tube's end, by its mesh, the body at the origin.
double volume_near_end(const Groove& sizes, const TopoDS_Shape& shape) {
  const gp_Pnt                   foot = foot_of_end(sizes);
  const gp_Pnt                   low(foot.X() - 10.0, foot.Y() - 10.0, 7.0);
  const gp_Pnt                   high(foot.X() + 12.0, foot.Y() + 12.0, 10.1);
  const TopoDS_Shape             box  = BRepPrimAPI_MakeBox(low, high).Shape();
  const TopoDS_Shape             part = BRepBuilderAPI_Copy(BRepAlgoAPI_Common(shape, box).Shape()).Shape();
  const BRepMesh_IncrementalMesh mesher(part, 0.003, false, 0.035);
  CHECK(mesher.IsDone());
  GProp_GProps props;
  BRepGProp::VolumeProperties(part, props, false, false, true);
  return props.Mass();
}

// Rounds the edge of the tube's end, the body moved by x; the volume added, 0
// when the body is not sound.
double added_at(const Groove& sizes, double x, double radius) {
  const TopoDS_Shape             body = moved(grooved(sizes), x);
  const gp_Pnt                   foot = foot_of_end(sizes).Translated(gp_Vec(x, 0.0, 0.0));
  const std::vector<TopoDS_Edge> edges =
      port::edges_where(body, [&foot](const gp_Pnt& middle) { return middle.Distance(foot) < 1e-4; });
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return 0.0;
  }
  const TopoDS_Shape result = port::rounded(body, edges, radius);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return 0.0;
  }
  const bool   usual     = port::valid(result);
  const bool   exact     = BRepCheck_Analyzer(result, true, false, true).IsValid();
  const int    solids    = port::count_of(result, TopAbs_SOLID);
  const double tolerance = port::max_tolerance(result);
  std::printf("at %.9g, rounded with %g: usual check %s, exact check %s, %d solids, %d faces, tolerance %.3g\n", x,
              radius, usual ? "valid" : "not valid", exact ? "valid" : "not valid", solids,
              port::count_of(result, TopAbs_FACE), tolerance);
  CHECK(usual);
  CHECK(exact);
  CHECK(solids == 1);
  CHECK(tolerance < 1e-3);
  if (!usual || solids != 1 || tolerance >= 1e-3) {
    return 0.0;
  }
  return volume_near_end(sizes, moved(result, -x)) - volume_near_end(sizes, moved(body, -x));
}

void check_rounded_far(const Groove& sizes, double x, double radius) {
  const double expected = added_at(sizes, 0.0, radius);
  const double added    = added_at(sizes, x, radius);
  std::printf("  %.5f added (at the origin %.5f)\n", added, expected);
  CHECK(expected > 1.0);
  CHECK(std::abs(added - expected) < 0.01);
}

// The surface strayed by 3 mm in the last 1e-9 of the guide's parameter.
void test_cap_rounded_at_40000() { check_rounded_far(kFirst, 40000.0, 3.0); }

// Farther out and wider: without the patch there was no body.
void test_cap_rounded_at_100000() { check_rounded_far(kFirst, 100000.0, 5.0); }

// A groove of other sizes.
void test_cap_of_a_wider_groove() { check_rounded_far(kWide, 80000.0, 4.0); }

// A ball that rolls on a floor and on an edge that rises in a wall square to the
// floor, by 3 in 5: its contact on the floor nears the wall, and where the edge is
// 1.8 radii high it arrives there, in a double root of the section's equations.
// `off` from the wall the determinant that the patch's limit is asked for is
// off / (kRise * radius), and the contact runs at
// kRise * radius / off * 2 / (1 + kRun * kRun) towards the wall.
constexpr double kRise = 0.6;
constexpr double kRun  = 0.8;

double exact_speed(double radius, double off) {
  return -kRise * radius / off * 2.0 / (1.0 + kRun * kRun);
}

// That speed as the section `off` from the wall has it, x from the origin.
double speed_towards_wall(double x, double radius, double off) {
  const gp_Pnt                         origin(x, 0.0, 0.0);
  const gp_Dir                         along(1.0, 0.0, 0.0);
  const occ::handle<Adaptor3d_Surface> floor =
      new GeomAdaptor_Surface(new Geom_Plane(gp_Ax3(origin, gp_Dir(0.0, 0.0, 1.0), along)));
  const occ::handle<Adaptor3d_Surface> wall =
      new GeomAdaptor_Surface(new Geom_Plane(gp_Ax3(origin, gp_Dir(0.0, -1.0, 0.0), along)));
  const gp_Pnt2d                       touched(0.0, radius * (1.0 + kRun));
  const occ::handle<Adaptor2d_Curve2d> edge =
      new Geom2dAdaptor_Curve(new Geom2d_Line(touched, gp_Dir2d(kRun, kRise)), -10.0, 10.0);
  const occ::handle<Adaptor3d_Curve> guide = new GeomAdaptor_Curve(new Geom_Line(origin, along), -10.0, 10.0);

  // The section: w along the edge from the point where the ball arrives, u along the
  // wall, from |centre - edge's point| = radius and the edge square to that line.
  const double w    = -off * off * kRun / (2.0 * radius * kRise);
  const double u    = w * kRun + (radius * kRun + w * kRise) * kRise / kRun;
  const double at   = 0.5 * (u + w * kRun);
  const int    side = 1; // the ball where the floor's normal points

  BRepBlend_SurfRstConstRad ball(floor, wall, edge, guide);
  ball.Set(radius, side);
  ball.Set(BlendFunc_Linear);
  ball.Set(at);
  math_Vector contacts(1, 3), left(1, 3);
  contacts(1) = u;
  contacts(2) = off;
  contacts(3) = w;
  CHECK(ball.Value(contacts, left));
  const double rounding = 16.0 * std::numeric_limits<double>::epsilon() * std::max(x, radius) * radius;
  std::printf("at %.9g, %.3g from the wall: the equations are %.2g, %.2g, %.2g off\n", x, off, left(1), left(2),
              left(3));
  CHECK(std::abs(left(1)) <= rounding && std::abs(left(2)) <= rounding && std::abs(left(3)) <= rounding);

  const gp_Pnt2d               on_wall = edge->Value(w);
  const Blend_Point            section(floor->Value(u, off), wall->Value(on_wall.X(), on_wall.Y()), at, u, off, w);
  NCollection_Array1<gp_Pnt>   poles(1, 2);
  NCollection_Array1<gp_Vec>   pole_speeds(1, 2);
  NCollection_Array1<gp_Pnt2d> contacts_2d(1, 2);
  NCollection_Array1<gp_Vec2d> contact_speeds(1, 2);
  NCollection_Array1<double>   weights(1, 2);
  NCollection_Array1<double>   weight_speeds(1, 2);
  CHECK(ball.Section(section, poles, pole_speeds, contacts_2d, contact_speeds, weights, weight_speeds));
  return contact_speeds(1).Y();
}

// The limit is 100 times what the coordinates' rounding, 4 epsilon times the
// distance from the origin, makes of a determinant that is zero, over the radius.
// Just inside it a section is the double root, with a finite derivative; just
// outside it has its own. The same at 2 km. (Not nearer: at 60 m Gauss's own limit
// is still the wider one for this section, and takes the one outside for the root.)
void test_sections_on_both_sides_of_the_limit() {
  constexpr double radius = 3.0;
  for (const double x : {1.0e5, 2.0e6}) {
    const double limit   = 100.0 * 4.0 * std::numeric_limits<double>::epsilon() * x / radius;
    const double inside  = 0.9 * limit * kRise * radius;
    const double outside = 1.1 * limit * kRise * radius;
    const double taken   = speed_towards_wall(x, radius, inside);
    const double own     = speed_towards_wall(x, radius, outside);
    std::printf("  inside the limit the contact's speed is %.6g, outside %.6g (exact %.6g)\n", taken, own,
                exact_speed(radius, outside));
    CHECK(std::abs(taken) < 10.0);
    CHECK(std::abs(own / exact_speed(radius, outside) - 1.0) < 1e-3);
  }
}

// As near to the origin as the fin below: 1e-8 beside the double root the section
// has its own derivative.
void test_section_beside_a_double_root_near_the_origin() {
  const double speed = speed_towards_wall(25.0, 2.0, 1e-8);
  std::printf("  the contact's speed is %.6g (exact %.6g)\n", speed, exact_speed(2.0, 1e-8));
  CHECK(std::abs(speed / exact_speed(2.0, 1e-8) - 1.0) < 1e-3);
}

constexpr double kFinFoot = 21.432;

// A nut of radius 25, its top edge rounded with 5, and on its side a fin, a cylinder
// of radius 5.18535 that bulges 0.538 out, `degrees` round from x.
TopoDS_Shape nut_with_fin(double degrees) {
  constexpr double               fin_radius = 5.18535;
  constexpr double               fin_axis   = 25.538 - fin_radius;
  const double                   angle      = degrees * test::kPi / 180.0;
  const TopoDS_Shape             cylinder   = BRepPrimAPI_MakeCylinder(
      gp_Ax2(gp_Pnt(0.0, 0.0, 18.432), gp_Dir(0.0, 0.0, 1.0)), 25.0, 28.929).Shape();
  const std::vector<TopoDS_Edge> top = port::edges_where(cylinder, [](const gp_Pnt& p) { return p.Z() > 47.0; });
  const TopoDS_Shape             nut = port::rounded(cylinder, top, 5.0);
  CHECK(port::valid(nut));
  if (nut.IsNull()) {
    return TopoDS_Shape();
  }
  // (Its seam inside the nut.)
  const gp_Ax2 axis(gp_Pnt(fin_axis * std::cos(angle), fin_axis * std::sin(angle), kFinFoot), gp_Dir(0.0, 0.0, 1.0),
                    gp_Dir(-std::cos(angle), -std::sin(angle), 0.0));
  const TopoDS_Shape fin = BRepPrimAPI_MakeCylinder(axis, fin_radius, 20.0).Shape();
  BRepAlgoAPI_Fuse   fuse(nut, fin);
  CHECK(fuse.IsDone());
  if (!fuse.IsDone()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape(), true, true, false);
  unify.Build();
  return unify.Shape();
}

// Both edges of the fin's foot, a lens 0.538 wide, rounded together. Six radii that
// were all refused with the limit too wide, and none without the patch. An older fault
// refuses 2 or 3 of the 41 radii from 1.99 to 2.01; which ones, the last digits
// decide, so that two of the six may be among them on another platform.
void test_fin_foot_rounded_near_2() {
  struct Place {
    double              degrees;
    std::vector<double> radii;
  };
  int tried = 0, refused = 0;
  for (const Place& place : {Place{18.0, {1.99, 1.9905, 1.999, 2.009}}, Place{90.0, {1.999, 2.009}}}) {
    const TopoDS_Shape body = nut_with_fin(place.degrees);
    CHECK(port::valid(body));
    if (body.IsNull()) {
      continue;
    }
    const double before = port::volume_of(body);
    double       least = 1e9, most = -1e9;
    for (const double radius : place.radii) {
      // (A body of its own: a rounding may raise tolerances of its body.)
      const TopoDS_Shape             own = BRepBuilderAPI_Copy(body).Shape();
      const std::vector<TopoDS_Edge> foot =
          port::edges_where(own, [](const gp_Pnt& p) { return std::abs(p.Z() - kFinFoot) < 1e-6; });
      CHECK(foot.size() == 2);
      const TopoDS_Shape result = port::rounded(own, foot, radius);
      ++tried;
      if (result.IsNull()) {
        ++refused;
        std::printf("the fin at %g, its foot rounded with %g: refused\n", place.degrees, radius);
        continue;
      }
      const double added = port::volume_of(result) - before;
      std::printf("the fin at %g, its foot rounded with %g: %.5f added\n", place.degrees, radius, added);
      CHECK(port::valid(result));
      least = std::min(least, added);
      most  = std::max(most, added);
    }
    // (The radii differ by 0.019.)
    CHECK(most < least || most - least < 0.1);
  }
  CHECK(tried == 6);
  CHECK(refused <= 2);
}

} // namespace

MITCAD_PORT_TEST("7898", test_cap_rounded_at_40000);
MITCAD_PORT_TEST("7898", test_cap_rounded_at_100000);
MITCAD_PORT_TEST("7898", test_cap_of_a_wider_groove);
MITCAD_PORT_TEST("7898", test_sections_on_both_sides_of_the_limit);
MITCAD_PORT_TEST("7898", test_section_beside_a_double_root_near_the_origin);
MITCAD_PORT_TEST("7898", test_fin_foot_rounded_near_2);
