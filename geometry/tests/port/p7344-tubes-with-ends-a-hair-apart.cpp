// SPDX-License-Identifier: MIT
// Port patch 7344 (mitcad#7344): a walked line ends on the border it reaches
// first also where the borders of the two surfaces lie a hair apart.
//
// Patch 7213 left the border chosen before where the line would lie outside
// the other surface by no more than 3.5e-8 in the parameter. The walk takes a
// point on a border only up to 1e-11 outside: it refused the point, went back
// and halved its step, again and again. A line could be given up before its
// end or go to and fro there, by the last digits of the shapes, and the
// section did not close.
//
// Here two like tubes (radius 1, spline faces) bent to 38 about one axis, the
// second beside the first along the axis and turned on by some 1e-11 to 3e-8
// rad. Their sides cross in two arcs from end to end, whose borders lie that
// far apart in the parameter. Which turn shows the fault hangs on the last
// digits: in the OCCT lab 9 of these rows did without the patch, on all four
// shapes, the arcs 1.4e-4 to 0.11 mm too long or short; one common and one
// union were not valid. With it every row is within 5e-5 mm.
//
// Exact: the two arcs lie as far inside 38 as outside it, so together they
// are twice 38 times the angle long, and the common is the lens of the two
// circles turned about the axis (Pappus: the lens's middle is at 38).

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <Adaptor3d_Surface.hxx>
#include <Adaptor3d_TopolTool.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GProp_GProps.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_Surface.hxx>
#include <IntPatch_Intersection.hxx>
#include <IntPatch_WLine.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi   = 3.14159265358979323846;
constexpr double kBend = 38.0; // mm, the axis to the tube's middle; its radius is 1

struct Pair {
  double degrees; // of the bend
  double beside;  // mm, the second tube along the axis
};

constexpr Pair kPairs[] = {{15.0, 1.87}, {15.0, 1.6}, {25.0, 1.87}, {40.0, 1.87}};

// rad, how much further round the second tube starts and ends
constexpr double kApart[] = {0.0,     1.0e-11, 1.5e-11, 2.3e-11, 3.0e-11, 5.0e-11,
                             2.3e-10, 3.0e-10, 5.0e-10, 1.0e-9,  1.0e-8,  3.0e-8};

