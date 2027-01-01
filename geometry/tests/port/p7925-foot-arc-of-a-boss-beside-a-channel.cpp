// SPDX-License-Identifier: MIT
// Port patch 7925: the foot arc of a boss beside a channel (mitcad#7925).
//
// A boss, 20 high, and a web 12 high from it to x = 40 (y from -9 to 9),
// joined, then a channel 10 wide and 9 deep cut along the web up to the boss;
// faces and edges merged after each boolean, the cutting body's too. The boss
// stands on the web's top in two arcs, one on each side of the channel. Each is
// rounded alone with 1.5.
//
// On a conical boss (radius 12 at its foot, 8 at its top) that rounding did not
// end, wherever the boss's seam lies. On a round boss (radius 10) it was refused
// where the seam ends at the arc's end at the channel, at 30 degrees, and the
// mirrored arc's, with the seam at -30 degrees, was not valid.
//
// The wanted volumes are the body's and what the rounding adds: its section in
// a plane through the boss's axis is the same all along the arc, so the sum over
// that section of the radius times the angle between y = 5 and y = 9 there:
// 2.763284 mm3 on the round boss and 1.850974 on the conical one. Beside a channel
// whose walls lean, from the wall's plane at each height, prolonged above the web:
// 2.800284 with a lean of 0.2 mm per mm of height, 2.781817 with 0.1, 2.726010
// with -0.2.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_ExtremaCurveCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Hyperbola.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi      = 3.14159265358979323846;
constexpr double kTop     = 12.0; // the web's top
constexpr double kChannel = 5.0;  // half the channel's width
constexpr double kRadius  = 1.5;

TopoDS_Shape merged(BRepAlgoAPI_BooleanOperation& operation) {
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  operation.SimplifyResult(true, true);
  return operation.Shape();
}

// The boss about the z axis, its seam at `degrees`.
TopoDS_Shape boss(bool conical, double degrees) {
  const double turn = degrees * kPi / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0));
  if (conical) {
    return BRepPrimAPI_MakeCone(axes, 12.0, 8.0, 20.0).Shape();
  }
  return BRepPrimAPI_MakeCylinder(axes, 10.0, 20.0).Shape();
}

// The channel's tool from x = 5 to 50, its walls leaning by `lean` mm per mm of
// height towards each other upwards, `kChannel` from the middle at the web's top.
TopoDS_Shape channel_tool(double lean) {
  if (lean == 0.0) {
    return BRepPrimAPI_MakeBox(gp_Pnt(5, -kChannel, 3), gp_Pnt(50, kChannel, kTop)).Shape();
  }
  const double               floor = kChannel + lean * (kTop - 3.0);
  BRepBuilderAPI_MakePolygon section(gp_Pnt(5, -floor, 3), gp_Pnt(5, floor, 3), gp_Pnt(5, kChannel, kTop),
                                     gp_Pnt(5, -kChannel, kTop), true);
  BRepBuilderAPI_MakeFace    face(section.Wire(), true);
  return BRepPrimAPI_MakePrism(face.Face(), gp_Vec(45, 0, 0)).Shape();
}

