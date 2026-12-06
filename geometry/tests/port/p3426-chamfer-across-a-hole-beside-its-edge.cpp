// SPDX-License-Identifier: MIT
// Port patch 3426: a chamfer whose contact on its face reaches the rim of a
// hole beside its edge runs on over the hole on that face's surface, and the
// hole's wall cuts the bevel; where a hole breaks the edge's loop, the bevel
// runs on over that notch from one end to the other, cut by the hole's wall
// (mitcad#3426).
//
// Before, the walk turned at the hole's rim to its form for a contact rolling
// on an edge, which chamfers do not have ("PerformSurf Not Implemented"), and
// the chamfer failed. Each result here is one valid solid taking exactly what
// the same chamfer takes from the body without the holes, less the holes:
// the holes pierce the bevel.
//
// The bodies: a closed spline outline of 30 extruded 25 with three holes of
// 3.2 at x = -26.8 (y = -4.8, 0, 4.8), 10 deep from the top (the one at
// y = -4.8 breaks the outline), chamfered along the top's outline; the same
// outline at a fifteenth of the size with holes of 0.24; and a sphere of 4
// cut at z = 1.2 with three holes of 0.32 in its flat and a round notch on
// its rim.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_HArray1.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

struct Hole {
  double x, y, r;
};

// The volume, integrated closely (the bevels' faces are B-splines bounded by
// curves of their intersections with the holes).
double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumePropertiesGK(shape, props, 1e-9);
  return props.Mass();
}

// A closed spline through the points (x, y) extruded h from z = 0.
TopoDS_Shape spline_prism(const std::vector<double>& xy, double h) {
  const int n = static_cast<int>(xy.size() / 2);
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, n);
  for (int i = 0; i < n; ++i) {
    points->SetValue(i + 1, gp_Pnt(xy[static_cast<std::size_t>(2 * i)], xy[static_cast<std::size_t>(2 * i + 1)], 0.0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(interpolate.Curve());
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true);
  return BRepPrimAPI_MakePrism(base, gp_Vec(0.0, 0.0, h)).Shape();
}

// The body less a cylinder of each hole from z0 up to z0 + depth.
TopoDS_Shape drilled(const TopoDS_Shape& body, const std::vector<Hole>& holes, double z0, double depth) {
  TopoDS_Shape result = body;
  for (const Hole& hole : holes) {
    const TopoDS_Shape cylinder =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(hole.x, hole.y, z0), gp::DZ(), gp::DX()), hole.r, depth).Shape();
    result = BRepAlgoAPI_Cut(result, cylinder).Shape();
  }
  return result;
}

// The plane face of the body at height h.
TopoDS_Face face_at(const TopoDS_Shape& body, double h) {
  for (TopExp_Explorer ex(body, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face face = TopoDS::Face(ex.Current());
    const occ::handle<Geom_Plane> plane = occ::down_cast<Geom_Plane>(BRep_Tool::Surface(face));
    if (!plane.IsNull() && std::abs(plane->Location().Z() - h) < 1e-9 &&
        std::abs(std::abs(plane->Axis().Direction().Z()) - 1.0) < 1e-12) {
      return face;
    }
  }
  return TopoDS_Face();
}

// The edges of the face at height h, other than the holes' rims.
std::vector<TopoDS_Edge> loop_edges(const TopoDS_Shape& body, double h, const std::vector<Hole>& holes) {
  const TopoDS_Face top = face_at(body, h);
  CHECK(!top.IsNull());
  return port::edges_where(top, [&](const gp_Pnt& m) {
    for (const Hole& hole : holes) {
      if (std::abs(std::hypot(m.X() - hole.x, m.Y() - hole.y) - hole.r) < 1e-6) {
        return false;
      }
    }
    return std::abs(m.Z() - h) < 1e-9;
  });
}

// The edges chamfered d1 across the face at height h and d2 down the other
// face; a null shape when it fails.
TopoDS_Shape chamfered(const TopoDS_Shape& body, double h, const std::vector<TopoDS_Edge>& edges, double d1,
                       double d2) {
  const TopoDS_Face top = face_at(body, h);
  BRepFilletAPI_MakeChamfer chamfer(body);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(d1, d2, edge, top);
    }
  }
  return port::built(chamfer, "chamfer");
}

