// SPDX-License-Identifier: MIT
// Port patch 4483 (mitcad#4483, follow-up of mitcad#4473 and of patches 4166
// and 4372): a removed face met only tangentially that the offsets of faces
// past its edges cross, with the arc join.
//
// A cylinder of radius 20, 25 tall, its top edge rounded 4 (the flat top a
// disc of radius 16), a notch 4.8 wide and 12.5 deep across the rounded edge
// with its back wall at y 17.0, its top removed, walls 2 inside, Rounded.
// The back wall's offset (y 15) crosses the top inside its outline, and the
// tubes the arc join puts along the notch's inner corner edges (radius 2
// about x +-2.4, y 17) cross the top's edge. Patch 4166 keeps the top as the
// wall's end there with the intersection join only; with the arc join the
// thick solid was done and invalid (9286.59 mm3, the strip along the top's
// edge open), and patch 4473 made it fail with BRepOffset_TangentCapCrossed.
// Now the top stays a cap with its strips: the back wall's offset and the
// tubes, carried on past the notch edges' ends up to the top's plane, end on
// it; the strip along the top's edge ends on the tubes and on the rounding's
// offset. One valid solid of the body's volume less the cavity's: the plain
// body's cavity (the cylinder of radius 18 from z 2 with its top edge
// rounded 2, the disc of radius 16 above it to the top) less the notch grown
// by 2 with round edges and corners.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepOffset_Error.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <Bnd_Box.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

TopoDS_Shape cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut op(a, b);
  CHECK(op.IsDone());
  return op.Shape();
}

TopoDS_Shape fuse(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse op(a, b);
  CHECK(op.IsDone());
  return op.Shape();
}

// The first solid of a shape (the shape itself when it has none).
TopoDS_Shape first_solid(const TopoDS_Shape& shape) {
  const TopExp_Explorer solid(shape, TopAbs_SOLID);
  return solid.More() ? solid.Current() : shape;
}

// A body's planar face at z = h (null where none).
TopoDS_Shape face_at(const TopoDS_Shape& body, double h) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    Bnd_Box box;
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    BRepBndLib::Add(it.Current(), box);
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - h) < 1e-5 && std::abs(z1 - h) < 1e-5) {
      return it.Current();
    }
  }
  return TopoDS_Shape();
}

// The box x0 y0 z0 lx ly lz grown by r, its edges and corners round.
TopoDS_Shape round_box(double x0, double y0, double z0, double lx, double ly, double lz, double r) {
  TopoDS_Shape shape = BRepPrimAPI_MakeBox(gp_Pnt(x0 - r, y0, z0), lx + 2 * r, ly, lz).Shape();
  shape = fuse(shape, BRepPrimAPI_MakeBox(gp_Pnt(x0, y0 - r, z0), lx, ly + 2 * r, lz).Shape());
  shape = fuse(shape, BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0 - r), lx, ly, lz + 2 * r).Shape());
  const double xs[] = {x0, x0 + lx};
  const double ys[] = {y0, y0 + ly};
  const double zs[] = {z0, z0 + lz};
  for (const double x : xs) {
    for (const double y : ys) {
      shape = fuse(shape, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, z0), gp::DZ()), r, lz).Shape());
      for (const double z : zs) {
        shape = fuse(shape, BRepPrimAPI_MakeSphere(gp_Pnt(x, y, z), r).Shape());
      }
    }
    for (const double z : zs) {
      shape = fuse(shape, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y0, z), gp::DY()), r, ly).Shape());
    }
  }
  for (const double y : ys) {
    for (const double z : zs) {
      shape = fuse(shape, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x0, y, z), gp::DX()), r, lx).Shape());
    }
  }
  return shape;
}

void test_round_top_notch_arc_join_inside() {
  const double back = 17.0;
  TopoDS_Shape body = BRepPrimAPI_MakeCylinder(20.0, 25.0).Shape();
  body = port::rounded(body, port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z() - 25.0) < 1e-6; }),
                       4.0);
  body = cut(body, BRepPrimAPI_MakeBox(gp_Pnt(-2.4, back, 12.5), 4.8, 22.4 - back, 12.5).Shape());
  CHECK(port::valid(body));
  const double body_volume = port::volume_of(body);

  TopoDS_Shape inner = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 2.0), gp::DZ()), 18.0, 21.0).Shape();
  inner = port::rounded(inner, port::edges_where(inner, [](const gp_Pnt& p) { return std::abs(p.Z() - 23.0) < 1e-6; }),
                        2.0);
  inner = fuse(inner, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 23.0), gp::DZ()), 16.0, 2.0).Shape());
  const TopoDS_Shape cavity = cut(inner, round_box(-2.4, back, 12.5, 4.8, 22.4 - back, 12.5, 2.0));
  const double expected = body_volume - port::volume_of(first_solid(cavity));

  // (an offset may change its input's tolerances: on a copy)
  const TopoDS_Shape input = BRepBuilderAPI_Copy(body).Shape();
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(input, -2.0, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc, false, false);
    const TopoDS_Shape top = face_at(input, 25.0);
    CHECK(!top.IsNull());
    maker.AddFace(TopoDS::Face(top));
    maker.MakeThickSolid();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the offset raised '%s'\n", failure.what());
    CHECK(false);
    return;
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "not done, error %d\n", static_cast<int>(maker.Error()));
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const TopoDS_Shape made = maker.Shape();
  CHECK(port::valid(made));
  CHECK(port::count_of(made, TopAbs_SOLID) == 1);
  const double volume = std::abs(port::volume_of(made));
  if (std::abs(volume - expected) > 1e-6 * expected) {
    std::fprintf(stderr, "volume %.6f, expected %.6f\n", volume, expected);
  }
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
}

} // namespace

MITCAD_PORT_TEST("4483", test_round_top_notch_arc_join_inside);
