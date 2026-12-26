// SPDX-License-Identifier: MIT
// Port patch 3599: thick solids with sharp joins where a kept face meets its
// neighbours only along smooth edges and the neighbours' offsets are cut by
// the removed face or by each other (mitcad#3599).
//
// The intersection join enlarges the offset of each face that has an
// intersection with a neighbour or a removed face, extends the images of
// the smooth edges at the vertices of those faces, cuts them where they
// cross the other intersections, and builds the faces' loops again from
// those pieces. A face whose edges are all smooth was not enlarged and kept
// its own offset edges: the neighbours' loops used the cut pieces, the face
// its own edges, the inside of the wall was not sewn along them, the
// unwinding dropped every shell, and the thick solid was not done. Now such
// a face's loops are made again from its edges' images too, as an enlarged
// face's are.
//
// - The plate of the reported body: 80 x 80 x 20 from z = 0, its corners cut
//   by cylinders of 30 about the corners' upright axes, the cuts' top and
//   bottom edges rounded with 10, half the thickness: a full round, the two
//   roundings of a corner one torus (40, 10) about the corner's axis at
//   z = 10, built here as the box less, at each corner, the cylinder of 40
//   less that torus. The four end faces (each a disc of 10 at x = +-40 or
//   y = +-40) are open; the top's edges are the roundings' smooth edges, the
//   top meets each end face only in a point, the tip of a cusp between two
//   roundings. Inside 2 mm: one valid solid, its volume the same with the
//   rounded join (every edge between the kept faces is smooth, so both joins
//   give one wall), and the body less it is the cavity built by hand (the
//   same construction 16 high from z = 2 with the torus (40, 8)).
// - A box 40 x 30 x 20 whose four bottom edges are rounded with 4 (the
//   upright edges sharp: the roundings meet in mitres), the top open: the
//   bottom meets only the roundings. Inside 2 mm: one valid solid, and the
//   body less it is the cavity built by hand (the box 36 x 26 x 18 from
//   (2, 2, 2), its bottom edges rounded with 2).
// Without the patch neither thick solid is done.

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTol  = 1e-7;
constexpr double kWall = 2.0;

// A null shape where the boolean fails.
TopoDS_Shape cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut maker(a, b);
  if (!maker.IsDone() || maker.HasErrors()) {
    std::fprintf(stderr, "cut failed\n");
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// The plate from z = z0, `h` high, less at each corner the cylinder of 40
// less the torus (40, r) at mid height, r = h / 2: with r = 10 the plate
// whose cuts of 30 are rounded with 10 on both sides, a full round. With
// z0 = 2, h = 16, r = 8: the cavity of that plate hollowed by 2 inside (the
// inside of the wall along a rounding is the torus about the same axis
// circle, 2 smaller across).
TopoDS_Shape plate(double z0, double h, double r) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-40, -40, z0), 80, 80, h).Shape();
  const double corners[4][2] = {{40, 40}, {-40, 40}, {-40, -40}, {40, -40}};
  for (const auto& c : corners) {
    const TopoDS_Shape cylinder =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(c[0], c[1], z0), gp::DZ()), 40, h).Shape();
    const TopoDS_Shape torus =
      BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(c[0], c[1], z0 + h / 2), gp::DZ()), 40, r).Shape();
    const TopoDS_Shape tool = cut(cylinder, torus);
    if (tool.IsNull()) {
      return TopoDS_Shape();
    }
    body = cut(body, tool);
    if (body.IsNull()) {
      return TopoDS_Shape();
    }
  }
  ShapeUpgrade_UnifySameDomain unify(body);
  unify.Build();
  return unify.Shape();
}

// The planar faces whose centre of mass passes the test.
NCollection_List<TopoDS_Shape> planes_where(const TopoDS_Shape& shape, bool (*keep)(const gp_Pnt&)) {
  NCollection_List<TopoDS_Shape> faces;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() != GeomAbs_Plane) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    if (keep(props.CentreOfMass())) {
      faces.Append(it.Current());
    }
  }
  return faces;
}

// The body hollowed inside by the wall, `open` open; a null shape where the
// thick solid fails or throws.
TopoDS_Shape thick(const TopoDS_Shape& body, const NCollection_List<TopoDS_Shape>& open, GeomAbs_JoinType join) {
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, open, -kWall, kTol, BRepOffset_Skin, false, false, join, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "thick solid: %s\n", failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "thick solid: not done (error %d)\n", static_cast<int>(maker.MakeOffset().Error()));
    return TopoDS_Shape();
  }
  return maker.Shape();
}

bool inside(const TopoDS_Shape& solid, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(solid, p, 1e-7);
  return classifier.State() == TopAbs_IN;
}

bool end_face_centre(const gp_Pnt& p) {
  return std::abs(p.Z() - 10) < 1e-6
         && ((std::abs(std::abs(p.X()) - 40) < 1e-6 && std::abs(p.Y()) < 1e-6)
             || (std::abs(std::abs(p.Y()) - 40) < 1e-6 && std::abs(p.X()) < 1e-6));
}

