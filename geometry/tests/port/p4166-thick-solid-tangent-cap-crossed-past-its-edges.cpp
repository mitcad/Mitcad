// SPDX-License-Identifier: MIT
// Port patch 4166 (mitcad#4166, follow-up of mitcad#4139): a removed face
// met only tangentially all round, crossed by the offsets of faces lying
// past its edges.
//
// A block 60 x 40 x 25, its top edges rounded 4, a notch 4.8 x 4.8, 12.5
// deep centred on the top's edge at y 20, walls 2 inside, the top removed
// (Sharp). The notch's back wall (y 17.6) lies inside the rounding's reach
// (y 16 to 20): the notch cuts the rounding, not the top, so every edge of
// the top still bounds the rounding tangentially, and the faces' offsets
// never meet the top along its edges (patch 2462 ends the wall there in
// strips along the normal). But the rounding's offset vanishes between the
// top's edge and the back wall (their offsets would meet at y 15.6, past the
// top's edge at y 16), and the offsets of the back wall and of the notch's
// sides (x +-4.4) cross the top inside its outline. Before, the top was no
// cap: nothing ended those offsets there, the back wall's offset stopped on
// the vanished part of the rounding's offset (z 22.96), the sides' offsets
// were left whole, and the thick solid came out done and invalid (volume
// about 1.2e15 mm3). Expected: one valid solid whose wall ends on the top's
// plane over the notch (between y 15.6 and 16, x -4.4 to 4.4) and in strips
// along the top's edges elsewhere. Its volume is the body's less the cavity:
// the cavity of the rounded block alone (the box 56 x 36 x 21 from 2 up,
// its top edges rounded 2, and the slab 52 x 32 x 2 over it up to the top)
// less its part past the notch's offsets (x -4.4 to 4.4, y over 15.6, z over
// 10.5). Mitred roundings of radius r along a rectangle of perimeter p take
// r^2 (1 - pi/4) times the perimeter through their section's centroid,
// p - 8 r (10 - 3 pi) / (12 - 3 pi). The same with the back wall at y 17.0
// (the rounding's offset vanishing further from the edge).

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <GProp_GProps.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>

#include "port_test.hpp"

namespace {

// What mitred roundings of radius r take along the top edges of a box whose
// top is a x b.
double rounded_away(double a, double b, double r) {
  const double kPi = std::acos(-1.0);
  const double centroid = r * (10.0 - 3.0 * kPi) / (12.0 - 3.0 * kPi);
  return r * r * (1.0 - 0.25 * kPi) * (2.0 * (a + b) - 8.0 * centroid);
}

// The block with its top edges rounded 4 and the notch whose back wall is
// at y = back; its top face (null where not found).
TopoDS_Shape notched_block(double back, TopoDS_Shape& top) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -20.0, 0.0), 60.0, 40.0, 25.0).Shape();
  const TopoDS_Shape rounded =
      port::rounded(box, port::edges_where(box, [](const gp_Pnt& p) { return std::abs(p.Z() - 25.0) < 1e-6; }), 4.0);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(rounded, BRepPrimAPI_MakeBox(gp_Pnt(-2.4, back, 12.5), 4.8, 22.4 - back, 12.5).Shape());
  CHECK(cut.IsDone());
  const TopExp_Explorer solid(cut.Shape(), TopAbs_SOLID);
  const TopoDS_Shape body = solid.More() ? solid.Current() : cut.Shape();
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    if (std::abs(props.CentreOfMass().Z() - 25.0) < 1e-6) {
      top = it.Current();
    }
  }
  return body;
}

void check_wall(double back) {
  const double kPi = std::acos(-1.0);
  TopoDS_Shape top;
  const TopoDS_Shape body = notched_block(back, top);
  CHECK(port::valid(body));
  CHECK(!top.IsNull());
  if (body.IsNull() || top.IsNull()) {
    return;
  }
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(body, -2.0, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.AddFace(TopoDS::Face(top));
    maker.MakeThickSolid();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "back wall %g: the thick solid raised '%s'\n", back, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::fprintf(stderr, "back wall %g: the thick solid not done: error %d\n", back,
                 static_cast<int>(maker.Error()));
    return;
  }
  const TopoDS_Shape result = maker.Shape();
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // The notch's section through the rounding (axis y 16, z 21): its part
  // below the rounding and the part of the rounding's quarter disc past the
  // back wall (s from the axis), int_s^4 sqrt(16 - t^2) dt.
  const double s = back - 16.0;
  const double quarter_past = 4.0 * kPi - (0.5 * s * std::sqrt(16.0 - s * s) + 8.0 * std::asin(0.25 * s));
  const double depth = 20.0 - back;
  const double body_volume = 60.0 * 40.0 * 25.0 - rounded_away(60.0, 40.0, 4.0) - 4.8 * (depth * 8.5 + quarter_past);
  // The cavity's section past the back wall's offset (y over back - 2) and
  // over z 10.5, between x -4.4 and 4.4: from y back - 2 to 16 up to the top,
  // from 16 to 18 up to the inner rounding's axis (z 21) and its quarter
  // disc of radius 2.
  const double gap = 18.0 - back;
  const double past_the_notch = 8.8 * (gap * 14.5 + 2.0 * 10.5 + kPi);
  const double cavity = 56.0 * 36.0 * 21.0 - rounded_away(56.0, 36.0, 2.0) + 52.0 * 32.0 * 2.0 - past_the_notch;
  const double expected = body_volume - cavity;
  CHECK(std::abs(port::volume_of(body) - body_volume) <= 1e-6 * body_volume);
  const double volume = std::abs(port::volume_of(result));
  std::printf("back wall %g: the rounded and notched block's wall: %.4f mm3 (expected %.4f)\n", back, volume,
              expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
  // In the wall at the top's plane over the notch, in the cavity just
  // before it; in the wall under the rounding beside the notch, in the
  // cavity under the top beside the notch.
  const double front = back - 2.0;
  CHECK(BRepClass3d_SolidClassifier(result, gp_Pnt(0.0, 0.5 * (front + 16.0), 24.9), 1e-7).State() == TopAbs_IN);
  CHECK(BRepClass3d_SolidClassifier(result, gp_Pnt(0.0, front - 0.2, 24.9), 1e-7).State() == TopAbs_OUT);
  CHECK(BRepClass3d_SolidClassifier(result, gp_Pnt(10.0, 16.5, 24.0), 1e-7).State() == TopAbs_IN);
  CHECK(BRepClass3d_SolidClassifier(result, gp_Pnt(10.0, 15.5, 24.5), 1e-7).State() == TopAbs_OUT);
}

void test_top_crossed_by_a_notchs_offsets() {
  check_wall(17.6);
  check_wall(17.0);
}

} // namespace

MITCAD_PORT_TEST("4166", test_top_crossed_by_a_notchs_offsets);
