// SPDX-License-Identifier: MIT
// Port patch 4956: the defeaturing (BOPAlgo_RemoveFeatures) does not grow a
// face round its periodic direction where both its sides across that
// direction run on tangentially into faces that stay: a rounding between two
// kept faces, next to a removed feature along its length, is grown along its
// length only. Stock such a face was grown round like any periodic face, by
// the reach (the kernel's own: the feature's diagonal), so that it closed all
// the way round. On a reported plate (mitcad#4956) a pocket's foot rounding,
// its range starting at its seam on its edge with the chamfer, closed with
// its seam on that edge and the gap's faces were trimmed to the wrong pieces
// (134 mm3 added where about 22 are taken); on the wedge of port test 3818
// the corner roundings closed round made the strips' removal take 84 s and
// fail. With the patch both come away right (the plate in the OCCT lab's case
// 4956-pocket-far-walls-group-removed, the wedge in port test 6132).
//
// A first version of the patch turned the seam of such a closed face off its
// edge instead; the wedge's removal then ran past 900 s (bundle check:
// geometry.port.3818 and a reported nut's roundings slowed to their limits).

#include <cmath>
#include <functional>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The optimal bounding box of a shape: x0, y0, z0, x1, y1, z1.
struct Extent {
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
};

Extent extent_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  Extent e;
  box.Get(e.x0, e.y0, e.z0, e.x1, e.y1, e.z1);
  return e;
}

// The faces of the shape whose extent passes the test.
NCollection_List<TopoDS_Shape> faces_where(const TopoDS_Shape& shape,
                                           const std::function<bool(const TopoDS_Face&, const Extent&)>& keep) {
  NCollection_List<TopoDS_Shape> faces;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    if (keep(face, extent_of(face))) {
      faces.Append(face);
    }
  }
  return faces;
}

// Removes the faces with the given reach (0: the kernel's own); a null shape
// when the removal fails or is refused.
TopoDS_Shape removed(const TopoDS_Shape& body, const NCollection_List<TopoDS_Shape>& faces, double reach) {
  BRepAlgoAPI_Defeaturing maker;
  maker.SetShape(body);
  maker.AddFacesToRemove(faces);
  maker.SetRunParallel(false);
  maker.SetToFillHistory(false);
  if (reach > 0.0) {
    maker.SetMaximumFaceExtension(reach);
  }
  maker.Build();
  if (!maker.IsDone() || maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature))) {
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// A box 30 x 10 x 10, its edge between the top and the front (y = 0, z = 10)
// rounded with 2, and a boss x 12 to 18, y -3 to 5, z 5 to 12 fused on: the
// rounding cut in two pieces, each running on tangentially into the top and
// the front across it, the boss's six faces beside them along it. The boss
// removed with a reach of 6 and with the kernel's own: the pieces grow along
// their length (not round) and meet; the result is the rounded box.
void test_rounding_between_kept_faces_grown_along() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(30, 10, 10)).Shape();
  const auto front_top = [](const gp_Pnt& p) { return std::abs(p.Y()) < 1e-9 && std::abs(p.Z() - 10.0) < 1e-9; };
  const TopoDS_Shape rounded = port::rounded(box, port::edges_where(box, front_top), 2.0);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return;
  }
  const TopoDS_Shape boss = BRepPrimAPI_MakeBox(gp_Pnt(12, -3, 5), gp_Pnt(18, 5, 12)).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(rounded, boss).Shape(), true, true, false);
  unify.Build();
  const TopoDS_Shape body = unify.Shape();
  CHECK(port::valid(body));
  // The rounding's two pieces, each starting at its surface's period origin
  int pieces = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Cylinder) {
      ++pieces;
      CHECK(std::abs(surface.FirstUParameter()) < 1e-12);
    }
  }
  CHECK(pieces == 2);
  const NCollection_List<TopoDS_Shape> feature = faces_where(body, [](const TopoDS_Face&, const Extent& e) {
    return e.x0 > 12.0 - 1e-6 && e.x1 < 18.0 + 1e-6 && (e.y0 < -1e-6 || e.z1 > 10.0 + 1e-6);
  });
  CHECK(feature.Extent() == 6);
  const double expected = 3000.0 - 30.0 * (4.0 - kPi);
  for (const double reach : {6.0, 0.0}) {
    const TopoDS_Shape shape = removed(body, feature, reach);
    CHECK(!shape.IsNull());
    if (shape.IsNull()) {
      continue;
    }
    CHECK(port::valid(shape));
    CHECK_NEAR_TOL(port::volume_of(shape), expected, 1e-4);
    // The box's six faces and the rounding, its pieces one face again.
    CHECK(port::count_of(shape, TopAbs_FACE) == 7);
  }
}

} // namespace

MITCAD_PORT_TEST("4956", test_rounding_between_kept_faces_grown_along);
