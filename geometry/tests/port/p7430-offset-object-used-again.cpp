// SPDX-License-Identifier: MIT
// Port patch 7430 (mitcad#7430): an offset object used again on the same body
// with other ends open.
//
// The kinds the first run gave the body's edges (free border, convex) stayed
// for the next: with an end kept that was open before, its offset and those of
// the faces round it were not intersected, and the wall was not done, with the
// arc join and the sharp one.
//
// The loft is that of port patch 7330: 18 high, in eight faces smooth in each
// other, from a rectangle with round corners (64 x 26, radius 4) up to a circle
// of radius 19.05. Its wall's volume is an integral over the levels of the
// offset rulings, made without OCCT; the walls are measured by their meshes.
// Those open at the top need port patch 7330 as well: without it the offsets of
// two smooth faces come apart past that end, on an object of their own too.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_Mode.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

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

TopoDS_Edge line(double x1, double y1, double x2, double y2, double z) {
  return BRepBuilderAPI_MakeEdge(gp_Pnt(x1, y1, z), gp_Pnt(x2, y2, z)).Edge();
}

// The loft: the circle's pieces run at their ends at one proportion of the speed
// of the outline's pieces below them, so the faces are smooth in each other.
TopoDS_Shape loft() {
  const double foot = 2.0;
  const double top = 20.0;
  BRepBuilderAPI_MakeWire outline;
  outline.Add(arc(28.0, -9.0, foot, 4.0, -kPi / 2.0, 0.0));
  outline.Add(line(32.0, -9.0, 32.0, 9.0, foot));
  outline.Add(arc(28.0, 9.0, foot, 4.0, 0.0, kPi / 2.0));
  outline.Add(line(28.0, 13.0, -28.0, 13.0, foot));
  outline.Add(arc(-28.0, 9.0, foot, 4.0, kPi / 2.0, kPi));
  outline.Add(line(-32.0, 9.0, -32.0, -9.0, foot));
  outline.Add(arc(-28.0, -9.0, foot, 4.0, kPi, 1.5 * kPi));
  outline.Add(line(-28.0, -13.0, 28.0, -13.0, foot));
  const double corner = 4.0 * std::sqrt(2.0);
  double low = 0.0;
  double high = 1.0 / 56.0;
  for (int i = 0; i < 60; ++i) {
    const double c = 0.5 * (low + high);
    const double sum = std::asin(56.0 * c) + std::asin(18.0 * c) + 2.0 * std::asin(corner * c);
    (sum > kPi / 2.0 ? high : low) = c;
  }
  const double half_long = std::asin(56.0 * low);
  const double half_short = std::asin(18.0 * low);
  const double half_corner = std::asin(corner * low);
  BRepBuilderAPI_MakeWire circle;
  double at = -half_short - 2.0 * half_corner;
  for (const double half :
       {half_corner, half_short, half_corner, half_long, half_corner, half_short, half_corner, half_long}) {
    circle.Add(arc(0.0, 0.0, top, 19.05, at, at + 2.0 * half));
    at += 2.0 * half;
  }
  BRepOffsetAPI_ThruSections maker(true, true);
  maker.AddWire(outline.Wire());
  maker.AddWire(circle.Wire());
  maker.Build();
  return maker.IsDone() ? maker.Shape() : TopoDS_Shape();
}

double mesh_volume(const TopoDS_Shape& shape) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, true, false).Shape();
  const BRepMesh_IncrementalMesh mesh(copy, 0.005, false, 5.0 * kPi / 180.0);
  GProp_GProps props;
  BRepGProp::VolumeProperties(copy, props, false, false, true);
  return props.Mass();
}

// One opening of a body with a flat foot and a flat top, and its wall.
struct Opening {
  const char* what;
  bool foot;
  bool top;
  int faces;
  double volume;
};

