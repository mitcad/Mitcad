// SPDX-License-Identifier: MIT
// Wrap Body (mitcad#5024): bodies bent round an axis parallel to a neutral
// plane.
// - A plate 20 across the axis, 10 along it and 2 thick, its bottom the
//   neutral plane 50 above the axis (R = 50): a cylinder
//   segment of 0.4 rad from radius 50 to 52, 408 mm3, one valid solid; its
//   bottom an exact cylinder of radius 50 whose area stays 200 mm2, its top
//   one of radius 52 (208 mm2), its ends across the axis planes, its ends
//   along the axis planes through the axis at -0.2 and 0.2 rad, its edges
//   along the axis lines; the faces keep their names; the plate is not
//   changed; the extent in the wrap's coordinates.
// - The same plate with a round hole through it: one valid solid of the
//   volume the map's stretch (R + h) / R gives, the hole's wall a B-spline.
// - Refusals in words: a body that reaches the axis, a body wider than one
//   full turn, an axis not parallel to the neutral plane, an axis on it.

#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/wrap_body.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

// The plate: x from -10 to 10 (across the axis), y from 0 to 10 (along
// it), z from 0 to 2. Its faces P:bottom (z = 0), P:top (z = 2), P:x0 and
// P:x1 (x = -10 and 10), P:y0 and P:y1 (y = 0 and 10); with a hole of
// `hole` diameter through it at (0, 5), P:hole.
g::ShapePtr plate(double hole = 0.0) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-10, 0, 0), 20.0, 10.0, 2.0).Shape();
  if (hole > 0.0) {
    body = BRepAlgoAPI_Cut(body,
                           BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 5, -1), gp_Dir(0, 0, 1)), hole / 2.0, 4.0).Shape())
               .Shape();
  }
  std::vector<g::Shape::NamedFace> names;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    std::string name = "P:hole";
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pnt at = surface.Plane().Location();
      const gp_Dir n = surface.Plane().Axis().Direction();
      if (n.IsParallel(gp::DZ(), 1e-9)) {
        name = at.Z() < 1.0 ? "P:bottom" : "P:top";
      } else if (n.IsParallel(gp::DX(), 1e-9)) {
        name = at.X() < 0.0 ? "P:x0" : "P:x1";
      } else {
        name = at.Y() < 5.0 ? "P:y0" : "P:y1";
      }
    }
    names.push_back({f.Current(), {name}});
  }
  return std::make_shared<g::Shape>(body, names);
}

