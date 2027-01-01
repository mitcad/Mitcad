// SPDX-License-Identifier: MIT
// Port patch 8494 (W-494): the rounding round a whole rim that a slanting plane
// cuts, of a cylinder and of a cone. Its surface, a rational B-spline, closes on
// itself along the rim to 1e-14 mm, but does not say so where the weights at
// its two ends differ in their last digits.
// - BRepLib::ExtendFace extends it across the rim only, with one seam, and past
//   its ends only where they are farther apart than 1e-7 mm. Without the patch
//   it was extended over itself, two of its four edges in one place.
// - A notch cut through the rounding, taken away again, gives the body from
//   before the notch, or is said to be not removed and the body is as it was
//   (across the line where the ring closes; why it is not is no fault of the
//   ring's ends). Without the patch it gives a body that is not valid, or,
//   where the ring says that it closes, a valid one with the rim sharp, 95 mm3
//   too large.

#include <cmath>
#include <cstdio>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

using Spline = occ::handle<Geom_BSplineSurface>;

constexpr double kLevel = 30.0;

struct Post {
  TopoDS_Shape shape;
  Spline ring;
};

// A post cut at the height 30 by a plane tilted about y, the whole rim rounded;
// the rounding's last weights are the first ones times `weights`.
Post rounded_post(bool cone, double weights) {
  const TopoDS_Shape post = cone ? BRepPrimAPI_MakeCone(20.0, 12.0, 45.0).Shape()
                                 : BRepPrimAPI_MakeCylinder(16.0, 45.0).Shape();
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, kLevel), gp_Dir(0, 1, 0)), cone ? 0.2 : 0.3);
  const TopoDS_Shape above =
      BRepBuilderAPI_Transform(BRepPrimAPI_MakeBox(gp_Pnt(-60, -60, kLevel), gp_Pnt(60, 60, 100)).Shape(), turn, true)
          .Shape();
  const TopoDS_Shape cut = BRepAlgoAPI_Cut(post, above).Shape();
  const gp_Pln plane = gp_Pln(gp_Pnt(0, 0, kLevel), gp_Dir(0, 0, 1)).Transformed(turn);
  TopoDS_Edge rim;
  for (TopExp_Explorer ex(cut, TopAbs_EDGE); ex.More(); ex.Next()) {
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(TopoDS::Edge(ex.Current()), first, last);
    if (!curve.IsNull() && plane.Distance(curve->Value(first)) < 1.0e-6 &&
        plane.Distance(curve->Value(first + 0.4 * (last - first))) < 1.0e-6) {
      rim = TopoDS::Edge(ex.Current());
    }
  }
  CHECK(!rim.IsNull());
  if (rim.IsNull()) {
    return {};
  }
  BRepFilletAPI_MakeFillet fillet(cut);
  fillet.Add(cone ? 5.0 : 2.0, rim);
  Post made;
  made.shape = port::built(fillet, "rounding");
  if (!made.shape.IsNull() && !fillet.Generated(rim).IsEmpty()) {
    made.ring =
        occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(TopoDS::Face(fillet.Generated(rim).First())));
  }
  CHECK(!made.ring.IsNull());
  if (made.ring.IsNull()) {
    return {};
  }
  for (int i = 1; i <= made.ring->NbUPoles(); ++i) {
    made.ring->SetWeight(i, made.ring->NbVPoles(), made.ring->Weight(i, 1) * weights);
  }
  return made;
}

