// SPDX-License-Identifier: MIT
// Port patch 3597: the draft tilts a cylinder whose axis runs off the pull
// direction, and a side extruded along such a direction, from its section
// by the neutral plane (as patch 2971 tilts a side extruded along the pull
// direction), while its axis runs within 45 degrees of the pull direction;
// a straight edge between a drafted plane and such a side becomes the
// side's drafted ruling (mitcad#3597). Without the patch the draft refuses
// such a cylinder: an extruded outline drafted about a sloped plane (the
// reported arm, its rounded tip tangent to its straight sides) could not be
// drafted at all.
//
// With OCCT alone:
// - A cylinder of radius 10 about z between the planes square to a
//   direction D tilted 15 (44) degrees about x through (0, 0, 45) and
//   (0, 0, 15); its side drafted 3 degrees about the upper plane, the pull
//   -D, inward and outward. Each section square to D is an ellipse of
//   half-axes 10 and 10 / cos(tilt) offset by h tan 3 at the distance h
//   from the neutral plane, whose area is the ellipse's plus (less) its
//   perimeter L times the offset plus pi times the offset squared: the
//   volume is H A +- L t H^2 / 2 + pi t^2 H^3 / 3 with H = 30 cos(tilt),
//   A = 100 pi / cos(tilt) (as patch 2971's spline prism). Tilted 46
//   degrees the axis runs closer to the neutral plane than to the pull
//   direction: refused, as before.
// - The arm: a base 70 wide at y = 0, straight sides tangent to a tip arc of
//   radius 14.5 about (0, 60), extruded 55 up, the part above z = 50 - y
//   tan 15 cut away; one straight side drafted 7 degrees about that plane
//   (the pull into the material) takes the tip and the other side along:
//   valid, symmetric about x = 0 (the straight sides of one area), 112786 mm3
//   (OCCT's draft command in the OCCT lab, six significant digits).

#include <cmath>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Circ.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The solid with the part on the normal's side of the plane cut away.
TopoDS_Shape cut_above(const TopoDS_Shape& solid, const gp_Pln& plane) {
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(plane, -400.0, 400.0, -400.0, 400.0);
  const TopoDS_Shape slab = BRepPrimAPI_MakePrism(face, gp_Vec(plane.Axis().Direction()) * 300.0);
  BRepAlgoAPI_Cut cut(solid, slab);
  CHECK(cut.IsDone());
  return cut.IsDone() ? cut.Shape() : TopoDS_Shape();
}

// The faces of the solid on the surface type.
std::vector<TopoDS_Face> faces_of(const TopoDS_Shape& solid, GeomAbs_SurfaceType type) {
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == type) {
      faces.push_back(TopoDS::Face(it.Current()));
    }
  }
  return faces;
}

// The perimeter of the ellipse of half-axes a and b (Simpson's rule).
double perimeter(double a, double b) {
  const int n = 2000;
  const double h = 2.0 * test::kPi / n;
  const auto speed = [&](double s) { return std::hypot(a * std::sin(s), b * std::cos(s)); };
  double sum = speed(0.0) + speed(2.0 * test::kPi);
  for (int i = 1; i < n; ++i) {
    sum += speed(i * h) * (i % 2 == 1 ? 4.0 : 2.0);
  }
  return sum * h / 3.0;
}

void test_cylinder_drafted_about_a_tilted_plane() {
  const double t = std::tan(3.0 * test::kPi / 180.0);
  for (const double degrees : {15.0, 44.0, 46.0}) {
    const double tilt = degrees * test::kPi / 180.0;
    const gp_Dir d(0.0, std::sin(tilt), std::cos(tilt));
    const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(10.0, 60.0);
    TopoDS_Shape body = cut_above(cylinder, gp_Pln(gp_Pnt(0.0, 0.0, 45.0), d));
    body = cut_above(body, gp_Pln(gp_Pnt(0.0, 0.0, 15.0), d.Reversed()));
    const std::vector<TopoDS_Face> sides = faces_of(body, GeomAbs_Cylinder);
    CHECK(sides.size() == 1);
    if (sides.size() != 1) {
      continue;
    }
    const double height = 30.0 * std::cos(tilt);
    const double area = 100.0 * test::kPi / std::cos(tilt);
    const double length = perimeter(10.0 / std::cos(tilt), 10.0);
    for (const double sense : {1.0, -1.0}) {
      BRepOffsetAPI_DraftAngle draft(body);
      // A positive angle tilts the side inward with the pull into the
      // material from the upper plane.
      draft.Add(sides.front(), d.Reversed(), sense * 3.0 * test::kPi / 180.0,
                gp_Pln(gp_Pnt(0.0, 0.0, 45.0), d));
      if (degrees > 45.0) {
        CHECK(!draft.AddDone());
        continue;
      }
      CHECK(draft.AddDone());
      if (!draft.AddDone()) {
        continue;
      }
      const TopoDS_Shape drafted = port::built(draft, "draft");
      CHECK(port::valid(drafted));
      if (drafted.IsNull()) {
        continue;
      }
      const double expected = height * area - sense * length * t * height * height / 2.0 +
                              test::kPi * t * t * height * height * height / 3.0;
      std::printf("tilt %.0f, %+.0f: volume %.4f, expected %.4f\n", degrees, sense, port::volume_of(drafted),
                  expected);
      CHECK_NEAR_TOL(port::volume_of(drafted), expected, 1e-3);
    }
  }
}

