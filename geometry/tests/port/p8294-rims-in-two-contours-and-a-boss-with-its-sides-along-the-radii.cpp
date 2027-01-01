// SPDX-License-Identifier: MIT
// Port patch 8294: a disc's rim dressed on over what breaks it where the rim is
// two contours, and past a boss with its sides along the disc's radii (W-294).
//
// The disc of geometry.port.7959: radius 20, 12 high, on a plate 3 high, its rim
// rounded and chamfered by 1.5. A groove 1 deep with its sides along the radii
// cuts the blend along the sections at which the rims end, so that half of the
// piece over it belongs to the one rim and half to the other. That half was not
// made where the faces lie in the order the boolean gives them; it was made with
// the round faces first, valid and exact, but with a vertex 5 mm wide.
//
// The boundaries: gaps up to 150 degrees between two rims, a boss of more than
// half a turn, a notch close to the groove beside a rim of 255 degrees, rims
// whose curves run against each other, a rim in three edges.
//
// The other geometry: the mouth of a bore of radius 20 with two grooves. And a boss's
// foot chamfered past a plate's round head, the cut over the closed spine's start (W-375)
// and an edge crossed at that start (W-390).
//
// Each result is one valid solid with the volume of the whole rim dressed first
// and the tools joined, or cut out, after it, and no tolerance above 0.001.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// `body` with `tool` joined, or cut out; its faces and edges merged if asked.
TopoDS_Shape combined(const TopoDS_Shape& body, const TopoDS_Shape& tool, bool cut, bool merge) {
  BRepAlgoAPI_Fuse               fuse;
  BRepAlgoAPI_Cut                taken;
  BRepAlgoAPI_BooleanOperation&  operation = cut ? static_cast<BRepAlgoAPI_BooleanOperation&>(taken) : fuse;
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(body);
  tools.Append(tool);
  operation.SetArguments(arguments);
  operation.SetTools(tools);
  operation.Build();
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  if (merge) {
    operation.SimplifyResult(true, true);
  }
  return operation.Shape();
}

// The point at the radius r from the disc's axis, `degrees` from the y axis.
gp_Pnt polar(double r, double degrees) {
  const double a = degrees * std::acos(-1.0) / 180.0;
  return gp_Pnt(r * std::sin(a), -20.0 + r * std::cos(a), 0.0);
}

TopoDS_Edge arc(double r, double from, double to) {
  return BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(polar(r, from), polar(r, 0.5 * (from + to)), polar(r, to)).Value())
    .Edge();
}

TopoDS_Shape prism(const TopoDS_Wire& outline, double height) {
  BRepBuilderAPI_MakeFace bottom(outline, true);
  CHECK(bottom.IsDone());
  return bottom.IsDone() ? BRepPrimAPI_MakePrism(bottom.Face(), gp_Vec(0, 0, height)).Shape() : TopoDS_Shape();
}

// Of four flat sides, 10 wide at y `back` and `front` wide at y `at`.
TopoDS_Shape block(double front, double at, double back) {
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(-0.5 * front, at, 0), gp_Pnt(0.5 * front, at, 0), gp_Pnt(5, back, 0),
                                     gp_Pnt(-5, back, 0), true);
  return prism(outline.Wire(), 20.0);
}

// A sector of a ring about the disc's axis, its sides along the radii.
TopoDS_Shape sector(double inner, double outer, double degrees) {
  const double            h = 0.5 * degrees;
  BRepBuilderAPI_MakeWire outline;
  outline.Add(arc(inner, -h, h));
  outline.Add(BRepBuilderAPI_MakeEdge(polar(inner, h), polar(outer, h)).Edge());
  outline.Add(arc(outer, h, -h));
  outline.Add(BRepBuilderAPI_MakeEdge(polar(outer, -h), polar(inner, -h)).Edge());
  CHECK(outline.IsDone());
  return prism(outline.Wire(), 20.0);
}

TopoDS_Shape plate(double height) {
  return BRepPrimAPI_MakeBox(gp_Pnt(-25, -45, 0), gp_Pnt(25, 25, height)).Shape();
}

TopoDS_Shape cylinder() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, -20, 0), gp_Dir(0, 0, 1), gp_Dir(0, 1, 0)), 20.0, 12.0).Shape();
}

