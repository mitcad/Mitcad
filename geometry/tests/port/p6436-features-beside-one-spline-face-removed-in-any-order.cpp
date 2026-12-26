// SPDX-License-Identifier: MIT
// Port patch 6436: the defeaturing (BOPAlgo_RemoveFeatures) takes, for each
// feature, only its own part of a face's extension shared by several features
// (mitcad#6436), so that they are removed as each is alone, in any order, and
// puts all pieces of one spline face on one surface, so that they merge.
//
// The body: a loft of spline sides on a square plate, with a square post on
// its top set in from one side, which leaves a ledge 0.2 wide there. The
// loft's sides border the ledge (3 long) at their top and the plate's four
// sides (their whole length) at their bottom. Extended up by the plate's
// length, as the shared extension is, they run far past the point where they
// meet each other. The ledge and the plate's sides removed in both orders:
// one valid body, the same, of the volume each removal alone adds and with
// every side of the loft one face. Without the patch the loft's sides stay in
// pieces, 13 faces in the one order and 12 in the other, not 10.

#include <BOPAlgo_Alerts.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Wire.hxx>

#include "port_test.hpp"

namespace {

constexpr double kBottom = 6.0;  // half the loft's bottom, and the plate
constexpr double kTop = 3.0;     // half the loft's top
constexpr double kHeight = 10.0; // the loft's
constexpr double kPlate = 2.0;   // the plate's thickness
constexpr double kPost = 5.0;    // the post's height
constexpr double kLedge = 0.2;   // the ledge's width

TopoDS_Wire square(double half, double z) {
  BRepBuilderAPI_MakePolygon polygon;
  polygon.Add(gp_Pnt(-half, -half, z));
  polygon.Add(gp_Pnt(half, -half, z));
  polygon.Add(gp_Pnt(half, half, z));
  polygon.Add(gp_Pnt(-half, half, z));
  polygon.Close();
  return polygon.Wire();
}

// The body, every face on a spline surface.
TopoDS_Shape post_on_a_loft_on_a_plate() {
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(square(kBottom, 0.0));
  loft.AddWire(square(kTop, kHeight));
  loft.Build();
  const TopoDS_Shape plate =
      BRepPrimAPI_MakeBox(gp_Pnt(-kBottom, -kBottom, -kPlate), gp_Pnt(kBottom, kBottom, 0.0)).Shape();
  const TopoDS_Shape post =
      BRepPrimAPI_MakeBox(gp_Pnt(-kTop + kLedge, -kTop, kHeight), gp_Pnt(kTop, kTop, kHeight + kPost)).Shape();
  const TopoDS_Shape foot = BRepAlgoAPI_Fuse(plate, loft.Shape()).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Fuse(foot, post).Shape();
  return BRepBuilderAPI_NurbsConvert(body, true).Shape();
}

// The faces of `body` that lie between the heights `low` and `high` and are
// at least `tall` high.
NCollection_List<TopoDS_Shape> faces_between(const TopoDS_Shape& body, double low, double high, double tall) {
  NCollection_List<TopoDS_Shape> faces;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(f.Current(), box, false, false);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 > low - 0.01 && z1 < high + 0.01 && z1 - z0 >= tall) {
      faces.Append(f.Current());
    }
  }
  return faces;
}

// `body` without `first` and `then`, asked for in that order; null, with a
// line, where one of them stays.
TopoDS_Shape without(const TopoDS_Shape& body, const NCollection_List<TopoDS_Shape>& first,
                     const NCollection_List<TopoDS_Shape>& then, const char* what) {
  BRepAlgoAPI_Defeaturing maker;
  maker.SetShape(body);
  maker.AddFacesToRemove(first);
  maker.AddFacesToRemove(then);
  maker.SetRunParallel(false);
  maker.SetToFillHistory(true);
  maker.Build();
  if (!maker.IsDone() || maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature))) {
    std::fprintf(stderr, "%s: not removed\n", what);
    return TopoDS_Shape();
  }
  return maker.Shape();
}

void test_a_short_and_a_long_feature_removed_in_both_orders() {
  const TopoDS_Shape body = post_on_a_loft_on_a_plate();
  CHECK(port::valid(body));
  const NCollection_List<TopoDS_Shape> none;
  const NCollection_List<TopoDS_Shape> ledge = faces_between(body, kHeight, kHeight, 0.0);
  const NCollection_List<TopoDS_Shape> sides = faces_between(body, -kPlate, 0.0, 0.5 * kPlate);
  CHECK(ledge.Extent() == 1);
  CHECK(sides.Extent() == 4);
  if (ledge.Extent() != 1 || sides.Extent() != 4) {
    return;
  }

  // Each alone, and what each adds.
  const TopoDS_Shape no_ledge = without(body, ledge, none, "the ledge alone");
  const TopoDS_Shape no_sides = without(body, sides, none, "the plate's sides alone");
  CHECK(port::valid(no_ledge));
  CHECK(port::valid(no_sides));
  CHECK(port::count_of(no_ledge, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) - 1);
  CHECK(port::count_of(no_sides, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) - 4);
  if (no_ledge.IsNull() || no_sides.IsNull()) {
    return;
  }
  const double volume = port::volume_of(no_ledge) + port::volume_of(no_sides) - port::volume_of(body);

  // Together, in both orders.
  const TopoDS_Shape ledge_first = without(body, ledge, sides, "the ledge, then the plate's sides");
  const TopoDS_Shape sides_first = without(body, sides, ledge, "the plate's sides, then the ledge");
  for (const TopoDS_Shape& result : {ledge_first, sides_first}) {
    CHECK(port::valid(result));
    if (result.IsNull()) {
      continue;
    }
    CHECK_NEAR_TOL(port::volume_of(result), volume, 1e-6); // relative
    CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) - 5);
  }
}

MITCAD_PORT_TEST("6436", test_a_short_and_a_long_feature_removed_in_both_orders);

} // namespace
