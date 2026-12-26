// SPDX-License-Identifier: MIT
// Port patch 2715: the defeaturing (BOPAlgo_RemoveFeatures) where the faces
// next to the removed ones, trimmed by each other, do not close the gap:
// an adjacent face has to grow until it meets a face beyond them. The
// feature is tried once more with the extended faces trimmed also by the
// faces adjacent to the adjacent ones. An extended face that goes all the
// way round its surface (BRepLib::ExtendFace) has its seam opposite the
// face's middle, not through the face where the face runs across the
// surface's parameter origin. And where the final face merge joins faces
// across input edges the rebuilding of the solids only copied into an
// invalid face, it keeps those edges (geometry.delete_faces_gap_case, the
// reported delete, covers that part).
//
// The slot: a block 40 x 20 x 20 with a slot cut from below at one end
// (x -1 to 10, y 5 to 15, up to z = 8, its inner end a half cylinder of
// radius 5 about (10, 10) whose face runs from -90 to 90 degrees about +x,
// across the cylinder's parameter origin, without a seam). Its ceiling
// deleted: the slot's walls and rounded end rise to the top, which is no
// face next to the ceiling, and the overhang above the slot goes. Stock,
// the feature is not removed (the walls' extensions above the overhang
// reach the extensions' own bounds and are dropped; the rounded end's
// whole-round extension has its seam at +x, through the face). With the
// patch: valid, 14000 - 250 pi mm3, 10 faces.
//
// The extension alone: a face on a cylinder of radius 5 from -90 to 90
// degrees, extended all the way round. Stock its seam lies at 0 degrees,
// through the face's middle; with the patch at 180 degrees, opposite it.

#include <cmath>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBndLib.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BOPAlgo_Alerts.hxx>
#include <Bnd_Box.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The block with the slot cut from below at its end x = 0.
TopoDS_Shape slotted_block() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(40, 20, 20)).Shape();
  BRepBuilderAPI_MakePolygon sides;
  sides.Add(gp_Pnt(10, 15, -1));
  sides.Add(gp_Pnt(-1, 15, -1));
  sides.Add(gp_Pnt(-1, 5, -1));
  sides.Add(gp_Pnt(10, 5, -1));
  // The rounded end from -90 to 90 degrees about +x: across the circle's
  // parameter origin.
  const gp_Circ end(gp_Ax2(gp_Pnt(10, 10, -1), gp::DZ(), gp::DX()), 5.0);
  BRepBuilderAPI_MakeWire wire(sides.Wire());
  wire.Add(BRepBuilderAPI_MakeEdge(end, -0.5 * kPi, 0.5 * kPi).Edge());
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape slot = BRepPrimAPI_MakePrism(profile, gp_Vec(0, 0, 9)).Shape();
  return BRepAlgoAPI_Cut(block, slot).Shape();
}

// The faces lying in the plane z = level.
std::vector<TopoDS_Face> faces_at(const TopoDS_Shape& shape, double level) {
  std::vector<TopoDS_Face> out;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - level) < 1e-3 && std::abs(z1 - level) < 1e-3) {
      out.push_back(TopoDS::Face(f.Current()));
    }
  }
  return out;
}

// The slot's ceiling deleted: the overhang above the slot goes.
void test_slot_ceiling_removed_with_its_overhang() {
  const TopoDS_Shape body = slotted_block();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Face> ceiling = faces_at(body, 8.0);
  CHECK(ceiling.size() == 1);
  if (ceiling.size() != 1) {
    return;
  }
  BRepAlgoAPI_Defeaturing maker;
  maker.SetShape(body);
  maker.AddFaceToRemove(ceiling.front());
  maker.SetRunParallel(false);
  maker.SetToFillHistory(true);
  maker.Build();
  CHECK(maker.IsDone());
  CHECK(!maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature)));
  if (!maker.IsDone() || maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature))) {
    return;
  }
  const TopoDS_Shape shape = maker.Shape();
  CHECK(port::valid(shape));
  CHECK(maker.IsDeleted(ceiling.front()));
  // The block less the slot's profile all the way up.
  CHECK_NEAR_TOL(port::volume_of(shape), 14000.0 - 250.0 * kPi, 1e-6);
  // The top and bottom (each open at the slot), the end x = 40, the two
  // pieces of the end x = 0, the sides y = 0 and y = 20, the slot's walls
  // and its rounded end.
  CHECK(port::count_of(shape, TopAbs_FACE) == 10);
  CHECK(faces_at(shape, 8.0).empty());
}

// The extension of a face across its cylinder's parameter origin all the
// way round: its seam opposite the face.
void test_whole_round_extension_seam_opposite_the_face() {
  const occ::handle<Geom_CylindricalSurface> cylinder =
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp::DZ(), gp::DX()), 5.0);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(cylinder, -0.5 * kPi, 0.5 * kPi, 0.0, 8.0, 1e-7).Face();
  TopoDS_Face extended;
  BRepLib::ExtendFace(face, 20.0, true, true, true, true, extended);
  CHECK(!extended.IsNull());
  if (extended.IsNull()) {
    return;
  }
  // Each edge once: the explorer meets a seam twice, once in each sense.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(extended, TopAbs_EDGE, edges);
  int seams = 0;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    if (!BRep_Tool::IsClosed(edge, extended) || BRep_Tool::Degenerated(edge)) {
      continue;
    }
    ++seams;
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    CHECK(!curve.IsNull());
    if (!curve.IsNull()) {
      // At 180 degrees: x = -5.
      const gp_Pnt middle = curve->Value(0.5 * (first + last));
      CHECK(std::abs(middle.X() + 5.0) < 1e-6);
      CHECK(std::abs(middle.Y()) < 1e-6);
    }
  }
  CHECK(seams == 1);
  // The face is the whole round: 2 pi r times its extended height.
  CHECK(port::area_of(extended) > 2.0 * kPi * 5.0 * 8.0);
}

} // namespace

MITCAD_PORT_TEST("2715", test_slot_ceiling_removed_with_its_overhang);
MITCAD_PORT_TEST("2715", test_whole_round_extension_seam_opposite_the_face);
