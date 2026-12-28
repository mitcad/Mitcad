// SPDX-License-Identifier: MIT
// Port patch 6643 (mitcad#6643, follow-up of mitcad#6531): the wall of a
// drafted boss beside a rib moved by the offset of the body, as Offset Face
// moves whole faces (Skin, the intersection join, the wall alone offset,
// every other face 0).
//
// The body of port test 2800, its rib at 8 or 352 degrees about the boss's
// axis: the seam of the boss's cone (at +x) ends on the rib's side, 2.58
// above the plate. Moved 0.6 in, the rib's side would meet the seam only at
// 9.21, past its own end at the rib's top (7): the seam ends on the top's
// circle instead. That crossing was not made. The offset was refused (port
// patch 6531), and before that gave an invalid shape at 8 degrees.
// Expected: one valid solid, of the volume of the same body built with the
// boss's cone moved by the same distance along its normal (3375.83 mm3).
//
// The same step from one section to another by other ways:
// - the rib's top sloping along it: its section with the cone is an ellipse;
// - its edge beside the seam bevelled by 0.05: the seam ends on the bevel,
//   whose whole image lies past the bevel's own edge;
// - the wall 0.3 out: from the rib's side down onto the plate;
// - the rib at 6 or 354 degrees, the wall 0.6 out: from the rib's top down
//   onto its side, whose section comes in two pieces that meet on the seam.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepLib.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

double degrees(double angle) { return angle * kPi / 180.0; }

TopoDS_Shape unified(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.Build();
  return unify.Shape();
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) { return BRepAlgoAPI_Fuse(a, b).Shape(); }

// A solid of six planar faces from four points at its bottom and the four
// above them at its top, in the same order.
TopoDS_Shape hexahedron(const std::vector<gp_Pnt>& bottom, const std::vector<gp_Pnt>& top) {
  std::vector<std::vector<gp_Pnt>> quads{{bottom[0], bottom[1], bottom[2], bottom[3]},
                                         {top[3], top[2], top[1], top[0]}};
  for (std::size_t i = 0; i < 4; ++i) {
    const std::size_t j = (i + 1) % 4;
    quads.push_back({bottom[i], top[i], top[j], bottom[j]});
  }
  BRepBuilderAPI_Sewing sewing(1e-6);
  for (const std::vector<gp_Pnt>& quad : quads) {
    BRepBuilderAPI_MakePolygon polygon(quad[0], quad[1], quad[2], quad[3], true);
    sewing.Add(BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face());
  }
  sewing.Perform();
  TopExp_Explorer shells(sewing.SewedShape(), TopAbs_SHELL);
  if (!shells.More()) {
    return TopoDS_Shape();
  }
  TopoDS_Solid solid = BRepBuilderAPI_MakeSolid(TopoDS::Shell(shells.Current())).Solid();
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

// A rib along `angle` (degrees) about the origin from 1.5 to 6 out from the
// axis at the plate's top (z = 0), 0.9 thick there, its top 7 above it, its
// four sides drafted 1 degree, from 0.5 below the plate's top.
TopoDS_Shape rib(double angle) {
  const double t  = std::tan(degrees(1.0));
  const double ux = std::cos(degrees(angle));
  const double uy = std::sin(degrees(angle));
  const double s0 = 1.5, s1 = 6.0, hw = 0.45;
  // The bottom grown by the draft, the top narrowed by it.
  const double heights[2] = {-0.5, 7.0};
  const double grows[2]   = {0.5 * t, -7.0 * t};
  std::vector<std::vector<gp_Pnt>> levels;
  for (int k = 0; k < 2; ++k) {
    const double g         = grows[k];
    const double along[4]  = {s0 - g, s1 + g, s1 + g, s0 - g};
    const double across[4] = {-hw - g, -hw - g, hw + g, hw + g};
    std::vector<gp_Pnt> corners;
    for (int i = 0; i < 4; ++i) {
      corners.emplace_back(along[i] * ux - across[i] * uy, along[i] * uy + across[i] * ux, heights[k]);
    }
    levels.push_back(corners);
  }
  return hexahedron(levels[0], levels[1]);
}

// The boss's post on the plate's top, radius 3 there, drafted 2 degrees, 10
// high, from 0.5 below it; its cone grown by `grow` along its normal. Its
// seam at +x.
TopoDS_Shape post(double grow) {
  const double t = std::tan(degrees(2.0));
  const double g = grow / std::cos(degrees(2.0));
  return BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0, 0, -0.5), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 3.0 + 0.5 * t + g,
                              3.0 - 10.0 * t + g, 10.5)
    .Shape();
}

// What the rib's top is: flat, falling 5 degrees along the rib, or flat with
// its edge beside the post's seam bevelled by 0.05 at 45 degrees.
enum class Top { Flat, Sloping, Bevelled };