// The body with its holes chamfered along the face at height h: one valid
// solid, as the plain body chamfered so less the holes.
void check_pierced(const char* what, const TopoDS_Shape& plain, const std::vector<Hole>& holes, double z0,
                   double depth, double h, double d1, double d2) {
  const TopoDS_Shape body = drilled(plain, holes, z0, depth);
  CHECK(port::valid(body));
  const TopoDS_Shape result = chamfered(body, h, loop_edges(body, h, holes), d1, d2);
  const TopoDS_Shape bevelled = chamfered(plain, h, loop_edges(plain, h, {}), d1, d2);
  CHECK(!bevelled.IsNull());
  if (result.IsNull() || !port::valid(result) || port::count_of(result, TopAbs_SOLID) != 1) {
    std::printf("%s %.3f %.3f: not one valid solid\n", what, d1, d2);
    CHECK(false);
    return;
  }
  const double volume   = volume_of(result);
  const double expected = volume_of(drilled(bevelled, holes, z0, depth));
  const double whole    = volume_of(plain);
  std::printf("%s %.3f %.3f: volume %.6f, expected %.6f\n", what, d1, d2, volume, expected);
  // (Within a ten-thousandth of what the bevel takes, and the integration's
  // own error: a piece of the bevel left over a hole is far more.)
  CHECK(std::abs(volume - expected) <= 1e-4 * (whole - volume_of(bevelled)) + 1e-7 * whole);
}

const std::vector<double> kOutline30 = {30, 0, 22.7, 15.1, 0, 18, -22.7, 15.1, -30, 0, -19.7, -13.1, 0, -22, 19.7, -13.1};
const std::vector<Hole>   kHoles30   = {{-26.8, -4.8, 1.6}, {-26.8, 0.0, 1.6}, {-26.8, 4.8, 1.6}};

// The contact on the top reaches the rims of the holes at y = -4.8 and 4.8.
void test_chamfer_reaching_the_holes() {
  check_pierced("outline of 30", spline_prism(kOutline30, 25.0), kHoles30, 15.0, 10.0, 25.0, 1.5, 0.75);
}

// The contact through the holes' centres; it passes beside the hole that
// breaks the outline, and the bevel runs on over that notch.
void test_chamfer_through_the_holes() {
  check_pierced("outline of 30", spline_prism(kOutline30, 25.0), kHoles30, 15.0, 10.0, 25.0, 3.2, 1.6);
}

void test_chamfer_past_the_holes() {
  check_pierced("outline of 30", spline_prism(kOutline30, 25.0), kHoles30, 15.0, 10.0, 25.0, 3.6, 1.8);
}

void test_small_outline() {
  std::vector<double> xy = kOutline30;
  for (double& v : xy) {
    v /= 15.0;
  }
  const std::vector<Hole> holes = {{-1.76, -0.36, 0.12}, {-1.76, 0.0, 0.12}, {-1.76, 0.36, 0.12}};
  check_pierced("outline of 2", spline_prism(xy, 2.0), holes, 1.2, 0.8, 2.0, 0.24, 0.12);
}

// A sphere's flat with holes beside its rim and a round notch on the rim.
void test_sphere_flat() {
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(2.0).Shape();
  const TopoDS_Shape cap    = BRepAlgoAPI_Cut(sphere, BRepPrimAPI_MakeBox(gp_Pnt(-3, -3, 1.2), 6, 6, 2).Shape()).Shape();
  const TopoDS_Shape notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(1.588729631161595, 0.18957362440261083, -0.4), gp::DZ(), gp::DX()), 0.19, 1.6)
      .Shape();
  const TopoDS_Shape      plain = BRepAlgoAPI_Cut(cap, notch).Shape();
  const std::vector<Hole> holes = {{-1.28, -0.48, 0.16}, {-1.28, 0.0, 0.16}, {-1.28, 0.48, 0.16}};
  check_pierced("sphere's flat", plain, holes, -0.1, 1.3, 1.2, 0.32, 0.16);
}

} // namespace

MITCAD_PORT_TEST("3426", test_chamfer_reaching_the_holes);
MITCAD_PORT_TEST("3426", test_chamfer_through_the_holes);
MITCAD_PORT_TEST("3426", test_chamfer_past_the_holes);
MITCAD_PORT_TEST("3426", test_small_outline);
MITCAD_PORT_TEST("3426", test_sphere_flat);