void test_arm_drafted_about_its_sloped_top() {
  const double r = 14.5;
  const double a1 = std::atan2(-60.0, 35.0) + std::acos(r / std::hypot(35.0, 60.0));
  const double a2 = test::kPi - a1;
  const gp_Pnt right(r * std::cos(a1), 60.0 + r * std::sin(a1), 0.0);
  const gp_Pnt left(-right.X(), right.Y(), 0.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-35.0, 0.0, 0.0), gp_Pnt(35.0, 0.0, 0.0)));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(35.0, 0.0, 0.0), right));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(0.0, 60.0, 0.0), gp::DZ()), r), a1, a2));
  wire.Add(BRepBuilderAPI_MakeEdge(left, gp_Pnt(-35.0, 0.0, 0.0)));
  CHECK(wire.IsDone());
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(wire.Wire(), true);
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(base, gp_Vec(0.0, 0.0, 55.0));
  const double slope = 15.0 * test::kPi / 180.0;
  const gp_Pln top(gp_Pnt(0.0, 0.0, 50.0), gp_Dir(0.0, std::sin(slope), std::cos(slope)));
  const TopoDS_Shape body = cut_above(prism, top);
  // The straight side at x > 0.
  TopoDS_Face side;
  for (const TopoDS_Face& face : faces_of(body, GeomAbs_Plane)) {
    Bnd_Box box;
    BRepBndLib::Add(face, box);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (x0 > 10.0) {
      side = face;
    }
  }
  CHECK(!side.IsNull());
  if (side.IsNull()) {
    return;
  }
  BRepOffsetAPI_DraftAngle draft(body);
  draft.Add(side, top.Axis().Direction().Reversed(), 7.0 * test::kPi / 180.0, top);
  CHECK(draft.AddDone());
  if (!draft.AddDone()) {
    return;
  }
  const TopoDS_Shape drafted = port::built(draft, "draft");
  CHECK(port::valid(drafted));
  if (drafted.IsNull()) {
    return;
  }
  std::printf("arm: volume %.3f\n", port::volume_of(drafted));
  CHECK_NEAR_TOL(port::volume_of(drafted), 112786.0, 1.0);
  Bnd_Box box;
  BRepBndLib::AddOptimal(drafted, box, false, false);
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  CHECK_NEAR_TOL(x0, -35.0, 1e-3);
  CHECK_NEAR_TOL(x1, 35.0, 1e-3);
  // The two straight sides of one area, the tip no cylinder any more.
  double areas[2] = {0.0, 0.0};
  for (const TopoDS_Face& face : faces_of(drafted, GeomAbs_Plane)) {
    Bnd_Box face_box;
    BRepBndLib::Add(face, face_box);
    double fx0 = 0.0, fy0 = 0.0, fz0 = 0.0, fx1 = 0.0, fy1 = 0.0, fz1 = 0.0;
    face_box.Get(fx0, fy0, fz0, fx1, fy1, fz1);
    if (fx0 > 5.0) {
      areas[0] = port::area_of(face);
    } else if (fx1 < -5.0) {
      areas[1] = port::area_of(face);
    }
  }
  std::printf("arm: sides %.4f %.4f\n", areas[0], areas[1]);
  CHECK(areas[0] > 2000.0);
  CHECK_NEAR_TOL(areas[1], areas[0], 1e-6 * areas[0]);
  CHECK(faces_of(drafted, GeomAbs_Cylinder).empty());
}

} // namespace

MITCAD_PORT_TEST("3597", test_cylinder_drafted_about_a_tilted_plane);
MITCAD_PORT_TEST("3597", test_arm_drafted_about_its_sloped_top);
