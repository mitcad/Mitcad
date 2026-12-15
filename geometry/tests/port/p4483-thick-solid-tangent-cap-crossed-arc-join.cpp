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
#include <initializer_list>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffset_Error.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>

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

// (mitcad#4591) Tops that are not planar, met only tangentially: a cylinder
// of radius 20 whose side meets the top at z 25, the top a sphere cap of
// radius 100 or a cone rising 3 to its apex on the axis, the top's edge
// rounded 4, the top removed, walls 2 inside. Each top has a seam, which
// made it no top met only tangentially (an edge "to another removed face"):
// the offset was not done. The walls along the top's normal from its edge
// (patch 2462) close the thick solid; the wall's seam on a cone through a
// circle made by the rounding takes the circle's tolerance.

// The top's frame: the side x = 20 meets the top at z 25; the rounding's
// centre (16, zc) and the unit normal (nx, nz) of the top at its edge, in
// the half plane y = 0.
struct CurvedTop {
  bool   sphere = false;
  double zc     = 0.0;
  double nx     = 0.0;
  double nz     = 0.0;
};

CurvedTop sphere_top() {
  CurvedTop top;
  top.sphere      = true;
  const double zs = 25.0 - std::sqrt(9600.0); // the sphere's centre
  top.zc          = zs + std::sqrt(96.0 * 96.0 - 256.0);
  top.nx          = 16.0 / 96.0;
  top.nz          = (top.zc - zs) / 96.0;
  return top;
}

CurvedTop cone_top() {
  CurvedTop    top;
  const double s = std::sqrt(409.0); // the cone's line 3x + 20z = 560
  top.zc         = 25.6 - 0.2 * s;
  top.nx         = 3.0 / s;
  top.nz         = 20.0 / s;
  return top;
}

TopoDS_Shape revolved(const TopoDS_Wire& profile) {
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(profile, true).Face();
  return BRepPrimAPI_MakeRevol(face, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp::DZ())).Shape();
}

// The arc of the circle about (x, 0, z) of radius r in the plane y = 0,
// from the angle a1 to a2 (from the x axis toward z).
TopoDS_Edge arc_xz(double x, double z, double r, double a1, double a2) {
  const gp_Circ circle(gp_Ax2(gp_Pnt(x, 0.0, z), -gp::DY(), gp::DX()), r);
  return BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(circle, a1, a2, true).Value()).Edge();
}

// The body with the curved top, its top's edge rounded 4.
TopoDS_Shape curved_top_body(const CurvedTop& top) {
  TopoDS_Shape body;
  if (top.sphere) {
    const double zs = 25.0 - std::sqrt(9600.0);
    BRepAlgoAPI_Common op(BRepPrimAPI_MakeCylinder(20.0, 125.0).Shape(),
                          BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, zs), 100.0).Shape());
    CHECK(op.IsDone());
    body = op.Shape();
  } else {
    BRepBuilderAPI_MakePolygon profile(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(20.0, 0.0, 0.0), gp_Pnt(20.0, 0.0, 25.0),
                                       gp_Pnt(0.0, 0.0, 28.0), true);
    body = revolved(profile.Wire());
  }
  return port::rounded(body, port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z() - 25.0) < 1e-6; }),
                       4.0);
}

// The exact cavity of the plain body, walls 2 inside, the top open: the
// profile (0,2) (18,2) (18,zc), the rounding's offset (radius 2 about its
// centre) to c + 2n, the line along the top's normal to its edge c + 4n,
// the top to the axis, the axis down: revolved.
TopoDS_Shape curved_top_cavity(const CurvedTop& top) {
  const gp_Pnt q1(0.0, 0.0, 2.0), q2(18.0, 0.0, 2.0), q3(18.0, 0.0, top.zc);
  const gp_Pnt q4(16.0 + 2.0 * top.nx, 0.0, top.zc + 2.0 * top.nz);
  const gp_Pnt q5(16.0 + 4.0 * top.nx, 0.0, top.zc + 4.0 * top.nz);
  const double zs = 25.0 - std::sqrt(9600.0);
  const gp_Pnt q6(0.0, 0.0, top.sphere ? zs + 100.0 : 28.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(q1, q2).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(q2, q3).Edge());
  wire.Add(arc_xz(16.0, top.zc, 2.0, 0.0, std::atan2(top.nz, top.nx)));
  wire.Add(BRepBuilderAPI_MakeEdge(q4, q5).Edge());
  if (top.sphere) {
    wire.Add(arc_xz(0.0, zs, 100.0, std::atan2(q5.Z() - zs, q5.X()), 0.5 * std::acos(-1.0)));
  } else {
    wire.Add(BRepBuilderAPI_MakeEdge(q5, q6).Edge());
  }
  wire.Add(BRepBuilderAPI_MakeEdge(q6, q1).Edge());
  CHECK(wire.IsDone());
  return revolved(wire.Wire());
}