TopoDS_Shape boss_with_channelled_web(bool conical, double degrees, double lean) {
  const TopoDS_Shape box = channel_tool(lean);
  BRepAlgoAPI_Cut    end(box, boss(conical, 0.0));
  const TopoDS_Shape channel = merged(end);
  const TopoDS_Shape web     = BRepPrimAPI_MakeBox(gp_Pnt(0, -9, 0), gp_Pnt(40, 9, kTop)).Shape();
  BRepAlgoAPI_Fuse   join(web, boss(conical, degrees));
  const TopoDS_Shape whole = merged(join);
  if (channel.IsNull() || whole.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(whole, channel);
  return merged(cut);
}

// For a result that is not right: the edges of each face that is not valid, their ends and those of
// their curves on it.
void print_faces(const TopoDS_Shape& shape) {
  int number = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    ++number;
    if (port::valid(face)) {
      continue;
    }
    std::printf("  face %d: surface %d, not valid\n", number,
                static_cast<int>(BRepAdaptor_Surface(face, false).GetType()));
    for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
      std::printf("   wire\n");
      for (TopExp_Explorer e(w.Current(), TopAbs_EDGE); e.More(); e.Next()) {
        const TopoDS_Edge edge = TopoDS::Edge(e.Current());
        const gp_Pnt      a    = BRep_Tool::Pnt(TopExp::FirstVertex(edge, true));
        const gp_Pnt      b    = BRep_Tool::Pnt(TopExp::LastVertex(edge, true));
        double            first = 0.0, last = 0.0;
        const occ::handle<Geom2d_Curve> on = BRep_Tool::CurveOnSurface(edge, face, first, last);
        gp_Pnt2d p(-99, -99), q(-99, -99);
        if (!on.IsNull()) {
          p = on->Value(edge.Orientation() == TopAbs_REVERSED ? last : first);
          q = on->Value(edge.Orientation() == TopAbs_REVERSED ? first : last);
        }
        std::printf("    (%.5f %.5f %.5f) to (%.5f %.5f %.5f) uv (%.5f %.5f) to (%.5f %.5f)%s\n", a.X(), a.Y(), a.Z(),
                    b.X(), b.Y(), b.Z(), p.X(), p.Y(), q.X(), q.Y(), BRep_Tool::IsClosed(edge, face) ? " seam" : "");
      }
    }
  }
}

