// SPDX-License-Identifier: MIT
// Port patch 7055 (mitcad#7055): a rounding that stops part of the way tells
// where (ChFi3d_Builder::WalkStop, patch 5890) also where the walk of its
// next piece takes no step.
//
// A round bar along z narrows from z = -30 to z = 60 and is cut off by a
// slanted plane through (0, 0, 30); the slanted end's rim is rounded wider
// than a ball rolls all round it. A walk that takes no step dropped the note
// of the walk before it, and the stop was not told. It is now the end of the
// last piece walked, or the start found where no piece was walked.
//
// The stop is the middle of the two contacts of the rounding's section there:
// a point inside the bar, as the bar is convex, less than the radius from the
// rim.
//
// A chamfer walks with the same code (mitcad#7331): the slanted end's rim of a
// round bar of radius 10, cut at 45 degrees, bevelled 1 on the slanted face
// and 21 on the bar's side. Square to the rim the side reaches 21 from it
// only near the rim's two tips; the walk starts at one and stops where the
// farthest place of the side is 21 away, which the test works out for itself.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <ChFi3d_Builder.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kLow = -30.0;   // the bar's lower end
constexpr double kLength = 90.0; // and its length
constexpr double kTop = 30.0;    // where the slanted plane meets the bar's axis

// A bar's radii at its two ends and the slanted plane's tilt about y.
struct Bar {
  double wide;
  double narrow;
  double degrees;

  double narrowing() const { return (wide - narrow) / kLength; }
  // The side's radius at z = 0, as if it ran there.
  double at_zero() const { return wide + narrowing() * kLow; }
  gp_Dir slant() const {
    const double tilt = degrees * kPi / 180.0;
    return gp_Dir(std::sin(tilt), 0.0, std::cos(tilt));
  }
  double above_slant(const gp_Pnt& p) const {
    return gp_Vec(gp_Pnt(0.0, 0.0, kTop), p).Dot(gp_Vec(slant()));
  }
  double off_side(const gp_Pnt& p) const {
    return (std::hypot(p.X(), p.Y()) - at_zero() + narrowing() * p.Z()) / std::hypot(1.0, narrowing());
  }
};

TopoDS_Shape body_of(const Bar& bar) {
  const TopoDS_Shape whole =
      BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, kLow), gp_Dir(0.0, 0.0, 1.0)), bar.wide, bar.narrow, kLength)
          .Shape();
  const gp_Dir along(0.0, 1.0, 0.0);
  const gp_Dir across = bar.slant().Crossed(along);
  const gp_Pnt corner = gp_Pnt(0.0, 0.0, kTop).Translated((gp_Vec(along) + gp_Vec(across)) * -200.0);
  return BRepAlgoAPI_Cut(whole,
                         BRepPrimAPI_MakeBox(gp_Ax2(corner, bar.slant(), along), 400.0, 400.0, 200.0).Shape())
      .Shape();
}

// The middle of the contacts at the end of the last piece walked.
gp_Pnt last_piece_end(const BRepFilletAPI_MakeFillet& maker) {
  const occ::handle<Geom_Surface> surface = maker.ComputedSurface(1, maker.NbComputedSurfaces(1));
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  surface->Bounds(u1, u2, v1, v2);
  return gp_Pnt((surface->Value(u1, v2).XYZ() + surface->Value(u2, v2).XYZ()) * 0.5);
}

// The slanted end's rim rounded: it stops part of the way, and the stop is
// told. `walked`: a piece was walked first, and the stop is its end.
void stops(const Bar& bar, double radius, bool walked) {
  const TopoDS_Shape body = body_of(bar);
  const std::vector<TopoDS_Edge> rim = port::edges_where(body, [&](const gp_Pnt& middle) {
    return std::abs(bar.above_slant(middle)) < 1e-4 && std::abs(bar.off_side(middle)) < 1e-4;
  });
  CHECK(rim.size() == 1);
  if (rim.size() != 1) {
    return;
  }
  BRepFilletAPI_MakeFillet maker(body);
  maker.Add(radius, rim.front());
  CHECK(port::built(maker, "fillet").IsNull());
  // (Between the two faces, or rolling on the rim past its contact's end.)
  CHECK(maker.Failure() == ChFi3d_Builder::Failure_Walk || maker.Failure() == ChFi3d_Builder::Failure_WalkOnEdge);
  CHECK(maker.FailedContour() == 1);
  gp_Pnt stop;
  const bool told = maker.WalkStop(stop);
  CHECK(told);
  if (!told) {
    return;
  }
  const double off_rim = BRepExtrema_DistShapeShape(BRepBuilderAPI_MakeVertex(stop).Vertex(), rim.front()).Value();
  const int pieces = maker.NbComputedSurfaces(1);
  std::printf("%g to %g, radius %g: stops at %.6f %.6f %.6f, %.4f from the rim, %d pieces walked\n", bar.wide,
              bar.narrow, radius, stop.X(), stop.Y(), stop.Z(), off_rim, pieces);
  CHECK(bar.above_slant(stop) < 0.0 && bar.off_side(stop) < 0.0 && stop.Z() > kLow);
  CHECK(off_rim < radius);
  CHECK((pieces > 0) == walked);
  if (walked && pieces > 0) {
    const double off_end = stop.Distance(last_piece_end(maker));
    std::printf("  %.2e from the end of the last piece\n", off_end);
    CHECK(off_end < 1e-3);
  }
}

void test_the_stop_is_the_end_of_the_piece_walked() {
  const Bar bar{24.0, 6.0, -45.0};
  stops(bar, 16.5, true);
  stops(bar, 17.0, true);
}

