// SPDX-License-Identifier: MIT
// Port patch 4161: the walls of a slot 3 wide bevelled 1.5 each, so that
// their bevels meet on the slot's middle line, where the bevels of the arcs
// of the same face's rim meet them at both ends of that line (mitcad#4161).
//
// The body: a plate 60 x 60 x 2 (z from 0 to 2) with a ring of radii 12 and
// 15 standing 8 under it, cut by three slots 3 wide (at -90, 30 and 150
// degrees). The plate's underside is one face: the square with the ring's
// three pieces cut out, each piece's foot two arcs and two slot walls. Every
// edge of the underside chamfered 1.5 (equal distance), as MitCad's
// chamfers run (tangent chains stopping where their edges turn unless the
// next edge is given too, faces meeting tangentially taken): the bevels of
// each slot's walls meet on its middle line, the arcs' bevels on either side
// meet them at the line's ends (on the circles of radius 10.5 and 16.5), and
// the underside falls into two faces: the disc of radius 10.5 inside the
// ring and the square 57 x 57 less the disc of radius 16.5. Before the
// patch the chamfer failed: the two walls' bevels were taken to intersect
// each other ("fillets have too big radiuses"), as the pair of contours
// meeting on one line was left out where other bevels reach their edges'
// vertices (port patch 0270, mitcad#1883) and where the two walls run
// opposite ways along the line. At 1.4 the bevels in the slots do not meet
// and the underside stays one face, as without the patch.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_Map.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The plate with the slotted ring under it.
TopoDS_Shape plate_with_slotted_ring() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-30, -30, 0), 60, 60, 2).Shape();
  const TopoDS_Shape outer = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -8), gp::DZ()), 15, 8).Shape();
  const TopoDS_Shape inner = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -9), gp::DZ()), 12, 10).Shape();
  TopoDS_Shape ring = BRepAlgoAPI_Cut(outer, inner).Shape();
  for (const double degrees : {-90.0, 30.0, 150.0}) {
    // (Along +y, turned to the slot's direction.)
    const TopoDS_Shape along_y = BRepPrimAPI_MakeBox(gp_Pnt(-1.5, 0, -9), 3, 20, 9).Shape();
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp::DZ()), (degrees - 90.0) * kPi / 180.0);
    ring = BRepAlgoAPI_Cut(ring, BRepBuilderAPI_Transform(along_y, turn, true).Shape()).Shape();
  }
  const TopoDS_Shape body = BRepAlgoAPI_Fuse(plate, ring).Shape();
  CHECK(port::valid(body));
  return body;
}

// The planar faces of the shape at z = 0 facing down.
std::vector<TopoDS_Face> undersides(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face face = TopoDS::Face(ex.Current());
    const occ::handle<Geom_Plane> plane = occ::down_cast<Geom_Plane>(BRep_Tool::Surface(face));
    if (plane.IsNull() || std::abs(plane->Location().Z()) > 1e-9 ||
        std::abs(std::abs(plane->Axis().Direction().Z()) - 1.0) > 1e-12) {
      continue;
    }
    // (The plate's underside, not the ring's: the ring's feet are at z = -8.)
    faces.push_back(face);
  }
  return faces;
}

// Every edge of the face chamfered d, as MitCad's chamfer runs.
TopoDS_Shape chamfer_face(const TopoDS_Shape& body, const TopoDS_Face& face, double d) {
  std::vector<TopoDS_Edge> edges;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    if (given.Add(ex.Current())) {
      edges.push_back(TopoDS::Edge(ex.Current()));
    }
  }
  // (The square's 4, each ring piece's two arcs and two walls: 16 or more,
  // as the fuse may leave an arc in two pieces where it crosses its
  // cylinder's seam.)
  std::printf("underside edges: %d\n", static_cast<int>(edges.size()));
  CHECK(edges.size() >= 16u);
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  chamfer.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(d, edge);
    }
  }
  return port::built(chamfer, "chamfer");
}

// The areas of the underside's faces, smallest first.
std::vector<double> underside_areas(const TopoDS_Shape& shape) {
  std::vector<double> areas;
  for (const TopoDS_Face& face : undersides(shape)) {
    areas.push_back(port::area_of(face));
  }
  std::sort(areas.begin(), areas.end());
  return areas;
}

// Within a millionth of the expected area.
bool near_area(double area, double expected) { return std::abs(area - expected) <= 1e-6 * expected; }

// Bevelled 1.5: built, one valid solid, the underside in the two faces.
void test_slot_bevels_meet_on_the_middle_line() {
  const TopoDS_Shape body = plate_with_slotted_ring();
  const std::vector<TopoDS_Face> faces = undersides(body);
  CHECK(faces.size() == 1u);
  if (faces.size() != 1u) {
    return;
  }
  const TopoDS_Shape result = chamfer_face(body, faces.front(), 1.5);
  const bool built = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("bevelled 1.5: %s\n", built ? "one valid solid" : "not one valid solid");
  CHECK(built);
  if (!built) {
    return;
  }
  const std::vector<double> areas = underside_areas(result);
  const double disc = kPi * 10.5 * 10.5;
  const double rest = 57.0 * 57.0 - kPi * 16.5 * 16.5;
  std::printf("underside faces: %d", static_cast<int>(areas.size()));
  for (const double area : areas) {
    std::printf(" %.6f", area);
  }
  std::printf(" (expected %.6f %.6f)\n", disc, rest);
  CHECK(areas.size() == 2u);
  if (areas.size() == 2u) {
    CHECK(near_area(areas[0], disc));
    CHECK(near_area(areas[1], rest));
  }
}

// The boundary: bevelled 1.4, the bevels in the slots 0.2 apart, the
// underside one face (the square 57.2 x 57.2 less the ring's foot grown by
// the bevels), as without the patch.
void test_slot_bevels_apart() {
  const TopoDS_Shape body = plate_with_slotted_ring();
  const std::vector<TopoDS_Face> faces = undersides(body);
  CHECK(faces.size() == 1u);
  if (faces.size() != 1u) {
    return;
  }
  const TopoDS_Shape result = chamfer_face(body, faces.front(), 1.4);
  const bool built = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("bevelled 1.4: %s\n", built ? "one valid solid" : "not one valid solid");
  CHECK(built);
  if (built) {
    const std::vector<double> areas = underside_areas(result);
    std::printf("underside faces: %d\n", static_cast<int>(areas.size()));
    CHECK(areas.size() == 1u);
  }
}

} // namespace

MITCAD_PORT_TEST("4161", test_slot_bevels_meet_on_the_middle_line);
MITCAD_PORT_TEST("4161", test_slot_bevels_apart);