void check_arcs(bool conical, double degrees, double wanted, double lean = 0.0,
                const std::vector<double>& sides = {1.0, -1.0}) {
  std::printf("%s boss, its seam at %.1f degrees, the walls leaning by %g\n", conical ? "conical" : "round", degrees,
              lean);
  const TopoDS_Shape body = boss_with_channelled_web(conical, degrees, lean);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  const double before = port::volume_of(body);
  for (const double side : sides) {
    const auto arc = port::edges_where(body, [side](const gp_Pnt& p) {
      return std::abs(p.Z() - kTop) < 1e-6 && p.X() > 0.0 && p.X() < 9.0 && side * p.Y() > 5.5
             && side * p.Y() < 8.9;
    });
    // (Two edges where the seam cuts it in two.)
    CHECK(arc.size() == 1 || arc.size() == 2);
    if (arc.empty()) {
      continue;
    }
    const TopoDS_Shape result = port::rounded(body, arc, kRadius);
    const double       volume = result.IsNull() ? 0.0 : port::volume_of(result);
    std::printf("the arc at y %s 0: volume %.6f, wanted %.4f\n", side > 0.0 ? ">" : "<", volume, wanted);
    CHECK(!result.IsNull());
    if (!result.IsNull()) {
      CHECK(port::valid(result));
      if (!port::valid(result) || std::abs(volume - wanted) > 1e-3) {
        print_faces(result);
      }
      CHECK(port::count_of(result, TopAbs_SOLID) == 1);
      CHECK(std::abs(volume - wanted) <= 1e-3);
    }
  }
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

// The seam at each arc's end at the channel (30, -30), 2 degrees past it (28, -28),
// inside an arc (45, -45), and opposite the web, where the round boss was right;
// and 1 and 2 degrees inside the arc (31, 32: mitcad#7971), where the contact's end
// lies just before the contact circle's own start, and 6 (36), which was right.
void test_foot_arcs_of_a_round_boss_beside_a_channel() {
  for (const double degrees : {30.0, -30.0, 28.0, -28.0, 45.0, -45.0, 180.0, 31.0, 32.0, 36.0}) {
    check_arcs(false, degrees, 10372.4144);
  }
}

// The arc starts at 31.4 degrees at the web's top. With the seam 0.1 to 4.6 degrees inside
// it (31.5 to 36, and -33 for the mirrored arc: mitcad#7971) the blend's two pieces at the
// seam ended beyond each other; at 38 it was right.
void test_foot_arcs_of_a_conical_boss_beside_a_channel() {
  for (const double degrees : {0.0, 90.0, 45.0, -30.0, 31.5, 32.0, 33.0, -33.0, 36.0, 38.0}) {
    check_arcs(true, degrees, 10296.2269);
  }
}

// The channel's walls leaning to each other upwards (mitcad#7971): the wall,
// prolonged, meets the contact on the boss a little before the arc's start, where
// the contact circle starts; the wall's other crossing, far round the boss, was
// taken. Leaning the other way the crossing lies past the start, as it was right.
// With the seam at an arc's end at the channel (30, -30) the contact passes the seam
// that starts there and is split on it (port patch 7971).
void test_foot_arcs_beside_a_channel_with_leaning_walls() {
  check_arcs(false, 90.0, 9858.4043, 0.2);
  check_arcs(false, -30.0, 9858.4043, 0.2);
  check_arcs(false, 30.0, 9858.4043, 0.2);
  check_arcs(false, -30.0, 10347.0170, 0.01);
  check_arcs(false, 60.0, 10117.0906, 0.1, {1.0});
  check_arcs(false, 90.0, 10875.1008, -0.2);
}

// The cone's seam inside the arc where the contact on the web's top has left the web before it (from
// 56.2 degrees to the arc's other end at 69.6), and just past the arc: the contact on the boss runs on
// to 74.1 degrees, over the seam (port patch 8500, W-500). At 55 the blend is split at the seam.
// And the round boss's seam at the arc's end at the channel, beside walls that hardly lean: over the
// rounding's 1.5 mm the wall leaves the seam by 1.73 times the lean, which is within the kernel's
// tolerance of 0.0001 mm at 0.00005 and past it at 0.00007.
void test_seam_under_the_carried_on_contact_and_walls_that_hardly_lean() {
  for (const double degrees : {55.0, 57.0, 60.0, 62.0, 69.0, 70.0}) {
    check_arcs(true, degrees, 10296.2269, 0.0, {1.0});
  }
  check_arcs(true, -60.0, 10296.2269, 0.0, {-1.0});
  for (const double lean : {0.0005, 0.0002, 0.00007, 0.00005, 0.00002, 0.000002, -0.00002}) {
    // (The body's volume is all but linear in so small a lean.)
    const double wanted = 10372.4144 - 2538.5 * lean;
    check_arcs(false, 30.0, wanted, lean, {1.0});
    check_arcs(false, -30.0, wanted, lean, {-1.0});
  }
}

// What the conical boss's rounding did not come back from, alone: the extrema of
// a circle (radius 10) and an unbounded hyperbola (4, 3) over a given range. They
// cross where 16 cosh(t)^2 + 9 sinh(t)^2 = 100.
void test_extrema_of_an_unbounded_hyperbola_over_a_range() {
  const gp_Ax2                  axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0));
  const occ::handle<Geom_Curve> circle    = new Geom_Circle(axes, 10.0);
  const occ::handle<Geom_Curve> hyperbola = new Geom_Hyperbola(axes, 4.0, 3.0);
  const double                  wanted    = std::acosh(std::sqrt(109.0 / 25.0));
  for (const bool swapped : {false, true}) {
    GeomAPI_ExtremaCurveCurve extrema;
    if (swapped) {
      extrema.Init(hyperbola, circle, 0.5, 3.0, 0.0, 2.0 * kPi);
    } else {
      extrema.Init(circle, hyperbola, 0.0, 2.0 * kPi, 0.5, 3.0);
    }
    CHECK(extrema.NbExtrema() > 0);
    if (extrema.NbExtrema() == 0) {
      continue;
    }
    double first = 0.0, second = 0.0;
    extrema.LowerDistanceParameters(first, second);
    std::printf("the crossing at %.9f, wanted %.9f\n", swapped ? first : second, wanted);
    CHECK(extrema.LowerDistance() <= 1e-6);
    CHECK(std::abs((swapped ? first : second) - wanted) <= 1e-6);
  }
}

} // namespace

MITCAD_PORT_TEST("7925", test_foot_arcs_of_a_round_boss_beside_a_channel);
MITCAD_PORT_TEST("7925", test_foot_arcs_of_a_conical_boss_beside_a_channel);
MITCAD_PORT_TEST("7925", test_foot_arcs_beside_a_channel_with_leaning_walls);
MITCAD_PORT_TEST("7925", test_seam_under_the_carried_on_contact_and_walls_that_hardly_lean);
MITCAD_PORT_TEST("7925", test_extrema_of_an_unbounded_hyperbola_over_a_range);