bool at_top(const gp_Pnt& p) {
  return std::abs(p.Z() - 20) < 1e-6;
}

void test_full_round_plate_with_its_end_faces_open() {
  const TopoDS_Shape body = plate(0, 20, 10);
  CHECK(port::valid(body) && port::count_of(body, TopAbs_SOLID) == 1);
  const NCollection_List<TopoDS_Shape> ends = planes_where(body, end_face_centre);
  CHECK(ends.Extent() == 4);
  const TopoDS_Shape cavity = plate(2, 16, 8);
  CHECK(port::valid(cavity));
  if (!port::valid(body) || ends.Extent() != 4 || !port::valid(cavity)) {
    return;
  }
  const TopoDS_Shape sharp   = thick(body, ends, GeomAbs_Intersection);
  const TopoDS_Shape rounded = thick(body, ends, GeomAbs_Arc);
  CHECK(port::valid(sharp));
  CHECK(port::valid(rounded));
  if (!port::valid(sharp)) {
    return;
  }
  CHECK(port::count_of(sharp, TopAbs_SOLID) == 1);
  const double wall = port::volume_of(sharp);
  const double hollow = port::volume_of(body) - wall;
  std::printf("full round plate: wall %.6f, hollow %.6f, cavity by hand %.6f\n", wall, hollow,
              port::volume_of(cavity));
  CHECK(std::abs(hollow - port::volume_of(cavity)) < 1e-3);
  if (port::valid(rounded)) {
    CHECK(std::abs(port::volume_of(rounded) - wall) < 1e-3);
    CHECK(port::count_of(rounded, TopAbs_SOLID) == 1);
    CHECK(port::count_of(rounded, TopAbs_FACE) == 16);
    CHECK(port::max_tolerance(rounded) < 1e-4);
  }
  // The top's wall 2 thick, hollow beneath it and in the arms, the end
  // faces open (the wall a ring of 8 to 10 round the arm's axis).
  CHECK(inside(sharp, gp_Pnt(0, 0, 19)));
  CHECK(!inside(sharp, gp_Pnt(0, 0, 17)));
  CHECK(!inside(sharp, gp_Pnt(39, 0, 10)));
  CHECK(inside(sharp, gp_Pnt(39.9, 0, 19)));
  CHECK(!inside(sharp, gp_Pnt(39.9, 0, 17.5)));
  // Across each cut at mid height, from the corner's axis: the body's
  // surface at 30, the inside of the wall at 32 (the torus (40, 8)).
  for (const double s : {1.0, -1.0}) {
    for (const double t : {1.0, -1.0}) {
      const auto at = [&](double d) {
        return gp_Pnt(s * (40 - d / std::sqrt(2.0)), t * (40 - d / std::sqrt(2.0)), 10);
      };
      CHECK(!inside(sharp, at(29.9)));
      CHECK(inside(sharp, at(30.1)));
      CHECK(inside(sharp, at(31.9)));
      CHECK(!inside(sharp, at(32.1)));
    }
  }
}

void test_box_with_rounded_bottom_edges_open_at_the_top() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(40, 30, 20).Shape();
  const TopoDS_Shape body =
    port::rounded(box, port::edges_where(box, [](const gp_Pnt& p) { return std::abs(p.Z()) < 1e-6; }), 4);
  const TopoDS_Shape inner = BRepPrimAPI_MakeBox(gp_Pnt(2, 2, 2), 36, 26, 18).Shape();
  const TopoDS_Shape cavity =
    port::rounded(inner, port::edges_where(inner, [](const gp_Pnt& p) { return std::abs(p.Z() - 2) < 1e-6; }), 2);
  CHECK(port::valid(body));
  CHECK(port::valid(cavity));
  if (!port::valid(body) || !port::valid(cavity)) {
    return;
  }
  const NCollection_List<TopoDS_Shape> top = planes_where(body, at_top);
  CHECK(top.Extent() == 1);
  const TopoDS_Shape sharp = thick(body, top, GeomAbs_Intersection);
  CHECK(port::valid(sharp));
  if (!port::valid(sharp)) {
    return;
  }
  CHECK(port::count_of(sharp, TopAbs_SOLID) == 1);
  const double hollow = port::volume_of(body) - port::volume_of(sharp);
  std::printf("box rounded at the bottom: wall %.6f, hollow %.6f, cavity by hand %.6f\n", port::volume_of(sharp),
              hollow, port::volume_of(cavity));
  CHECK(std::abs(hollow - port::volume_of(cavity)) < 1e-3);
  CHECK(inside(sharp, gp_Pnt(20, 15, 1)));
  CHECK(!inside(sharp, gp_Pnt(20, 15, 3)));
  CHECK(inside(sharp, gp_Pnt(1, 15, 10)));
  CHECK(!inside(sharp, gp_Pnt(3, 15, 19.5)));
}

} // namespace

MITCAD_PORT_TEST("3599", test_full_round_plate_with_its_end_faces_open);
MITCAD_PORT_TEST("3599", test_box_with_rounded_bottom_edges_open_at_the_top);