// The faces of a body lying wholly above z = h (its top).
std::vector<TopoDS_Shape> faces_above(const TopoDS_Shape& body, double h) {
  std::vector<TopoDS_Shape> faces;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    Bnd_Box box;
    double  x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    BRepBndLib::Add(it.Current(), box);
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 > h) {
      faces.push_back(it.Current());
    }
  }
  return faces;
}

// The body shelled 2 inside, its faces above z 25.3 removed, with the join;
// one valid solid of the expected volume within 1e-6 relative.
void check_curved_top_shell(const char* what, const TopoDS_Shape& body, GeomAbs_JoinType join, double expected) {
  const TopoDS_Shape input = BRepBuilderAPI_Copy(body).Shape();
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(input, -2.0, 1e-6, BRepOffset_Skin, false, false, join, false, false);
    const std::vector<TopoDS_Shape> top = faces_above(input, 25.3);
    CHECK(top.size() == 1);
    for (const TopoDS_Shape& face : top) {
      maker.AddFace(TopoDS::Face(face));
    }
    maker.MakeThickSolid();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", what, failure.what());
    CHECK(false);
    return;
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s: not done, error %d\n", what, static_cast<int>(maker.Error()));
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
    std::fprintf(stderr, "%s: volume %.6f, expected %.6f\n", what, volume, expected);
  }
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
}

void test_curved_top_plain() {
  // the sphere cap with both joins (8173.663 mm3), the cone Rounded
  // (8155.968 mm3)
  const TopoDS_Shape sphere = curved_top_body(sphere_top());
  CHECK(port::valid(sphere));
  const double sphere_expected = port::volume_of(sphere) - port::volume_of(curved_top_cavity(sphere_top()));
  check_curved_top_shell("sphere top, Sharp", sphere, GeomAbs_Intersection, sphere_expected);
  check_curved_top_shell("sphere top, Rounded", sphere, GeomAbs_Arc, sphere_expected);
  const TopoDS_Shape cone = curved_top_body(cone_top());
  CHECK(port::valid(cone));
  check_curved_top_shell("cone top, Rounded", cone, GeomAbs_Arc,
                         port::volume_of(cone) - port::volume_of(curved_top_cavity(cone_top())));
}

// (mitcad#4591) The cone top with the notch of patch 4372 across its
// rounded edge (4.8 wide from z 12.5, its back wall at y 17.0 or 17.6),
// Rounded: the back wall's offset crosses the top inside its outline. The
// top stays the wall's end with strips along its edge on the cone its
// normal's lines sweep from the edge (the cap is not planar), as the planar
// top of the first test (at 17.6 the notch's sides vanish beside the tubes,
// dropped by patch 4482). Before: not done. One valid solid of the body
// less the exact cavity less the notch grown by 2 with round edges and
// corners: 8291.620 and 8250.938 mm3.
void test_curved_top_notch_arc_join_inside() {
  const TopoDS_Shape plain = curved_top_body(cone_top());
  CHECK(port::valid(plain));
  for (const double back : {17.0, 17.6}) {
    const TopoDS_Shape body =
      cut(plain, BRepPrimAPI_MakeBox(gp_Pnt(-2.4, back, 12.5), 4.8, 22.4 - back, 20.0).Shape());
    CHECK(port::valid(body));
    const TopoDS_Shape cavity =
      cut(curved_top_cavity(cone_top()), round_box(-2.4, back, 12.5, 4.8, 122.4 - back, 120.0, 2.0));
    check_curved_top_shell(back < 17.3 ? "notched cone top at 17.0, Rounded" : "notched cone top at 17.6, Rounded",
                           body, GeomAbs_Arc, port::volume_of(body) - port::volume_of(first_solid(cavity)));
  }
}

} // namespace

MITCAD_PORT_TEST("4483", test_round_top_notch_arc_join_inside);
MITCAD_PORT_TEST("4483", test_curved_top_plain);
MITCAD_PORT_TEST("4483", test_curved_top_notch_arc_join_inside);
