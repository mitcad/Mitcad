// SPDX-License-Identifier: MIT
// Port patch 2631 (mitcad#2631, GitHub mitcad/Mitcad#767): the wall of a
// drafted boss with ribs moved out of the material by the offset of the
// body, as Offset Face moves whole faces (Skin, the intersection join, the
// wall alone offset, every other face 0).
//
// A boss drafted 2 degrees (radius 3 at its foot, 10 high, its seam at +x)
// on a plate, with a rib 0.9 thick and 7 high (its top below the boss's
// top), its sides drafted 1 degree, at an angle about the boss's axis. A
// rib's side is a plane parallel to the axis; it cuts the offset of the
// boss's cone in one curve over both sides of the axis. Where the plane
// crosses the half-plane of the cone's seam (a rib at 90 degrees: its side
// x = +0.45), the section came in two pieces, one on each side of the axis,
// and the piece kept by the angle was the far one: the rib's side and top
// were trimmed 5.3 mm across the boss and the offset of 0.6 out gave no
// shape, an invalid one or the boss and rib alone (267.2 mm3), at every rib
// angle tried. And the reported shape: a shelled box with the boss on its
// floor, two ribs up to the box's walls, one short rib and a hole drafted 1
// degree down the boss (before: a solid without the box's cavity, 43814
// mm3).
// Expected: one valid solid, of the volume of the same body built with the
// boss's cone grown (or shrunk) by the distance along its normal (so its
// radius by the distance over the cosine of the draft); 0.6 into the
// material as well, which worked before.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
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
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cone.hxx>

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

// A rib along `angle` (degrees) about (cx, cy) from s0 to s1 out from the
// axis at the face (z = z0), half its thickness hw there, its top 7 above
// the face, its four sides drafted 1 degree, from 0.5 below the face.
TopoDS_Shape rib(double cx, double cy, double z0, double angle, double s0, double s1, double hw) {
  const double t  = std::tan(degrees(1.0));
  const double ux = std::cos(degrees(angle));
  const double uy = std::sin(degrees(angle));
  // The bottom grown by the draft, the top narrowed by it.
  const double heights[2] = {z0 - 0.5, z0 + 7.0};
  const double grows[2]   = {0.5 * t, -7.0 * t};
  std::vector<std::vector<gp_Pnt>> levels;
  for (int k = 0; k < 2; ++k) {
    const double g        = grows[k];
    const double along[4] = {s0 - g, s1 + g, s1 + g, s0 - g};
    const double across[4] = {-hw - g, -hw - g, hw + g, hw + g};
    std::vector<gp_Pnt> corners;
    for (int i = 0; i < 4; ++i) {
      corners.emplace_back(cx + along[i] * ux - across[i] * uy, cy + along[i] * uy + across[i] * ux, heights[k]);
    }
    levels.push_back(corners);
  }
  return hexahedron(levels[0], levels[1]);
}

// The boss's post about (cx, cy) on the face at z0, radius 3 there, drafted
// 2 degrees, 10 high, from 0.5 below the face; its cone grown by `grow`
// along its normal. Its seam at +x.
TopoDS_Shape post(double cx, double cy, double z0, double grow) {
  const double t = std::tan(degrees(2.0));
  const double g = grow / std::cos(degrees(2.0));
  return BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(cx, cy, z0 - 0.5), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)),
                              3.0 + 0.5 * t + g, 3.0 - 10.0 * t + g, 10.5)
    .Shape();
}

// A plate 40 x 40 x 2 (its top at z = 0) with the post and one rib at
// `angle`.
TopoDS_Shape plate_body(double angle, double grow) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, -2), 40, 40, 2).Shape();
  body = fused(body, post(0, 0, 0, grow));
  return unified(fused(body, rib(0, 0, 0, angle, 1.5, 6.0, 0.45)));
}