std::vector<TopoDS_Edge> rim_of(const TopoDS_Shape& body) {
  std::vector<TopoDS_Edge> rim;
  for (const TopoDS_Edge& edge :
       port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z() - 12.0) < 1e-6; })) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - 20.0) < 1e-6) {
      rim.push_back(edge);
    }
  }
  return rim;
}

// The shape turned about the disc's axis.
TopoDS_Shape turned(const TopoDS_Shape& shape, double degrees) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, -20, 0), gp_Dir(0, 0, 1)), degrees * std::acos(-1.0) / 180.0);
  return BRepBuilderAPI_Transform(shape, turn).Shape();
}

// The same body, its round faces before its flat ones: every rim then has the
// disc's side first.
TopoDS_Shape round_first(const TopoDS_Shape& body) {
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (const bool flat : {false, true}) {
    for (TopExp_Explorer ex(body, TopAbs_FACE); ex.More(); ex.Next()) {
      if ((BRepAdaptor_Surface(TopoDS::Face(ex.Current()), false).GetType() == GeomAbs_Plane) == flat) {
        builder.Add(shell, ex.Current());
      }
    }
  }
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  return solid;
}

struct Tool {
  TopoDS_Shape shape;
  bool         cut;
};

// 1 deep, its sides along the radii, at an angle round the disc; a boss reaches
// as far into the disc.
Tool groove(double degrees, double at) { return {turned(sector(19.0, 25.0, degrees), at), true}; }
Tool boss(double degrees, double at) { return {turned(sector(19.0, 25.0, degrees), at), false}; }
// 10 wide and 5 deep.
Tool wide_notch(double at) { return {turned(block(10.0, -5.0, 5.0), at), true}; }

TopoDS_Shape disc() { return combined(cylinder(), plate(3.0), false, true); }

// The disc with its side in two faces parted at `from` and half a turn on, the
// second one's rim run against the first one's or on from it.
TopoDS_Shape disc_of_two_sides(double from, bool against) {
  BRepBuilderAPI_MakeWire outline;
  outline.Add(arc(20.0, from, from + 180.0));
  outline.Add(against ? arc(20.0, from + 360.0, from + 180.0) : arc(20.0, from + 180.0, from + 360.0));
  CHECK(outline.IsDone());
  return combined(prism(outline.Wire(), 12.0), plate(3.0), false, false);
}

enum class Faces { AsMade, RoundFirst };

// The rim of `whole`, broken by the tools into `edges` edges, rounded and
// chamfered by 1.5.
void check_rims(const char* what, const TopoDS_Shape& whole, const std::vector<Tool>& tools, std::size_t edges,
                bool merge = true, Faces faces = Faces::AsMade) {
  CHECK(port::valid(whole));
  TopoDS_Shape body = whole;
  for (const Tool& tool : tools) {
    if (!body.IsNull()) {
      body = combined(body, tool.shape, tool.cut, merge);
    }
  }
  if (faces == Faces::RoundFirst && !body.IsNull()) {
    body = round_first(body);
  }
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  CHECK(rim_of(body).size() == edges);
  const double before = port::volume_of(body);
  for (const bool chamfer : {false, true}) {
    const auto dressed = [chamfer](const TopoDS_Shape& shape) {
      return chamfer ? port::chamfered(shape, rim_of(shape), 1.5) : port::rounded(shape, rim_of(shape), 1.5);
    };
    TopoDS_Shape exact = dressed(whole);
    CHECK(port::valid(exact));
    for (const Tool& tool : tools) {
      if (!exact.IsNull()) {
        exact = combined(exact, tool.shape, tool.cut, false);
      }
    }
    const TopoDS_Shape result = dressed(body);
    CHECK(!exact.IsNull());
    CHECK(port::valid(result));
    if (exact.IsNull() || result.IsNull()) {
      continue;
    }
    const double wanted = port::volume_of(exact);
    const double volume = port::volume_of(result);
    std::printf("%s, %s: volume %.6f of %.6f, %d faces, tolerance %.1e\n", what, chamfer ? "chamfer" : "fillet", volume,
                wanted, port::count_of(result, TopAbs_FACE), port::max_tolerance(result));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(port::count_of(result, TopAbs_SHELL) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3);
    CHECK(port::max_tolerance(result) <= 1e-3);
    // The input as it was.
    CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
  }
}