void test_the_stop_is_the_start_where_no_piece_was_walked() {
  stops(Bar{23.0, 2.0, -60.0}, 18.0, false);
}

// The round bar of radius kRound about z, cut off at 45 degrees by the plane
// z = kTop - x.
constexpr double kRound = 10.0;

// Square to the rim at the angle `turn` from its tip at +x: the place of the
// bar's side farthest from the rim, below the slanted plane.
struct Across {
  gp_Pnt rim;
  gp_Vec inward; // along the slanted face, square to the rim, one long
  gp_Pnt farthest;
  double reach = 0.0;
};

Across across(double turn) {
  Across found;
  const double x = kRound * std::cos(turn);
  const double y = kRound * std::sin(turn);
  found.rim = gp_Pnt(x, y, kTop - x);
  const gp_Vec along = gp_Vec(-y, x, y).Normalized();
  found.inward = gp_Vec(gp_Dir(1.0, 0.0, 1.0)).Crossed(along);
  if (found.inward.Dot(gp_Vec(found.rim, gp_Pnt(0.0, 0.0, kTop))) < 0.0) {
    found.inward.Reverse();
  }
  constexpr int kPlaces = 20000;
  for (int i = 0; i < kPlaces; ++i) {
    const double at = 2.0 * kPi * i / kPlaces;
    const double px = kRound * std::cos(at);
    const double py = kRound * std::sin(at);
    const gp_Pnt place(px, py, found.rim.Z() - ((px - x) * along.X() + (py - y) * along.Y()) / along.Z());
    const double reach = place.Distance(found.rim);
    if (place.X() + place.Z() <= kTop + 1e-9 && reach > found.reach) {
      found.reach = reach;
      found.farthest = place;
    }
  }
  return found;
}

// The middle of a bevel's contacts, `on_slant` and `on_side` from the rim,
// where the side reaches no farther than `on_side`: between the tip at `tip`
// (0 or pi) and the rim's middle.
gp_Pnt where_the_side_ends(double tip, double on_slant, double on_side) {
  double fits = tip;
  double fails = 0.5 * kPi;
  for (int i = 0; i < 30; ++i) {
    const double turn = 0.5 * (fits + fails);
    (across(turn).reach >= on_side ? fits : fails) = turn;
  }
  const Across last = across(fits);
  return gp_Pnt((last.rim.Translated(last.inward * on_slant).XYZ() + last.farthest.XYZ()) * 0.5);
}

void test_a_chamfer_tells_where_it_stops() {
  constexpr double kOnSlant = 1.0;
  constexpr double kOnSide = 21.0;
  const TopoDS_Shape whole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -100.0), gp_Dir(0.0, 0.0, 1.0)), kRound, 200.0).Shape();
  const gp_Dir up(1.0, 0.0, 1.0);
  const gp_Dir along(0.0, 1.0, 0.0);
  const gp_Pnt corner =
      gp_Pnt(0.0, 0.0, kTop).Translated((gp_Vec(along) + gp_Vec(up.Crossed(along))) * -200.0);
  const TopoDS_Shape body =
      BRepAlgoAPI_Cut(whole, BRepPrimAPI_MakeBox(gp_Ax2(corner, up, along), 400.0, 400.0, 200.0).Shape()).Shape();
  const std::vector<TopoDS_Edge> rim = port::edges_where(body, [](const gp_Pnt& middle) {
    return std::abs(middle.X() + middle.Z() - kTop) < 1e-4 &&
           std::abs(std::hypot(middle.X(), middle.Y()) - kRound) < 1e-4;
  });
  TopoDS_Face slant;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Plane && surface.Plane().Axis().IsParallel(gp_Ax1(gp_Pnt(), up), 1e-6)) {
      slant = TopoDS::Face(f.Current());
    }
  }
  CHECK(rim.size() == 1 && !slant.IsNull());
  if (rim.size() != 1 || slant.IsNull()) {
    return;
  }
  BRepFilletAPI_MakeChamfer maker(body);
  maker.Add(kOnSlant, kOnSide, rim.front(), slant);
  const bool built = !port::built(maker, "chamfer").IsNull();
  gp_Pnt stop;
  const bool told = maker.WalkStop(stop);
  std::printf("chamfer %g and %g: %s, failure %d of contour %d, %s\n", kOnSlant, kOnSide, built ? "built" : "not built",
              static_cast<int>(maker.Failure()), maker.FailedContour(), told ? "a stop told" : "no stop told");
  CHECK(!built);
  CHECK(maker.Failure() == ChFi3d_Builder::Failure_Walk);
  CHECK(maker.FailedContour() == 1);
  CHECK(told);
  if (!told) {
    return;
  }
  // (The bar is the same on both sides of y = 0.)
  const gp_Pnt on_one_side(stop.X(), std::abs(stop.Y()), stop.Z());
  double off = 1e9;
  for (const double tip : {0.0, kPi}) {
    gp_Pnt end = where_the_side_ends(tip, kOnSlant, kOnSide);
    end.SetY(std::abs(end.Y()));
    off = std::min(off, on_one_side.Distance(end));
  }
  std::printf("  stops at %.6f %.6f %.6f, %.4f from where the side ends\n", stop.X(), stop.Y(), stop.Z(), off);
  CHECK(off < 0.5);
}

MITCAD_PORT_TEST("7055", test_a_chamfer_tells_where_it_stops);
MITCAD_PORT_TEST("7055", test_the_stop_is_the_end_of_the_piece_walked);
MITCAD_PORT_TEST("7055", test_the_stop_is_the_start_where_no_piece_was_walked);

} // namespace
