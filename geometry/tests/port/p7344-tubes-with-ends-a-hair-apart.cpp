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

#include <cmath>
#include <cstdio>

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
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GProp_GProps.hxx>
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

void check_solid(const char* what, const TopoDS_Shape& shape, double exact) {
  if (shape.IsNull()) {
    return;
  }
  const double volume = port::volume_of(shape);
  const bool   good   = port::valid(shape) && std::abs(volume - exact) <= 2.0e-4 * exact;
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

} // namespace

MITCAD_PORT_TEST("7344", test_tubes_with_ends_a_hair_apart_cross_from_end_to_end);
