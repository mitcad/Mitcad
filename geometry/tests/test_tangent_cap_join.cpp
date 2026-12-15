// SPDX-License-Identifier: MIT
// A sweep's end cap tangent to a rod along a line, joined within an
// importer's tolerance (mitcad#4392). A hook design's sweep starts from a
// profile on a plane tangent to the top of a rod of radius 8; the replay's
// earlier items left the rod's axis 11.6 µm high and its radius 5.6 µm
// short, its top 5.9 µm above that plane. The exact join works that
// contact out as two section lines 0.0195 mm apart (2 sqrt(2 · 8 ·
// 5.9e-6)) and parts the cap there, where the file's join (and the join
// on the file's own body) keeps the cap whole. Within the tolerance the
// join takes the contact as the line: the cap is one face.
//
// The bodies as in the design, rebuilt here: the rod along x through
// (0, 0, 33.0000115606), radius 7.9999943516, from x = -20 to 20, with a
// post on it and an arm from the post over the cap (the sweep joins the
// body there too, as the design's does elsewhere: touching the rod only
// along the line, the two would stay two solids); the profile on z = 41
// bounded by lines and an arc of radius 11 about (0, 10, 41), crossing the
// rod's top line between x = -7 and x = -4.58, swept 10 up along a line.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakePipe.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"

using namespace mitcad::geometry;

namespace {

// The import's geometric tolerance (mitcad#224).
constexpr double kWithin = 0.01;

// The cap's plane.
constexpr double kTop = 41.0;

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double smallest_face(const TopoDS_Shape& shape) {
  double smallest = 1.0e100;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    smallest = std::min(smallest, props.Mass());
  }
  return smallest;
}

// The faces of `shape` on the cap's plane (z = 41) on the side x < 0: the
// pieces of the cap.
int cap_pieces(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (std::abs(std::abs(plane.Axis().Direction().Z()) - 1.0) > 1.0e-9 ||
        std::abs(plane.Location().Z() - kTop) > 1.0e-6) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::Add(it.Current(), box);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    count += x1 < 0.5 ? 1 : 0;
  }
  return count;
}

// `shape` with each face named `prefix`:f<k>.
ShapePtr named(const TopoDS_Shape& shape, const char* prefix) {
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {std::string(prefix) + ":f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(shape, names);
}

// The body: the rod of `radius` along x about (0, 0, `height`), from
// x = -20 to 20, a post on it (x 5 to 10, y -2 to 2, z 30 to 55) and an arm
// from the post over the cap (x -6.5 to 10, y -0.5 to 0.5, z 48 to 55).
// The rod's seam runs along its bottom, away from the contact with the cap
// at its top. (With the seam on the contact line, the default direction
// of an axis along x, the join with a fuzzy value of 1e-5 still parts the
// cap: a case of its own, not this one.)
ShapePtr body(double height, double radius) {
  const gp_Ax2 axis(gp_Pnt(-20.0, 0.0, height), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 0.0, -1.0));
  const TopoDS_Shape rod = BRepPrimAPI_MakeCylinder(axis, radius, 40.0).Shape();
  const TopoDS_Shape post = BRepPrimAPI_MakeBox(gp_Pnt(5.0, -2.0, 30.0), gp_Pnt(10.0, 2.0, 55.0)).Shape();
  const TopoDS_Shape arm = BRepPrimAPI_MakeBox(gp_Pnt(-6.5, -0.5, 48.0), gp_Pnt(10.0, 0.5, 55.0)).Shape();
  BRepAlgoAPI_Fuse with_post(rod, post);
  CHECK(with_post.IsDone());
  BRepAlgoAPI_Fuse with_arm(with_post.Shape(), arm);
  CHECK(with_arm.IsDone());
  ShapeUpgrade_UnifySameDomain unify(with_arm.Shape());
  unify.Build();
  return named(unify.Shape(), "R");
}

// The sweep: the profile on z = 41 (a line at y = -1 to the arc of radius
// 11 about (0, 10), the arc to y = 1, lines back by x = -7) swept 10 up.
ShapePtr sweep() {
  const gp_Pnt p1(-7.0, -1.0, kTop);
  const gp_Pnt p2(0.0, -1.0, kTop);
  const gp_Pnt p3(-std::sqrt(40.0), 1.0, kTop);
  const gp_Pnt p4(-7.0, 1.0, kTop);
  const gp_Circ circle(gp_Ax2(gp_Pnt(0.0, 10.0, kTop), gp_Dir(0.0, 0.0, 1.0)), 11.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(p1, p2).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(circle, p3, p2).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(p3, p4).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(p4, p1).Edge());
  CHECK(wire.IsDone());
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Wire path =
      BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(gp_Pnt(-3.0, 0.0, kTop), gp_Pnt(-3.0, 0.0, kTop + 10.0)).Edge())
          .Wire();
  BRepOffsetAPI_MakePipe pipe(path, profile);
  CHECK(pipe.IsDone());
  return named(pipe.Shape(), "S");
}

// The one piece of the join of `tool` with `target` within `within`, or
// none.
ShapePtr joined(const ShapePtr& target, const ShapePtr& tool, double within) {
  const BooleanResult result = boolean(BooleanOp::Join, {target.get()}, *tool, within);
  std::printf("tangent cap join: within %g mm: %zu pieces\n", within, result.pieces.size());
  CHECK(result.pieces.size() == 1);
  CHECK(!result.touched.empty() && result.touched.front());
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

void test_cap_tangent_to_a_rod_joins_along_the_line() {
  const ShapePtr tool = sweep();
  CHECK(tool->face_count() == 6);
  // The replay's rod: its top 5.9 µm above the cap's plane.
  const ShapePtr off = body(33.0000115606, 7.9999943516);
  const ShapePtr exact = joined(off, tool, 0.0);
  const ShapePtr within = joined(off, tool, kWithin);
  if (!exact || !within) {
    return;
  }
  std::printf("tangent cap join: rod 5.9 um through the cap's plane: exact %d faces (%d of the cap), "
              "within %g mm %d faces (%d of the cap, the smallest face %.3g mm2)\n",
              exact->face_count(), cap_pieces(exact->occt()), kWithin, within->face_count(),
              cap_pieces(within->occt()), smallest_face(within->occt()));
  // The exact join parts the cap at the two section lines; within the
  // tolerance the cap is one face, and the result has one face less.
  CHECK(cap_pieces(exact->occt()) == 2);
  CHECK(cap_pieces(within->occt()) == 1);
  CHECK(within->face_count() == exact->face_count() - 1);
  CHECK(smallest_face(within->occt()) > 1.0);
  // Nothing lost: the join's volume is the exact join's.
  CHECK_NEAR_TOL(volume(within->occt()), volume(exact->occt()), 1.0e-7);
}

} // namespace

MITCAD_BUNDLED_TEST(tangent_cap_join) {
  test::guarded("test_cap_tangent_to_a_rod_joins_along_the_line", test_cap_tangent_to_a_rod_joins_along_the_line);
  return test::failures == 0 ? 0 : 1;
}