TopoDS_Shape topped_rib(double angle, Top top) {
  if (top == Top::Flat) {
    return rib(angle);
  }
  gp_Trsf tilt, turn, shift;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), degrees(angle));
  TopoDS_Shape above;
  if (top == Top::Sloping) {
    above = BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, 0), 40, 40, 10).Shape();
    tilt.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0)), degrees(5.0));
    shift.SetTranslation(gp_Vec(0, 0, 7));
  } else {
    // The side beside the seam: at -y of the rib above the seam, at +y below.
    const double side = angle < 180.0 ? -1.0 : 1.0;
    const double half = 0.45 - 7.0 * std::tan(degrees(1.0));
    above = BRepPrimAPI_MakeBox(gp_Pnt(-20, side < 0.0 ? -40 : 0, -20), 40, 40, 40).Shape();
    tilt.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), side * degrees(45.0));
    shift.SetTranslation(gp_Vec(0, side * (half - 0.05), 7));
  }
  return BRepAlgoAPI_Cut(rib(angle), BRepBuilderAPI_Transform(above, turn * shift * tilt).Shape()).Shape();
}

// A plate 40 x 40 x 2 (its top at z = 0) with the post and one rib at
// `angle`.
TopoDS_Shape plate_body(double angle, double grow, Top top) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, -2), 40, 40, 2).Shape();
  body = fused(body, post(grow));
  return unified(fused(body, topped_rib(angle, top)));
}

// The solid of a compound that holds one, as the booleans and the face merge
// give their results; other shapes as they are.
TopoDS_Shape solid_of(const TopoDS_Shape& shape) {
  if (shape.ShapeType() != TopAbs_COMPOUND) {
    return shape;
  }
  TopoDS_Iterator it(shape);
  if (!it.More() || it.Value().ShapeType() != TopAbs_SOLID) {
    return shape;
  }
  const TopoDS_Shape only = it.Value();
  it.Next();
  return it.More() ? shape : only;
}

// The post's wall: its cone.
TopoDS_Face wall_of(const TopoDS_Shape& body) {
  for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(faces.Current()));
    if (surface.GetType() == GeomAbs_Cone) {
      return TopoDS::Face(faces.Current());
    }
  }
  return TopoDS_Face();
}

// The body with its post's wall moved `distance` out of the material, every
// other face at 0; null when it fails.
TopoDS_Shape moved(const TopoDS_Shape& shape, double distance, const char* what) {
  const TopoDS_Shape body = solid_of(shape);
  const TopoDS_Face  wall = wall_of(body);
  CHECK(!wall.IsNull());
  if (wall.IsNull()) {
    return TopoDS_Shape();
  }
  BRepOffset_MakeOffset maker;
  maker.Initialize(body, 0.0, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
  maker.SetOffsetOnFace(wall, distance);
  try {
    OCC_CATCH_SIGNALS
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", what, failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone() || maker.Shape().IsNull()) {
    std::fprintf(stderr, "%s: the offset gave no shape (error %d)\n", what, static_cast<int>(maker.Error()));
    return TopoDS_Shape();
  }
  return maker.Shape();
}

void check_moved(double angle, double distance, Top top) {
  const char* const tops[] = {"flat", "sloping", "bevelled"};
  char what[80];
  std::snprintf(what, sizeof what, "a rib at %.0f degrees, its top %s, %+.1f", angle, tops[static_cast<int>(top)],
                distance);
  const TopoDS_Shape body     = plate_body(angle, 0.0, top);
  const TopoDS_Shape expected = plate_body(angle, distance, top);
  CHECK(port::valid(body) && port::valid(expected));
  const TopoDS_Shape result = moved(body, distance, what);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  if (!port::valid(result)) {
    std::fprintf(stderr, "%s: the result is not valid\n", what);
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(expected, TopAbs_FACE));
  const double v    = port::volume_of(result);
  const double want = port::volume_of(expected);
  if (std::abs(v - want) > 1e-6 * want) {
    std::fprintf(stderr, "%s: %.4f mm3, expected %.4f\n", what, v, want);
  }
  CHECK(std::abs(v - want) <= 1e-6 * want);
  if (top == Top::Flat && distance == -0.6) {
    CHECK(std::abs(v - 3375.83) <= 0.01);
  }
}

// Before, each: no offset, but for the last (3540.77 mm3, not valid).
void test_seam_from_the_ribs_side_onto_its_top() {
  check_moved(8.0, -0.6, Top::Flat);
  check_moved(352.0, -0.6, Top::Flat);
}

void test_seam_onto_a_sloping_top() {
  check_moved(8.0, -0.6, Top::Sloping);
  check_moved(352.0, -0.6, Top::Sloping);
}

void test_seam_onto_a_narrow_bevel() {
  check_moved(8.0, -0.6, Top::Bevelled);
  check_moved(352.0, -0.6, Top::Bevelled);
}

void test_seam_from_the_ribs_side_onto_the_plate() {
  check_moved(8.0, 0.3, Top::Flat);
  check_moved(352.0, 0.3, Top::Flat);
}

void test_seam_from_the_ribs_top_onto_its_side() {
  check_moved(6.0, 0.6, Top::Flat);
  check_moved(354.0, 0.6, Top::Flat);
}

} // namespace

MITCAD_PORT_TEST("6643", test_seam_from_the_ribs_side_onto_its_top);
MITCAD_PORT_TEST("6643", test_seam_onto_a_sloping_top);
MITCAD_PORT_TEST("6643", test_seam_onto_a_narrow_bevel);
MITCAD_PORT_TEST("6643", test_seam_from_the_ribs_side_onto_the_plate);
MITCAD_PORT_TEST("6643", test_seam_from_the_ribs_top_onto_its_side);