// The tube, in spline faces.
TopoDS_Shape tube(double angle) {
  const gp_Circ                 circle(gp_Ax2(gp_Pnt(kBend, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 1.0);
  BRepBuilderAPI_MakeWire       wire(BRepBuilderAPI_MakeEdge(circle).Edge());
  BRepBuilderAPI_MakeFace       face(gp_Pln(gp_Ax3(circle.Position())), wire.Wire());
  CHECK(face.IsDone());
  if (!face.IsDone()) {
    return TopoDS_Shape();
  }
  BRepPrimAPI_MakeRevol bent(face.Face(), gp_Ax1(gp::Origin(), gp::DZ()), angle);
  CHECK(bent.IsDone());
  if (!bent.IsDone()) {
    return TopoDS_Shape();
  }
  return BRepBuilderAPI_NurbsConvert(bent.Shape()).Shape();
}

// A straight tube along Z, in spline faces.
TopoDS_Shape straight_tube(double length) {
  const gp_Circ           circle(gp_Ax2(gp::Origin(), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), 1.0);
  BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(circle).Edge());
  BRepBuilderAPI_MakeFace face(gp_Pln(gp_Ax3(circle.Position())), wire.Wire());
  CHECK(face.IsDone());
  if (!face.IsDone()) {
    return TopoDS_Shape();
  }
  BRepPrimAPI_MakePrism straight(face.Face(), gp_Vec(0.0, 0.0, length));
  CHECK(straight.IsDone());
  if (!straight.IsDone()) {
    return TopoDS_Shape();
  }
  return BRepBuilderAPI_NurbsConvert(straight.Shape()).Shape();
}

// The tube's side, by far its largest face.
TopoDS_Shape side_of(const TopoDS_Shape& tube) {
  TopoDS_Shape side;
  double       largest = 0.0;
  for (TopExp_Explorer face(tube, TopAbs_FACE); face.More(); face.Next()) {
    const double area = port::area_of(face.Current());
    if (area > largest) {
      largest = area;
      side    = face.Current();
    }
  }
  return side;
}

TopoDS_Shape result_of(BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object, const TopoDS_Shape& tool) {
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

void check_solid(const char* what, const TopoDS_Shape& shape, double exact, double limit = 2.0e-4) {
  if (shape.IsNull()) {
    return;
  }
  const double volume = port::volume_of(shape);
  const bool   good   = port::valid(shape) && std::abs(volume - exact) <= limit * exact;
  if (!good) {
    std::printf("  %s: %.6f mm3 (expected %.6f), %s\n", what, volume, exact, port::valid(shape) ? "valid" : "not valid");
  }
  CHECK(good);
}

void test_tubes_with_ends_a_hair_apart_cross_from_end_to_end() {
  for (const Pair& pair : kPairs) {
    const double       angle = pair.degrees * kPi / 180.0;
    const double       half  = 0.5 * pair.beside;
    const double       lens  = 2.0 * std::acos(half) - pair.beside * std::sqrt(1.0 - half * half);
    const double       bend  = kBend * angle;
    const TopoDS_Shape first = tube(angle);
    if (first.IsNull()) {
      continue;
    }
    for (const double apart : kApart) {
      gp_Trsf turn, lift;
      turn.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), apart);
      lift.SetTranslation(gp_Vec(0.0, 0.0, pair.beside));
      const TopoDS_Shape second = BRepBuilderAPI_Copy(first).Shape().Moved(TopLoc_Location(lift * turn));
      for (const bool reversed : {false, true}) {
        const TopoDS_Shape& object = reversed ? second : first;
        const TopoDS_Shape& tool   = reversed ? first : second;
        BRepAlgoAPI_Section section(side_of(object), side_of(tool));
        CHECK(section.IsDone());
        GProp_GProps length;
        BRepGProp::LinearProperties(section.Shape(), length);
        const double off = length.Mass() - 2.0 * bend;
        std::printf("bent %.0f, beside %.2f, ends %.1e rad apart%s: the arcs %.1e mm off\n", pair.degrees, pair.beside,
                    apart, reversed ? ", reversed" : "", off);
        CHECK(std::abs(off) <= 1.0e-4);
        BRepAlgoAPI_Common common;
        BRepAlgoAPI_Cut    cut;
        BRepAlgoAPI_Fuse   fuse;
        check_solid("common", result_of(common, object, tool), lens * bend);
        check_solid("cut", result_of(cut, object, tool), (kPi - lens) * bend);
        check_solid("fuse", result_of(fuse, object, tool), (2.0 * kPi - lens) * bend);
      }
    }
  }
}

// The limit has a part that grows: on a range longer than a full turn the
// room is 1e-11 for each full turn (2 pi) of it. The tubes above are bent by
// 40 degrees at most and meet the fixed part alone. Here the tubes are straight
// and long, and the parameter along them is the length: the borders of their
// sides lie exactly as far apart as the second tube is moved along.
void test_long_tubes_with_ends_just_inside_and_just_outside_the_room() {
  constexpr double kLong   = 1000.0; // mm
  constexpr double kBeside = 1.87;   // mm
  constexpr double kRoom   = 1.0e-11 * kLong / (2.0 * kPi);
  struct Row {
    double rooms; // how far apart the borders are
    double limit; // of the volume, relative
  };
  // Exact on both sides of the room. While Perform had 1e-11 for every range, the
  // walk came to its end in ever smaller steps just inside it, in the OCCT lab
  // some 2e-5 of the volume off, too small or too large by the order of the
  // bodies (W-250).
  constexpr Row      kRows[] = {{0.99, 1.0e-5}, {1.01, 1.0e-5}};
  const double       half    = 0.5 * kBeside;
  const double       lens    = 2.0 * std::acos(half) - kBeside * std::sqrt(1.0 - half * half);
  const TopoDS_Shape first   = straight_tube(kLong);
  if (first.IsNull()) {
    return;
  }
  for (const Row& row : kRows) {
    gp_Trsf along;
    along.SetTranslation(gp_Vec(0.0, kBeside, row.rooms * kRoom));
    const TopoDS_Shape second = BRepBuilderAPI_Copy(first).Shape().Moved(TopLoc_Location(along));
    for (const bool reversed : {false, true}) {
      BRepAlgoAPI_Common common;
      const TopoDS_Shape shared = result_of(common, reversed ? second : first, reversed ? first : second);
      std::printf("straight, ends %.2f rooms apart%s: the common %.1e mm3 off\n", row.rooms, reversed ? ", reversed" : "",
                  shared.IsNull() ? 0.0 : port::volume_of(shared) - lens * kLong);
      check_solid("common", shared, lens * kLong, row.limit);
    }
  }
}