void test_two_rims_between_a_groove_and_a_notch() {
  for (const Faces faces : {Faces::AsMade, Faces::RoundFirst}) {
    std::printf("%s\n", faces == Faces::AsMade ? "faces as the boolean gives them" : "round faces first");
    check_rims("groove and notch", disc(), {groove(40.0, 0.0), wide_notch(180.0)}, 2, true, faces);
    check_rims("two grooves", disc(), {groove(40.0, 0.0), groove(40.0, 180.0)}, 2, true, faces);
  }
  check_rims("groove and notch close to it", disc(), {groove(40.0, 0.0), wide_notch(70.0)}, 2);
}

void test_gap_wider_than_a_quarter_turn_between_two_rims() {
  check_rims("100 degrees and a notch", disc(), {groove(100.0, 0.0), wide_notch(180.0)}, 2);
  check_rims("150 degrees and 40", disc(), {groove(150.0, 0.0), groove(40.0, 180.0)}, 2);
  check_rims("100 degrees twice", disc(), {groove(100.0, 0.0), groove(100.0, 180.0)}, 2);
}

void test_boss_with_its_sides_along_the_radii() {
  for (const double degrees : {30.0, 40.0, 100.0, 150.0, 230.0}) {
    std::printf("%g degrees\n", degrees);
    check_rims("boss", disc(), {boss(degrees, 0.0)}, 1);
  }
  check_rims("boss, rim in three edges", disc_of_two_sides(90.0, false), {boss(40.0, 0.0)}, 3, false);
}

void test_two_rims_past_bosses() {
  check_rims("boss and groove", disc(), {boss(40.0, 0.0), groove(40.0, 180.0)}, 2);
  check_rims("two square bosses", disc(), {{block(10.0, -1.0, 5.0), false}, {turned(block(10.0, -1.0, 5.0), 180.0), false}}, 2);
}

void test_rims_whose_curves_run_against_each_other() {
  check_rims("two grooves", disc_of_two_sides(0.0, true), {groove(40.0, 0.0), groove(40.0, 180.0)}, 2, false);
}

// A plate's outline: a round head of radius 20 about the disc's axis, `degrees` round,
// its sides tangent to it and running together to a neck.
TopoDS_Wire head(double degrees) {
  const double h = 0.5 * degrees;
  const double a = h * std::acos(-1.0) / 180.0;
  const auto   neck = [&](double side) {
    const gp_Pnt p = polar(20.0, side * h);
    return gp_Pnt(p.X() + side * 30.0 * std::cos(a), p.Y() - 30.0 * std::sin(a), 0.0);
  };
  BRepBuilderAPI_MakeWire outline;
  outline.Add(arc(20.0, -h, h));
  outline.Add(BRepBuilderAPI_MakeEdge(polar(20.0, h), neck(1.0)).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(neck(1.0), neck(-1.0)).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(neck(-1.0), polar(20.0, -h)).Edge());
  CHECK(outline.IsDone());
  return outline.Wire();
}

