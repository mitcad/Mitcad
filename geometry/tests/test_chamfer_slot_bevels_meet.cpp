// SPDX-License-Identifier: MIT
// MitCad's chamfer of every edge of a plate's underside where a ring cut by
// three slots 3 wide stands under it, chamfered 1.5 (mitcad#4161, port
// patch 4161): each slot's walls' bevels meet on its middle line and the
// underside falls into the disc of radius 10.5 inside the ring and the
// square 57 x 57 less the disc of radius 16.5. Before the patch the kernel
// could not build it at its size and the chamfer was built 0.1 % smaller,
// leaving a strip 0.003 wide of the underside in each slot (the underside
// one face, with an info saying it was built smaller). Now it is built at
// its size, with no such info.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using mitcad::geometry::ChamferSet;
using mitcad::geometry::Shape;

constexpr double kPi = 3.14159265358979323846;

// Whether the face lies on the plane z = 0, facing up or down.
bool on_underside_plane(const TopoDS_Face& face) {
  const occ::handle<Geom_Plane> plane = occ::down_cast<Geom_Plane>(BRep_Tool::Surface(face));
  return !plane.IsNull() && std::abs(plane->Location().Z()) < 1e-9 &&
         std::abs(std::abs(plane->Axis().Direction().Z()) - 1.0) < 1e-12;
}

// The plate 60 x 60 x 2 with the ring of radii 12 and 15 standing 8 under
// it, cut by slots 3 wide at -90, 30 and 150 degrees; its faces named.
Shape plate_with_slotted_ring() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-30, -30, 0), 60, 60, 2).Shape();
  const TopoDS_Shape outer = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -8), gp::DZ()), 15, 8).Shape();
  const TopoDS_Shape inner = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -9), gp::DZ()), 12, 10).Shape();
  TopoDS_Shape ring = BRepAlgoAPI_Cut(outer, inner).Shape();
  for (const double degrees : {-90.0, 30.0, 150.0}) {
    const TopoDS_Shape along_y = BRepPrimAPI_MakeBox(gp_Pnt(-1.5, 0, -9), 3, 20, 9).Shape();
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp::DZ()), (degrees - 90.0) * kPi / 180.0);
    ring = BRepAlgoAPI_Cut(ring, BRepBuilderAPI_Transform(along_y, turn, true).Shape()).Shape();
  }
  const TopoDS_Shape occt = BRepAlgoAPI_Fuse(plate, ring).Shape();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(occt, TopAbs_FACE, faces);
  std::vector<Shape::NamedFace> named;
  for (int i = 1; i <= faces.Extent(); ++i) {
    named.push_back({faces(i), {"F1:f" + std::to_string(i)}});
  }
  return Shape(occt, named);
}

// The name of the plate's underside.
std::string underside_name(const Shape& body) {
  for (int f = 0; f < body.face_count(); ++f) {
    if (on_underside_plane(body.face(f)) && !body.face_names(f).empty()) {
      return body.face_names(f).front();
    }
  }
  return std::string();
}

// The areas of the faces on the underside's plane, smallest first.
std::vector<double> underside_areas(const Shape& shape) {
  std::vector<double> areas;
  for (int f = 0; f < shape.face_count(); ++f) {
    if (on_underside_plane(shape.face(f))) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(shape.face(f), props);
      areas.push_back(props.Mass());
    }
  }
  std::sort(areas.begin(), areas.end());
  return areas;
}

void test_bevels_meet_in_the_slots() {
  const Shape body = plate_with_slotted_ring();
  const std::string underside = underside_name(body);
  CHECK(!underside.empty());
  ChamferSet set;
  set.faces = {underside};
  set.spec.distance = 1.5;
  try {
    const auto result = mitcad::geometry::chamfer("F2", body, {set});
    const bool valid = BRepCheck_Analyzer(result->occt()).IsValid();
    std::printf("bevelled 1.5: valid %d\n", valid ? 1 : 0);
    CHECK(valid);
    // Built at its size: no info or note of a smaller chamfer.
    for (const std::string& info : result->infos()) {
      std::printf("info: %s\n", info.c_str());
      CHECK(info.find("smaller") == std::string::npos);
    }
    for (const std::string& note : result->notes()) {
      std::printf("note: %s\n", note.c_str());
      CHECK(note.find("smaller") == std::string::npos);
    }
    const std::vector<double> areas = underside_areas(*result);
    const double disc = kPi * 10.5 * 10.5;
    const double rest = 57.0 * 57.0 - kPi * 16.5 * 16.5;
    std::printf("underside faces: %d", static_cast<int>(areas.size()));
    for (const double area : areas) {
      std::printf(" %.6f", area);
    }
    std::printf(" (expected %.6f %.6f)\n", disc, rest);
    CHECK(areas.size() == 2u);
    if (areas.size() == 2u) {
      CHECK(std::abs(areas[0] - disc) <= 1e-6 * disc);
      CHECK(std::abs(areas[1] - rest) <= 1e-6 * rest);
    }
  } catch (const std::exception& error) {
    std::printf("bevelled 1.5: %s\n", error.what());
    CHECK(false);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_slot_bevels_meet) {
  test::guarded("test_bevels_meet_in_the_slots", test::test_bevels_meet_in_the_slots);
  if (test::failures == 0) {
    std::puts("test_chamfer_slot_bevels_meet: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