void test_ring_extended_across_its_rim_only() {
  for (const bool cone : {false, true}) {
    const Post post = rounded_post(cone, 1.0 + 1.0e-14);
    if (post.ring.IsNull()) {
      continue;
    }
    CHECK(!post.ring->IsVClosed());
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    post.ring->Bounds(u0, u1, v0, v1);
    for (const double gap : {0.0, 5.0e-8, 1.0e-6}) {
      const Spline ring = occ::down_cast<Geom_BSplineSurface>(post.ring->Copy());
      for (int i = 1; i <= ring->NbUPoles(); ++i) {
        ring->SetPole(i, ring->NbVPoles(), ring->Pole(i, 1).Translated(gp_Vec(0, 0, gap)));
      }
      const TopoDS_Face face = BRepBuilderAPI_MakeFace(ring, Precision::Confusion()).Face();
      TopoDS_Face extended;
      BRepLib::ExtendFace(face, 3.0, true, true, true, true, extended);
      double a0 = 0.0, a1 = 0.0, b0 = 0.0, b1 = 0.0;
      BRep_Tool::Surface(extended)->Bounds(a0, a1, b0, b1);
      const int edges = port::count_of(extended, TopAbs_EDGE);
      std::printf("%s, ends %g apart: along %.6g..%.6g to %.6g..%.6g, %d edges\n", cone ? "cone" : "cylinder", gap,
                  v0, v1, b0, b1, edges);
      CHECK(a0 < u0 - 1.0 && a1 > u1 + 1.0);
      if (gap > 1.0e-7) {
        CHECK(b0 < v0 - 1.0 && b1 > v1 + 1.0);
        CHECK(edges == 4);
      } else {
        CHECK(std::abs(b0 - v0) < Precision::PConfusion() && std::abs(b1 - v1) < Precision::PConfusion());
        CHECK(edges == 3);
        CHECK(port::valid(extended));
      }
    }
  }
}

// The faces of the notch: its two upright walls across y, the one across x and
// its floor.
NCollection_List<TopoDS_Shape> notch_faces(const TopoDS_Shape& body) {
  NCollection_List<TopoDS_Shape> faces;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const occ::handle<Geom_Plane> plane = occ::down_cast<Geom_Plane>(BRep_Tool::Surface(TopoDS::Face(f.Current())));
    if (plane.IsNull()) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(f.Current(), props);
    const double upright = std::abs(plane->Pln().Axis().Direction().Z());
    if (upright < 1.0e-9 || (upright > 1.0 - 1.0e-9 && props.CentreOfMass().Z() > 5.0)) {
      faces.Append(f.Current());
    }
  }
  return faces;
}

// A notch 5 wide through the rounding across the line where the ring closes.
void check_notch_removed(bool cone, double weights) {
  const Post post = rounded_post(cone, weights);
  if (post.ring.IsNull()) {
    return;
  }
  const TopoDS_Shape notched =
      BRepAlgoAPI_Cut(post.shape, BRepPrimAPI_MakeBox(gp_Pnt(8, -2, 10), gp_Pnt(40, 3, 60)).Shape()).Shape();
  const NCollection_List<TopoDS_Shape> faces = notch_faces(notched);
  CHECK(faces.Extent() == 4);
  BRepAlgoAPI_Defeaturing maker;
  maker.SetShape(notched);
  maker.AddFacesToRemove(faces);
  maker.SetRunParallel(false);
  maker.Build();
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const bool refused = maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature));
  const double expected = port::volume_of(refused ? notched : post.shape);
  const double volume = port::volume_of(maker.Shape());
  std::printf("%s, weights off by %g: notch %s, valid %d, volume %.6f, expected %.6f\n", cone ? "cone" : "cylinder",
              weights - 1.0, refused ? "not removed" : "removed", port::valid(maker.Shape()) ? 1 : 0, volume, expected);
  CHECK(port::valid(maker.Shape()));
  // (Relative; the cone's faces fit within 0.0007 mm, 0.18 mm3.)
  CHECK_NEAR_TOL(volume, expected, 1.0e-5);
}

void test_notch_in_a_ring_that_says_it_closes() { check_notch_removed(false, 1.0); }

void test_notch_in_a_ring_that_does_not_say_so() { check_notch_removed(true, 1.0 + 1.0e-14); }

MITCAD_PORT_TEST("8494", test_ring_extended_across_its_rim_only);
MITCAD_PORT_TEST("8494", test_notch_in_a_ring_that_says_it_closes);
MITCAD_PORT_TEST("8494", test_notch_in_a_ring_that_does_not_say_so);

} // namespace