// The reported shape: a box 70.08 x 62.52 x 10 shelled 2 (open at the top),
// the post on its floor at (35.81, 31.69), ribs up to the walls at 21 and
// 261 degrees, a short rib at 141 degrees, and a hole 2.6 across at the
// post's top, drafted 1 degree, down to the floor.
TopoDS_Shape box_body(double grow) {
  const double       cx    = 35.81;
  const double       cy    = 31.69;
  const TopoDS_Shape inner = BRepPrimAPI_MakeBox(gp_Pnt(-24.25, -20.92, 2), 66.08, 58.52, 9).Shape();
  TopoDS_Shape body = BRepAlgoAPI_Cut(BRepPrimAPI_MakeBox(gp_Pnt(-26.25, -22.92, 0), 70.08, 62.52, 10).Shape(),
                                      inner)
                        .Shape();
  body = fused(body, post(cx, cy, 2, grow));
  body = fused(body, BRepAlgoAPI_Common(rib(cx, cy, 2, 21, 1.5, 70, 0.45), inner).Shape());
  body = fused(body, rib(cx, cy, 2, 141, 1.5, 6, 0.45));
  body = fused(body, BRepAlgoAPI_Common(rib(cx, cy, 2, 261, 1.5, 70, 0.45), inner).Shape());
  const double t = std::tan(degrees(1.0));
  const TopoDS_Shape hole =
    BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(cx, cy, 2), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 1.3 - 10 * t, 1.3 + 0.5 * t,
                         10.5)
      .Shape();
  return unified(BRepAlgoAPI_Cut(body, hole).Shape());
}

// The post's wall: the cone of radius above 2 (the hole's is below 1.5).
TopoDS_Face wall_of(const TopoDS_Shape& body) {
  for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(faces.Current()));
    if (surface.GetType() == GeomAbs_Cone && surface.Cone().RefRadius() > 2.0) {
      return TopoDS::Face(faces.Current());
    }
  }
  return TopoDS_Face();
}

// The body with its post's wall moved `distance` out of the material, every
// other face at 0; null when it fails.
// The solid of a compound that holds one, as the booleans and the face merge
// give their results; other shapes as they are. OCCT's offset makes a solid
// of its closed shell only for a solid (a compound gave the shell alone), so
// MitCad's Offset Face gives it the solid too (faceops.cpp, offset_input).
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

// The body's post's wall moved: one valid solid of the expected body's
// volume.
void check_moved(const TopoDS_Shape& body, const TopoDS_Shape& expected, double distance, const char* what) {
  CHECK(port::valid(body) && port::valid(expected));
  const TopoDS_Shape result = moved(body, distance, what);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  if (port::count_of(result, TopAbs_SOLID) != 1) {
    std::fprintf(stderr, "%s, %+.1f: the body a shape of type %d, the result of type %d: %d solids, %d shells, %d faces\n",
                 what, distance, static_cast<int>(body.ShapeType()), static_cast<int>(result.ShapeType()),
                 port::count_of(result, TopAbs_SOLID), port::count_of(result, TopAbs_SHELL),
                 port::count_of(result, TopAbs_FACE));
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  const double v    = port::volume_of(result);
  const double want = port::volume_of(expected);
  if (std::abs(v - want) > 1e-6 * want) {
    std::fprintf(stderr, "%s, %+.1f: %.4f mm3, expected %.4f\n", what, distance, v, want);
  }
  CHECK(std::abs(v - want) <= 1e-6 * want);
}

void test_rib_beside_drafted_boss() {
  // Before, out: no shape at 0 degrees (nor at 261, the box's second rib),
  // the boss and rib alone at 90, an invalid shape at 141; in: right at every
  // angle. DRAW: 3582.43 mm3 out, 3375.83 in, at every angle, so that one
  // expected body does for the three.
  const TopoDS_Shape grown = plate_body(90.0, 0.6);
  for (const double angle : {0.0, 90.0, 141.0}) {
    char what[64];
    std::snprintf(what, sizeof what, "a rib at %.0f degrees", angle);
    check_moved(plate_body(angle, 0.0), grown, 0.6, what);
  }
  check_moved(plate_body(90.0, 0.0), plate_body(90.0, -0.6), -0.6, "a rib at 90 degrees");
}

void test_box_with_ribs() {
  // DRAW: 13501.40 mm3 out, 13307.90 in (the body 13393.3).
  for (const double distance : {0.6, -0.6}) {
    check_moved(box_body(0.0), box_body(distance), distance, "the shelled box with the boss");
  }
}

} // namespace

MITCAD_PORT_TEST("2631", test_rib_beside_drafted_boss);
MITCAD_PORT_TEST("2631", test_box_with_ribs);