// The walls 1 inside, one after another, all by one object for each join.
void check_openings(const char* what, const TopoDS_Shape& body, const std::vector<Opening>& openings) {
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  Bnd_Box whole;
  BRepBndLib::Add(body, whole);
  const double middle = 0.5 * (whole.CornerMin().Z() + whole.CornerMax().Z());
  for (const GeomAbs_JoinType join : {GeomAbs_Arc, GeomAbs_Intersection}) {
    BRepOffsetAPI_MakeThickSolid maker;
    for (const Opening& opening : openings) {
      NCollection_List<TopoDS_Shape> open;
      for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
        Bnd_Box box;
        BRepBndLib::Add(f.Current(), box);
        const double low = box.CornerMin().Z();
        if (box.CornerMax().Z() - low < 0.1 && (low > middle ? opening.top : opening.foot)) {
          open.Append(f.Current());
        }
      }
      CHECK(open.Extent() == (opening.foot ? 1 : 0) + (opening.top ? 1 : 0));
      TopoDS_Shape made;
      try {
        OCC_CATCH_SIGNALS
        maker.MakeThickSolidByJoin(body, open, -1.0, 1.0e-6, BRepOffset_Skin, false, false, join);
        if (maker.IsDone()) {
          made = maker.Shape();
        }
      } catch (const Standard_Failure& failure) {
        std::printf("%s open at %s: %s\n", what, opening.what, failure.what());
      }
      const bool done = !made.IsNull();
      CHECK(done);
      if (!done) {
        std::printf("%s open at %s, %s join: not done\n", what, opening.what, join == GeomAbs_Arc ? "arc" : "sharp");
        continue;
      }
      const double volume = mesh_volume(made);
      std::printf("%s open at %s, %s join: valid %d, faces %d, volume %.2f of %.2f\n", what, opening.what,
                  join == GeomAbs_Arc ? "arc" : "sharp", port::valid(made) ? 1 : 0, port::count_of(made, TopAbs_FACE),
                  volume, opening.volume);
      CHECK(port::valid(made));
      CHECK(port::count_of(made, TopAbs_FACE) == opening.faces);
      CHECK(std::abs(volume - opening.volume) < 1.0e-3 * opening.volume);
    }
  }
}

void test_walls_of_a_loft_with_other_ends_open_in_turn() {
  check_openings("a loft to a circle", loft(),
                 {{"both ends", true, true, 18, 2746.8},
                  {"the foot", true, false, 19, 3771.4},
                  {"the top", false, true, 19, 4199.7},
                  {"the foot again", true, false, 19, 3771.4}});
}

void test_walls_of_a_cylinder_with_other_ends_open_in_turn() {
  // radius 10, 11 high: 100 * 11 less 81 times what is left of the height
  check_openings("a cylinder", BRepPrimAPI_MakeCylinder(10.0, 11.0).Shape(),
                 {{"both ends", true, true, 4, 209.0 * kPi},
                  {"the foot", true, false, 5, 290.0 * kPi},
                  {"the top", false, true, 5, 290.0 * kPi},
                  {"both ends again", true, true, 4, 209.0 * kPi}});
}

// The offset of a shape, the other caller: a box, then the open shell of five of
// its faces, whose border edges lie between two faces in the box.
void test_offset_of_a_box_then_of_its_open_shell() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 20.0, 30.0, 18.0).Shape();
  TopoDS_Shell shell;
  BRep_Builder builder;
  builder.MakeShell(shell);
  for (TopExp_Explorer f(box, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box bounds;
    BRepBndLib::Add(f.Current(), bounds);
    if (bounds.CornerMin().Z() < 17.0) {
      builder.Add(shell, f.Current());
    }
  }
  CHECK(port::count_of(shell, TopAbs_FACE) == 5);
  struct Offset {
    const char* what;
    TopoDS_Shape shape;
    int faces;
    double area;
  };
  // 1 outside with sharp corners: 22 x 32 x 20, and 22 x 32 x 19 without a top
  const std::vector<Offset> offsets = {{"the box", box, 6, 3568.0}, {"its shell", shell, 5, 2756.0}};
  BRepOffsetAPI_MakeOffsetShape maker;
  for (const Offset& offset : offsets) {
    maker.PerformByJoin(offset.shape, 1.0, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection);
    CHECK(maker.IsDone());
    if (!maker.IsDone()) {
      std::printf("%s: not done\n", offset.what);
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(maker.Shape(), props);
    std::printf("%s: faces %d, area %.3f of %.3f\n", offset.what, port::count_of(maker.Shape(), TopAbs_FACE),
                props.Mass(), offset.area);
    CHECK(port::count_of(maker.Shape(), TopAbs_FACE) == offset.faces);
    CHECK(std::abs(props.Mass() - offset.area) < 1.0e-3);
  }
}

} // namespace

MITCAD_PORT_TEST("7430", test_walls_of_a_loft_with_other_ends_open_in_turn);
MITCAD_PORT_TEST("7430", test_walls_of_a_cylinder_with_other_ends_open_in_turn);
MITCAD_PORT_TEST("7430", test_offset_of_a_box_then_of_its_open_shell);
