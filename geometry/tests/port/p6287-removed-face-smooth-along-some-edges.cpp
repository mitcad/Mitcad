// SPDX-License-Identifier: MIT
// Port patch 6287 (mitcad#6287): thick solids with sharp joins whose removed
// face the body meets smoothly along some of its edges and at an angle along
// the others. The offsets of the faces at an angle meet the removed face,
// those of the tangent ones run under it: the wall ends on the removed face
// beside the first and in strips along its normal from the smooth edges.
//
// Two bodies shelled 2 mm inside, one face removed: a box 40 x 30 x 20 whose
// two long top edges are rounded 4, the top removed; and a block of that size
// with a U groove along it (walls 8 apart, a half round bottom of radius 4),
// the round removed. Without the patch neither offset is done: the end
// faces' offsets get no loop between the tangent faces' offsets and the
// removed face.
//
// Expected: a valid solid of the body's volume less its cavity, from the
// bodies' dimensions. The reported cup, whose notch's round is such a face,
// and the patch's other changes are geometry.port.5467's.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kLength = 40.0;
constexpr double kWidth  = 30.0;
constexpr double kHeight = 20.0;
constexpr double kRadius = 4.0;
constexpr double kWall   = 2.0;

// The face of the body whose centre of area lies at `centre`.
TopoDS_Shape face_at(const TopoDS_Shape& body, const gp_Pnt& centre) {
  for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(faces.Current(), props);
    if (props.CentreOfMass().Distance(centre) < 1e-3) {
      return faces.Current();
    }
  }
  return TopoDS_Shape();
}

void check_shell(const TopoDS_Shape& body, const TopoDS_Shape& open, const char* what, double expected) {
  CHECK(port::valid(body));
  CHECK(!open.IsNull());
  if (body.IsNull() || open.IsNull()) {
    return;
  }
  NCollection_List<TopoDS_Shape> closing;
  closing.Append(open);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, closing, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: raised '%s'\n", what, failure.what());
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::printf("%s: not done\n", what);
    return;
  }
  const TopoDS_Shape wall   = maker.Shape();
  const double       volume = port::volume_of(wall);
  std::printf("%s: volume %.6f, expected %.6f, valid %d\n", what, volume, expected, port::valid(wall) ? 1 : 0);
  CHECK(port::valid(wall));
  CHECK(port::count_of(wall, TopAbs_SOLID) == 1);
  CHECK(std::abs(volume - expected) < 1e-6 * expected);
}

void test_top_with_two_rounded_edges_removed() {
  const TopoDS_Shape box  = BRepPrimAPI_MakeBox(kLength, kWidth, kHeight).Shape();
  const TopoDS_Shape body = port::rounded(box,
                                          port::edges_where(box,
                                                            [](const gp_Pnt& middle) {
                                                              return std::abs(middle.Z() - kHeight) < 1e-7
                                                                     && std::abs(middle.X() - 0.5 * kLength) < 1e-7;
                                                            }),
                                          kRadius);
  // The cavity's section: a rectangle with two corners rounded kRadius -
  // kWall, and the opening above it between the roundings.
  const double inner   = kRadius - kWall;
  const double section = (kWidth - 2.0 * kWall) * (kHeight - 2.0 * kWall) - 2.0 * (1.0 - 0.25 * kPi) * inner * inner
                         + (kWidth - 2.0 * kRadius) * kWall;
  const double whole = (kWidth * kHeight - 2.0 * (1.0 - 0.25 * kPi) * kRadius * kRadius) * kLength;
  check_shell(body, face_at(body, gp_Pnt(0.5 * kLength, 0.5 * kWidth, kHeight)), "the rounded box's top removed",
              whole - section * (kLength - 2.0 * kWall));
}

void test_round_of_a_groove_removed() {
  const double             middle = 0.5 * kWidth;
  const double             low    = 10.0; // the round's centre
  const std::vector<gp_Pnt> points = {gp_Pnt(0, middle + kRadius, low), gp_Pnt(0, middle + kRadius, kHeight),
                                      gp_Pnt(0, kWidth, kHeight),       gp_Pnt(0, kWidth, 0),
                                      gp_Pnt(0, 0, 0),                  gp_Pnt(0, 0, kHeight),
                                      gp_Pnt(0, middle - kRadius, kHeight), gp_Pnt(0, middle - kRadius, low)};
  BRepBuilderAPI_MakeWire profile;
  for (std::size_t i = 0; i + 1 < points.size(); ++i) {
    profile.Add(BRepBuilderAPI_MakeEdge(points[i], points[i + 1]).Edge());
  }
  const occ::handle<Geom_TrimmedCurve> round =
    GC_MakeArcOfCircle(points.back(), gp_Pnt(0, middle, low - kRadius), points.front()).Value();
  profile.Add(BRepBuilderAPI_MakeEdge(round).Edge());
  CHECK(profile.IsDone());
  if (!profile.IsDone()) {
    return;
  }
  const TopoDS_Shape body =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire(), true).Face(), gp_Vec(kLength, 0, 0)).Shape();
  // The cavity's section: the rectangle less the groove widened by the wall
  // above the round's centre and less the round itself below it.
  const double wide    = kRadius + kWall;
  const double section = (kWidth - 2.0 * kWall) * (kHeight - 2.0 * kWall) - 2.0 * wide * (kHeight - kWall - low)
                         - 0.5 * kPi * kRadius * kRadius;
  const double whole =
    (kWidth * kHeight - 2.0 * kRadius * (kHeight - low) - 0.5 * kPi * kRadius * kRadius) * kLength;
  check_shell(body, face_at(body, gp_Pnt(0.5 * kLength, middle, low - 2.0 * kRadius / kPi)),
              "the groove's round removed", whole - section * (kLength - 2.0 * kWall));
}

} // namespace

MITCAD_PORT_TEST("6287", test_top_with_two_rounded_edges_removed);
MITCAD_PORT_TEST("6287", test_round_of_a_groove_removed);
