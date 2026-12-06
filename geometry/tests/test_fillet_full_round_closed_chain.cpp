// SPDX-License-Identifier: MIT
// A full round of closed chains at its exact radius (mitcad#3578, the
// reported design of GitHub mitcad/Mitcad#1156; port patch 3578).
//
// A plate 40 thick whose outline is a closed tangent chain of lines and
// arcs, its top and bottom outlines rounded with 20, half the thickness:
// the two roundings take the side faces away and meet in one line all
// round at mid height. The dressup built that 0.1 % smaller (19.98, the
// retry of dressup.cpp's kShrink), with an info saying so; now the
// kernel's fillet builds it at its size.
//
// - The stadium of the report: straight runs of 150 at y = -45 and 45
//   joined by half circles of 45 about (-75, 0) and (75, 0), from z = -20
//   to 20, extruded from a sketch's profile (its faces named T:f0, ...).
// - A box 150 x 90 x 40 whose upright edges the dressup rounds with 20
//   first (a rounded rectangle whose corners' tori close to a point), then
//   its top and bottom outlines with 20.
//
// Each comes out as one valid closed solid with no note and no
// information, every face named, no side face left (no planar face but
// the flat top and bottom), the flat faces' outlines the core's (the
// outline moved in by exactly 20: the top's area the core's), and the
// volume the core's prism plus the half disc of 20 swept along the core's
// outline (Pappus), within 1e-6 relative.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GC_MakeSegment.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 20.0; // half the thickness

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
    ++n;
  }
  return n;
}

// Every edge of the shape between two faces (a seam: one face twice).
bool closed(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    if (!BRep_Tool::Degenerated(TopoDS::Edge(faces.FindKey(i))) && faces(i).Extent() < 2) {
      return false;
    }
  }
  return true;
}

std::string notes_of(const Shape& shape) {
  std::string text;
  for (const std::string& note : shape.notes()) {
    text += (text.empty() ? "" : "; ") + note;
  }
  for (const std::string& info : shape.infos()) {
    text += (text.empty() ? "" : "; ") + info;
  }
  return text;
}

// The volume of a plate 2 r thick whose core (the outline moved in by r)
// has area `core_area`, straight sides of total length `straight` and arcs
// of radius c turning once round in all, its outlines rounded with r on
// both sides (a full round): along an arc the half disc's centroid lies
// at c + 4 r / (3 pi) from the arc's centre.
double full_round_volume(double core_area, double straight, double c, double r) {
  const double half_disc = kPi * r * r / 2.0;
  return core_area * 2.0 * r + straight * half_disc + 2.0 * kPi * (c + 4.0 * r / (3.0 * kPi)) * half_disc;
}

// The stadium plate from z = -20 to 20, its faces named T:f0, T:f1, ...
ShapePtr stadium() {
  const gp_Pnt a(-75, -45, -20), b(75, -45, -20), c(75, 45, -20), d(-75, 45, -20);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeSegment(a, b).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(b, gp_Pnt(120, 0, -20), c).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeSegment(c, d).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(d, gp_Pnt(-120, 0, -20), a).Value()).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape solid = BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 2.0 * kRadius)).Shape();
  std::vector<Shape::NamedFace> named;
  int i = 0;
  for (TopExp_Explorer ex(solid, TopAbs_FACE); ex.More(); ex.Next()) {
    named.push_back({ex.Current(), {"T:f" + std::to_string(i++)}});
  }
  return std::make_shared<Shape>(solid, named);
}

// The box 150 x 90 x 40 from z = -20, its faces named T:f0, T:f1, ...
ShapePtr box() {
  BRepBuilderAPI_MakeWire wire;
  const gp_Pnt corners[4] = {gp_Pnt(0, 0, -20), gp_Pnt(150, 0, -20), gp_Pnt(150, 90, -20), gp_Pnt(0, 90, -20)};
  for (int k = 0; k < 4; ++k) {
    wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeSegment(corners[k], corners[(k + 1) % 4]).Value()).Edge());
  }
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape solid = BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 2.0 * kRadius)).Shape();
  std::vector<Shape::NamedFace> named;
  int i = 0;
  for (TopExp_Explorer ex(solid, TopAbs_FACE); ex.More(); ex.Next()) {
    named.push_back({ex.Current(), {"T:f" + std::to_string(i++)}});
  }
  return std::make_shared<Shape>(solid, named);
}

