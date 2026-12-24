// SPDX-License-Identifier: MIT
// Port patch 6070: the defeaturing (BOPAlgo_RemoveFeatures) can stop at the
// first feature that cannot be removed (SetStopAtFirstFailure, mitcad#6070),
// for a caller that has no use for the shape with only some of them removed.
//
// The body: a block 40 x 20 x 20 with two blind holes of radius 3, 8 deep,
// from below. Its top cannot be removed: the four sides grown up never meet.
// The top and the holes to be removed, the top first: by default the holes
// go all the same, with a warning for the top; with the option the body
// comes back as it was, with that warning and nothing modified. The holes
// alone: the same block with and without the option.

#include <BOPAlgo_Alerts.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepBndLib.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_List.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHoleVolume = 9.0 * 8.0 * 3.14159265358979323846;

TopoDS_Shape block_with_holes() {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(40, 20, 20)).Shape();
  for (const double x : {10.0, 30.0}) {
    const TopoDS_Shape hole = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, 10, 0), gp::DZ()), 3.0, 8.0).Shape();
    body = BRepAlgoAPI_Cut(body, hole).Shape();
  }
  return body;
}

// The faces of `body` whose box lies between the heights `low` and `high`.
NCollection_List<TopoDS_Shape> faces_between(const TopoDS_Shape& body, double low, double high) {
  NCollection_List<TopoDS_Shape> faces;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(f.Current(), box, false, false);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 > low - 1e-3 && z1 < high + 1e-3 && z1 > low + 1e-3) {
      faces.Append(f.Current());
    }
  }
  return faces;
}

void remove(BRepAlgoAPI_Defeaturing& maker, const TopoDS_Shape& body, const NCollection_List<TopoDS_Shape>& first,
            const NCollection_List<TopoDS_Shape>& then, bool stop) {
  maker.SetShape(body);
  maker.AddFacesToRemove(first);
  maker.AddFacesToRemove(then);
  maker.SetStopAtFirstFailure(stop);
  maker.SetRunParallel(false);
  maker.SetToFillHistory(true);
  maker.Build();
}

bool one_stays(const BRepAlgoAPI_Defeaturing& maker) {
  return maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature));
}

void test_removal_stopped_at_the_feature_that_stays() {
  const TopoDS_Shape body = block_with_holes();
  CHECK(port::valid(body));
  CHECK_NEAR_TOL(port::volume_of(body), 16000.0 - 2.0 * kHoleVolume, 1e-6);
  // The walls and ends of the holes (from 0 and at 8), and the top.
  const NCollection_List<TopoDS_Shape> holes = faces_between(body, 0.0, 8.0);
  const NCollection_List<TopoDS_Shape> top = faces_between(body, 19.0, 20.0);
  CHECK(holes.Extent() == 4);
  CHECK(top.Extent() == 1);
  if (holes.Extent() != 4 || top.Extent() != 1) {
    return;
  }

  // By default the holes go, and the top stays with a warning.
  BRepAlgoAPI_Defeaturing all;
  remove(all, body, top, holes, false);
  CHECK(all.IsDone() && one_stays(all));
  CHECK_NEAR_TOL(port::volume_of(all.Shape()), 16000.0, 1e-6);
  CHECK(all.IsDeleted(holes.First()));

  // With the option the body comes back as it was, with the warning.
  BRepAlgoAPI_Defeaturing stopped;
  remove(stopped, body, top, holes, true);
  CHECK(stopped.IsDone() && one_stays(stopped));
  CHECK(stopped.Shape().IsSame(body));
  CHECK(!stopped.HasModified());
  CHECK(!stopped.HasDeleted());
  CHECK(!stopped.IsDeleted(holes.First()));
}

void test_removal_of_features_that_all_go_is_the_same() {
  const TopoDS_Shape body = block_with_holes();
  const NCollection_List<TopoDS_Shape> holes = faces_between(body, 0.0, 8.0);
  CHECK(holes.Extent() == 4);
  for (const bool stop : {false, true}) {
    BRepAlgoAPI_Defeaturing maker;
    remove(maker, body, holes, NCollection_List<TopoDS_Shape>(), stop);
    CHECK(maker.IsDone() && !one_stays(maker));
    if (!maker.IsDone()) {
      return;
    }
    CHECK(port::valid(maker.Shape()));
    CHECK_NEAR_TOL(port::volume_of(maker.Shape()), 16000.0, 1e-6);
    CHECK(port::count_of(maker.Shape(), TopAbs_FACE) == 6);
    for (NCollection_List<TopoDS_Shape>::Iterator it(holes); it.More(); it.Next()) {
      CHECK(maker.IsDeleted(it.Value()));
    }
  }
}

MITCAD_PORT_TEST("6070", test_removal_stopped_at_the_feature_that_stays);
MITCAD_PORT_TEST("6070", test_removal_of_features_that_all_go_is_the_same);

} // namespace