// The neutral plane z = 0, the axis along y at z = -50: the plate's points
// all away from the axis (h = z).
g::WrapBodySpec below(double radius) {
  g::WrapBodySpec spec;
  spec.origin = {0, 0, 0};
  spec.along = {0, 1, 0};
  spec.away = {0, 0, 1};
  spec.radius = radius;
  return spec;
}

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double area(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

int solids(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// The one face named `name`.
TopoDS_Face named(const g::Shape& shape, const std::string& name) {
  const std::vector<int> found = shape.find_faces(name);
  CHECK(found.size() == 1);
  return found.empty() ? TopoDS_Face() : shape.face(found.front());
}

void test_plate() {
  const g::ShapePtr flat = plate();
  const g::ShapePtr wrapped = g::wrap_body(*flat, below(50.0));
  CHECK(wrapped != nullptr);
  if (!wrapped) {
    return;
  }
  CHECK(BRepCheck_Analyzer(wrapped->occt()).IsValid());
  CHECK(solids(wrapped->occt()) == 1);
  CHECK(wrapped->face_count() == 6);
  // 0.4 / 2 (52^2 - 50^2) 10.
  CHECK_NEAR(volume(wrapped->occt()), 408.0);
  // The neutral face keeps its lengths: an exact cylinder of radius 50
  // about the axis, 200 mm2; the top one of radius 52.
  const BRepAdaptor_Surface bottom(named(*wrapped, "P:bottom"));
  CHECK(bottom.GetType() == GeomAbs_Cylinder);
  if (bottom.GetType() == GeomAbs_Cylinder) {
    CHECK_NEAR(bottom.Cylinder().Radius(), 50.0);
    CHECK(bottom.Cylinder().Axis().Direction().IsParallel(gp::DY(), 1e-12));
    CHECK(bottom.Cylinder().Axis().Location().Distance(gp_Pnt(0, bottom.Cylinder().Axis().Location().Y(), -50)) <
          1e-9);
  }
  CHECK_NEAR(area(named(*wrapped, "P:bottom")), 200.0);
  const BRepAdaptor_Surface top(named(*wrapped, "P:top"));
  CHECK(top.GetType() == GeomAbs_Cylinder);
  if (top.GetType() == GeomAbs_Cylinder) {
    CHECK_NEAR(top.Cylinder().Radius(), 52.0);
  }
  CHECK_NEAR(area(named(*wrapped, "P:top")), 208.0);
  // The ends across the axis stay planes; the ends along it are planes
  // through the axis, turned by -0.2 and 0.2 rad.
  for (const char* end : {"P:y0", "P:y1", "P:x0", "P:x1"}) {
    CHECK(BRepAdaptor_Surface(named(*wrapped, end)).GetType() == GeomAbs_Plane);
  }
  const gp_Dir x1 = BRepAdaptor_Surface(named(*wrapped, "P:x1")).Plane().Axis().Direction();
  CHECK(x1.IsParallel(gp_Dir(std::cos(0.2), 0, -std::sin(0.2)), 1e-9));
  // The corner (10, 0, 0) at 0.2 rad on radius 50.
  bool corner = false;
  for (TopExp_Explorer v(wrapped->occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
    corner = corner || p.Distance(gp_Pnt(50.0 * std::sin(0.2), 0.0, -50.0 + 50.0 * std::cos(0.2))) < 1e-7;
  }
  CHECK(corner);
  // The edges along the axis stay lines. Each edge counted once: an
  // explorer visits an edge once for every face it bounds.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(wrapped->occt(), TopAbs_EDGE, edges);
  int lines = 0;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges(i)));
    if (curve.GetType() == GeomAbs_Line && curve.Line().Direction().IsParallel(gp::DY(), 1e-9)) {
      ++lines;
    }
  }
  if (lines != 4) {
    std::printf("wrap_body: %d of %d edges are lines along the axis\n", lines, edges.Extent());
  }
  CHECK(lines == 4);
  // The plate as it was.
  CHECK_NEAR(volume(flat->occt()), 400.0);
  CHECK(BRepAdaptor_Surface(named(*flat, "P:bottom")).GetType() == GeomAbs_Plane);
  // Its extent in the wrap's coordinates.
  const g::WrapExtent extent = g::wrap_extent(*flat, below(50.0));
  CHECK_NEAR(extent.s[0], -10.0);
  CHECK_NEAR(extent.s[1], 10.0);
  CHECK_NEAR(extent.t[1] - extent.t[0], 10.0);
  CHECK_NEAR(extent.h[0], 0.0);
  CHECK_NEAR(extent.h[1], 2.0);
}

void test_hole() {
  const g::ShapePtr flat = plate(6.0);
  const g::ShapePtr wrapped = g::wrap_body(*flat, below(50.0));
  CHECK(wrapped != nullptr);
  if (!wrapped) {
    return;
  }
  CHECK(BRepCheck_Analyzer(wrapped->occt()).IsValid());
  CHECK(solids(wrapped->occt()) == 1);
  CHECK(wrapped->face_count() == flat->face_count());
  // Each column along h stretched by (R + h) / R: the plate's area times
  // the integral of (50 + h) / 50 over h from 0 to 2, 2.04.
  const double plan = 200.0 - kPi * 9.0;
  CHECK_NEAR_TOL(volume(wrapped->occt()), plan * 2.04, 1e-5);
  CHECK(BRepAdaptor_Surface(named(*wrapped, "P:hole")).GetType() == GeomAbs_BSplineSurface);
  CHECK(BRepAdaptor_Surface(named(*wrapped, "P:bottom")).GetType() == GeomAbs_Cylinder);
  CHECK_NEAR_TOL(area(named(*wrapped, "P:bottom")), plan, 1e-6);
}

void test_refusals() {
  const g::ShapePtr flat = plate();
  // The axis 1 above the bottom, inside the plate: the top reaches past it.
  g::WrapBodySpec inside = below(1.0);
  inside.away = {0, 0, -1};
  CHECK(throws_with([&] { (void)g::wrap_body(*flat, inside); }, "reaches the axis"));
  // 20 across, 2 pi 3 = 18.85 round.
  CHECK(throws_with([&] { (void)g::wrap_body(*flat, below(3.0)); }, "past one full turn"));
  g::WrapBodySpec slanted = below(50.0);
  slanted.along = {0, 1, 0.1};
  CHECK(throws_with([&] { (void)g::wrap_body(*flat, slanted); }, "not parallel"));
  CHECK(throws_with([&] { (void)g::wrap_body(*flat, below(0.0)); }, "lies on the neutral face"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(wrap_body) {
  test::guarded("plate", test::test_plate);
  test::guarded("hole", test::test_hole);
  test::guarded("refusals", test::test_refusals);
  if (test::failures == 0) {
    std::puts("test_wrap_body: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