// A boss of radius 7.5 under the head, its foot, a closed circle, chamfered by 13: the
// contact, 20.5 from the axis, runs beyond the plate over all of the head, whose side
// grows down to the cut, more than half a turn of a circle. With the boss's seam, the
// spine's start, in that gap (0, and 115 where the head ends) the cut runs over the
// start of the boss's contact (W-375); at 180 it does not. (The quarter turn that was
// reported is in geometry.suite.chamfer_overflow.) A head of less than half a turn is
// the second one. The volume is that of a wide plate's boss chamfered and cut by the
// outline.
//
// With the seam at the head's end the cut crosses the head's edge at the spine's very
// start; found 1e-7 mm before it, a piece that long was split off there, and the body
// lost 7482 mm3 (W-390). The boundary: the seam 0.00003 mm from it on either side and
// 0.00009, inside the 0.0001 within which the crossing is taken at the start, and
// 0.0002. At 0.00009 the section there lies 0.00024 from the cut's corner, 20 from the
// axis, and the vertices are up to 0.0015 wide.
void test_foot_of_a_boss_under_a_round_head() {
  // (By Gauss's points on each face: volume_of's 1e-9 is an estimate, and with a wire
  // that starts a period on it was 0.0023 off for a body that is exact, W-390.)
  const auto volume_by_points = [](const TopoDS_Shape& shape) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(shape, props, true);
    return props.Mass();
  };
  gp_Trsf down;
  down.SetTranslation(gp_Vec(0, 0, -14.0));
  const TopoDS_Shape wide     = BRepPrimAPI_MakeBox(gp_Pnt(-60, -90, 0), gp_Pnt(60, 40, 17)).Shape();
  const auto         bevelled = [](const TopoDS_Shape& top, double seam) {
    const gp_Ax2       axes(gp_Pnt(0, -20, -14), gp_Dir(0, 0, 1), gp_Dir(gp_Vec(polar(0.0, 0.0), polar(1.0, seam))));
    const TopoDS_Shape body = combined(top, BRepPrimAPI_MakeCylinder(axes, 7.5, 14.0).Shape(), false, false);
    const auto         foot = port::edges_where(body, [](const gp_Pnt& p) {
      return std::abs(p.Z()) < 1e-6 && std::abs(std::hypot(p.X(), p.Y() + 20.0) - 7.5) < 1e-6;
    });
    CHECK(foot.size() == 1);
    return port::chamfered(body, foot, 13.0);
  };
  const TopoDS_Shape whole = bevelled(wide, 180.0);
  CHECK(port::valid(whole));
  if (whole.IsNull()) {
    return;
  }
  // The seam's angle, how far round the boss it lies from there in mm, and the widest
  // tolerance.
  struct Seam {
    double degrees;
    double by;
    double widest = 1e-3;
  };
  const std::vector<Seam> more_than_half = {{180.0, 0.0},    {0.0, 0.0},      {115.0, 0.0},   {-115.0, 0.0},
                                            {115.0, 3e-5},   {115.0, -3e-5},  {-115.0, 3e-5}, {-115.0, -3e-5},
                                            {115.0, -9e-5, 2e-3},             {-115.0, -9e-5, 2e-3},
                                            {115.0, 2e-4},   {115.0, -2e-4},  {-115.0, 2e-4}, {-115.0, -2e-4}};
  const std::vector<Seam> less_than_half = {{85.0, 0.0}, {-85.0, 0.0}, {85.0, 3e-5}, {-85.0, -3e-5}};
  for (const double degrees : {230.0, 170.0}) {
    const TopoDS_Shape column = BRepBuilderAPI_Transform(prism(head(degrees), 31.0), down).Shape();
    const double       wanted = volume_by_points(BRepAlgoAPI_Common(whole, column).Shape());
    for (const Seam& seam : degrees > 180.0 ? more_than_half : less_than_half) {
      const double       at     = seam.degrees + seam.by / 7.5 * 180.0 / std::acos(-1.0);
      // (An outline of its own: the chamfer widens the vertices of the body it is given.)
      const TopoDS_Shape result = bevelled(prism(head(degrees), 17.0), at);
      CHECK(port::valid(result));
      if (result.IsNull()) {
        continue;
      }
      const double volume = volume_by_points(result);
      std::printf("round head of %g, the boss's seam at %g and %g mm: valid %d, volume %.6f of %.6f, tolerance %.1e\n",
                  degrees, seam.degrees, seam.by, port::valid(result), volume, wanted, port::max_tolerance(result));
      CHECK(port::count_of(result, TopAbs_SOLID) == 1);
      CHECK(std::abs(volume - wanted) <= 1e-3);
      CHECK(port::max_tolerance(result) <= seam.widest);
    }
  }
}

void test_mouth_of_a_bore_with_two_grooves() {
  check_rims("bore", combined(plate(12.0), cylinder(), true, true),
             {{sector(18.0, 21.0, 100.0), true}, {turned(sector(18.0, 21.0, 60.0), 180.0), true}}, 2);
}

} // namespace

MITCAD_PORT_TEST("8294", test_two_rims_between_a_groove_and_a_notch);
MITCAD_PORT_TEST("8294", test_gap_wider_than_a_quarter_turn_between_two_rims);
MITCAD_PORT_TEST("8294", test_boss_with_its_sides_along_the_radii);
MITCAD_PORT_TEST("8294", test_two_rims_past_bosses);
MITCAD_PORT_TEST("8294", test_rims_whose_curves_run_against_each_other);
MITCAD_PORT_TEST("8294", test_mouth_of_a_bore_with_two_grooves);
MITCAD_PORT_TEST("8294", test_foot_of_a_boss_under_a_round_head);