// The names of the body's edges whose middle point lies at height z (for
// `upright`: the edges running across z = 0 from bottom to top).
FilletSet edges_at(const Shape& body, bool upright, double radius) {
  FilletSet set;
  set.radius = radius;
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(body.edge(e)));
    const gp_Pnt first = curve.Value(curve.FirstParameter());
    const gp_Pnt last = curve.Value(curve.LastParameter());
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    const bool is_upright = std::abs(first.Z() - last.Z()) > 1.0;
    const bool on_outline = std::abs(first.Z() - last.Z()) < 1e-7 && std::abs(std::abs(middle.Z()) - kRadius) < 1e-7;
    if ((upright && is_upright) || (!upright && on_outline)) {
      set.edges.push_back(body.edge_name(e));
    }
  }
  return set;
}

// The area of the flat face at height z (the top at 20, the bottom at -20)
// and the number of planar faces elsewhere (a side face, or a strip of
// one, left).
double flat_at(const Shape& shape, double z) {
  double total = 0.0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const BRepAdaptor_Surface surface(shape.face(f));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - z) < 1e-7 &&
        surface.Plane().Axis().Direction().IsParallel(gp_Dir(0, 0, 1), 1e-9)) {
      total += area_of(shape.face(f));
    }
  }
  return total;
}

int sides_left(const Shape& shape) {
  int n = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const BRepAdaptor_Surface surface(shape.face(f));
    if (surface.GetType() == GeomAbs_Plane && !surface.Plane().Axis().Direction().IsParallel(gp_Dir(0, 0, 1), 1e-9)) {
      ++n;
    }
  }
  return n;
}

void check_full_round(const char* what, const Shape& body, std::size_t edges, double core_area, double expected) {
  const FilletSet outlines = edges_at(body, false, kRadius);
  CHECK(outlines.edges.size() == edges);
  const ShapePtr made = fillet("F3", body, {outlines});
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const double volume = volume_of(made->occt());
  std::printf("%s rounded with %g: %d faces, volume %.9f (exact %.9f), top %.9f (core %.9f)%s%s\n", what, kRadius,
              count_of(made->occt(), TopAbs_FACE), volume, expected, flat_at(*made, kRadius), core_area,
              notes_of(*made).empty() ? "" : ", ", notes_of(*made).c_str());
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  CHECK(count_of(made->occt(), TopAbs_SOLID) == 1);
  CHECK(closed(made->occt()));
  // At its exact size: nothing to tell (not 0.1 % smaller).
  CHECK(made->notes().empty() && made->infos().empty());
  for (int f = 0; f < made->face_count(); ++f) {
    CHECK(!made->face_names(f).empty());
  }
  CHECK(sides_left(*made) == 0);
  CHECK_NEAR_TOL(flat_at(*made, kRadius), core_area, 1e-6);
  CHECK_NEAR_TOL(flat_at(*made, -kRadius), core_area, 1e-6);
  CHECK_NEAR_TOL(volume, expected, 1e-6);
}

void test_stadium_full_round() {
  // The core: straight runs of 150 joined by half circles of 25.
  const double c = 45.0 - kRadius;
  const double core = 150.0 * 2.0 * c + kPi * c * c;
  check_full_round("the stadium", *stadium(), 8, core, full_round_volume(core, 300.0, c, kRadius));
}

void test_box_full_round() {
  const ShapePtr plain = box();
  const ShapePtr rounded = fillet("F2", *plain, {edges_at(*plain, true, kRadius)});
  CHECK(rounded != nullptr && BRepCheck_Analyzer(rounded->occt()).IsValid());
  if (!rounded) {
    return;
  }
  // The core: a rectangle 110 x 50 with sharp corners (c = 0, the corners'
  // roundings quarter balls).
  const double core = 110.0 * 50.0;
  check_full_round("the box", *rounded, 16, core, full_round_volume(core, 320.0, 0.0, kRadius));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_full_round_closed_chain) {
  test::guarded("test_stadium_full_round", test::test_stadium_full_round);
  test::guarded("test_box_full_round", test::test_box_full_round);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all tests passed\n");
  return 0;
}
