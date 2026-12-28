// SPDX-License-Identifier: MIT
// Port patch 6727 (mitcad#6727, follow-up of mitcad#6643): the wall of a
// drafted boss beside a rib drawn in a little by the offset of the body, as
// Offset Face moves whole faces (Skin, the intersection join, the wall alone
// offset, every other face 0).
//
// The body of port test 2800, its rib at 8 or 352 degrees about the boss's
// axis: the seam of the boss's cone (at +x) ends on the rib's side, 2.58
// above the plate, and parts the side's crease with the cone in two edges.
// Moved 0.3 in, the seam still ends on that side, 5.90 above the plate. The
// section of the offsets comes in two pieces that part there; each of the
// two edges has one of them as its image. At 352 degrees the lower edge got
// both, as the one nearest to the middles of the pieces, which run on far
// past the body; the boss's wall got no loop, and the offset lost the boss
// and the rib: the bare plate, valid and said to be done (3200.00 mm3, 6
// faces). So too 0.02 in, and with the rib at 8 degrees 0.1 out.
// Expected: one valid solid, of the volume of the same body built with the
// boss's cone moved by the same distance along its normal (3418.99 mm3 for
// 0.3 in).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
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
#include <gp_Ax2.hxx>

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

// A plate 40 x 40 x 2 (its top at z = 0) with the post and one rib at
// `angle`.
TopoDS_Shape plate_body(double angle, double grow) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, -2), 40, 40, 2).Shape();
  body = fused(body, post(grow));
  return unified(fused(body, rib(angle)));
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

void check_moved(double angle, double distance) {
  char what[80];
  std::snprintf(what, sizeof what, "a rib at %.1f degrees, %+.2f", angle, distance);
  const TopoDS_Shape body     = plate_body(angle, 0.0);
  const TopoDS_Shape expected = plate_body(angle, distance);
  CHECK(port::valid(body) && port::valid(expected));
  const TopoDS_Shape result = moved(body, distance, what);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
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
  if (distance == -0.3) {
    CHECK(std::abs(v - 3418.99) <= 0.01);
  }
}

// Before: the bare plate.
void test_rib_below_the_seam_drawn_in() {
  check_moved(352.0, -0.3);
  check_moved(352.0, -0.02);
}

void test_rib_above_the_seam_moved_out() { check_moved(8.0, 0.1); }

// The mirrored body, right without the patch too.
void test_rib_above_the_seam_drawn_in() { check_moved(8.0, -0.3); }

} // namespace

MITCAD_PORT_TEST("6727", test_rib_below_the_seam_drawn_in);
MITCAD_PORT_TEST("6727", test_rib_above_the_seam_moved_out);
MITCAD_PORT_TEST("6727", test_rib_above_the_seam_drawn_in);