// The same tubes' sides, whose lines show the creeping itself, whatever the
// volume comes to: within the room the walk came to its end by up to 240 halved
// steps, and the points next to the end lay 6e-6 to 6e-5 mm apart (261 to 269
// points for 252). While Perform takes a border as TestArret leaves it, the
// lines are the same on both sides of the room, with chords of 1 mm and more.
void test_lines_of_long_tubes_do_not_creep_to_their_ends() {
  constexpr double                kLong    = 1000.0; // mm
  constexpr double                kRoom    = 1.0e-11 * kLong / (2.0 * kPi);
  constexpr double                kNearest = 0.1; // mm, of two points next to each other
  const TopoDS_Shape              tube     = straight_tube(kLong);
  if (tube.IsNull()) {
    return;
  }
  const occ::handle<Geom_Surface> side = BRep_Tool::Surface(TopoDS::Face(side_of(tube)));
  for (const double rooms : {0.5, 0.99, 1.01}) {
    gp_Trsf along;
    along.SetTranslation(gp_Vec(0.0, 1.87, rooms * kRoom));
    const occ::handle<Geom_Surface>      moved    = occ::down_cast<Geom_Surface>(side->Transformed(along));
    const occ::handle<Adaptor3d_Surface> sides[2] = {new GeomAdaptor_Surface(side), new GeomAdaptor_Surface(moved)};
    for (const int first : {0, 1}) {
      const occ::handle<Adaptor3d_TopolTool> one(new Adaptor3d_TopolTool(sides[first]));
      const occ::handle<Adaptor3d_TopolTool> other(new Adaptor3d_TopolTool(sides[1 - first]));
      IntPatch_Intersection                  section;
      section.SetTolerances(1.0e-7, 1.0e-7, 0.01, 0.01);
      section.Perform(sides[first], one, sides[1 - first], other, 1.0e-7, 1.0e-7);
      CHECK(section.IsDone());
      int    lines = 0, points = 0;
      double chord = kLong;
      for (int i = 1; section.IsDone() && i <= section.NbLines(); ++i) {
        const occ::handle<IntPatch_WLine> line = occ::down_cast<IntPatch_WLine>(section.Line(i));
        if (line.IsNull()) {
          continue;
        }
        ++lines;
        points = std::max(points, line->NbPnts());
        for (int k = 2; k <= line->NbPnts(); ++k) {
          chord = std::min(chord, line->Point(k).Value().Distance(line->Point(k - 1).Value()));
        }
      }
      std::printf("straight, ends %.2f rooms apart%s: %d lines, at most %d points, the shortest chord %.1e mm\n", rooms,
                  first == 1 ? ", reversed" : "", lines, points, chord);
      // (Of tubes this thin and long the intersection finds one of the two lines
      // here, on both sides of the room: another fault, W-250's document names it.)
      CHECK(lines > 0);
      CHECK(chord >= kNearest);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7344", test_tubes_with_ends_a_hair_apart_cross_from_end_to_end);
MITCAD_PORT_TEST("7344", test_long_tubes_with_ends_just_inside_and_just_outside_the_room);
MITCAD_PORT_TEST("7344", test_lines_of_long_tubes_do_not_creep_to_their_ends);
