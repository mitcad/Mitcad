// SPDX-License-Identifier: MIT
// Port patch 5467 (mitcad#5467, GitHub mitcad/Mitcad#1750): at a corner of
// a face, the images of its edges that come in several pieces are
// intersected piece by piece, nearest to the corner first, where the pieces
// at the ends of their chains do not meet there.
//
// A cup (a cylinder of radius 65.86 and height 109 with a round pocket of
// radius 34.61, 74 deep) with a notch through its side: the notch's
// profile, in the plane y = 0 and extruded 144.5 towards -y, has walls that
// are arcs of radius 306.5 and 451.6 and a bottom that is a round of
// radius 5.9 tangent to both, and is closed by a line above the cup (a
// reported design's body, built as MitCad's sketch and extrusions build
// it). Shelled 2 mm inside with sharp joins (Intersection), the top, the
// round, the pocket's floor or the bottom removed, or offset closed.
//
// The seam of the right wall's surface lies 1.7 degrees past the wall, and
// that of the round's 15.6 degrees past it: the walls' and the round's
// sections with the offset of the cup's cylinder are cut there into
// pieces, and the corners lie on a piece between the chain's ends or on the
// piece before the end. Without the patch the end pieces alone were
// intersected at the corners: no vertex there, the sections ran on to
// their curves' ends or were dropped whole, the offset faces were
// intersected again whole, and the sections found again on those kept gave
// thousands of 2D intersection points each: 13 to 20 s for each offset,
// ending in a wall closed over the opening (with the top removed, a solid
// of more than the cup's volume) or in several solids.
//
// Expected: each offset ends within 10 s (0.2 to 0.3 s in the OCCT lab) and
// is a valid wall of the volume integrated from the body's numbers. With
// patch 5467 alone the offsets ended in time but were not done; the wall
// itself is port patch 6287's (mitcad#6287).

#include <chrono>
#include <cmath>
#include <cstdio>
#include <string>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_Circle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kCupRadius    = 65.86334305523283;
constexpr double kCupHeight    = 109.0;
constexpr double kPocketRadius = 34.61287612194491;
constexpr double kPocketDepth  = 74.0;
constexpr double kNotchLength  = 144.5;
constexpr double kWall         = 2.0;
constexpr double kWithin       = 10.0; // s

// The walls' volumes, integrated from the numbers above and the notch's
// below without OCCT: the body less its cavity, 2 mm inside every kept face
// and up to the removed one's surface (the round's opening ends square to
// the wall along its two tangent lines).
constexpr double kTopWall    = 158057.637;
constexpr double kClosedWall = 173241.500;
constexpr double kFloorWall  = 164818.873;
constexpr double kRoundWall  = 172243.125;
constexpr double kBottomWall = 147615.362;

// The notch's profile in the plane y = 0 (x, z).
const gp_Pnt kRoundStart(-4.921413476986763, 0.0, 46.64788018289952);
const gp_Pnt kRoundEnd(6.532365839512395, 0.0, 46.4139975200059);
const gp_Pnt kRoundCentre(0.8355984005590006, 0.0, 48.00609416255254);
const gp_Pnt kRightEnd(17.703354401727125, 0.0, 119.68371073189039);
const gp_Pnt kRightCentre(-288.61378876894446, 0.0, 128.89958374906325);
const gp_Pnt kLeftEnd(-15.855313250416385, 0.0, 118.37717989710578);
const gp_Pnt kLeftCentre(434.6249648982553, 0.0, 150.3471687224282);

// The arc of the circle about `centre` through `from`, from `from` to `to`
// counterclockwise in the sketch (x along x, its y along z, its normal -y,
// as the sketch on the plane y = 0 has it).
TopoDS_Edge arc_of(const gp_Pnt& centre, const gp_Pnt& from, const gp_Pnt& to) {
  const gp_Circ circle(gp_Ax2(centre, gp_Dir(0, -1, 0), gp_Dir(1, 0, 0)), centre.Distance(from));
  const occ::handle<Geom_TrimmedCurve> arc = GC_MakeArcOfCircle(circle, from, to, true).Value();
  return BRepBuilderAPI_MakeEdge(arc).Edge();
}

// The prism of the disc of radius r about the z axis from z0, h high.
TopoDS_Shape disc_prism(double r, double z0, double h) {
  const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, z0), gp::DZ(), gp::DX()), r);
  const TopoDS_Wire              wire   = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(circle).Edge()).Wire();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire, true).Face(), gp_Vec(0, 0, h)).Shape();
}

TopoDS_Shape cut(const TopoDS_Shape& body, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Cut maker(body, tool);
  return maker.IsDone() ? maker.Shape() : TopoDS_Shape();
}

TopoDS_Shape notched_cup() {
  const TopoDS_Shape cup = cut(disc_prism(kCupRadius, 0.0, kCupHeight),
                               disc_prism(kPocketRadius, kCupHeight - kPocketDepth, kPocketDepth));
  if (cup.IsNull()) {
    return cup;
  }
  BRepBuilderAPI_MakeWire profile;
  profile.Add(arc_of(kRoundCentre, kRoundStart, kRoundEnd));
  profile.Add(arc_of(kRightCentre, kRoundEnd, kRightEnd));
  profile.Add(BRepBuilderAPI_MakeEdge(kRightEnd, kLeftEnd).Edge());
  profile.Add(arc_of(kLeftCentre, kLeftEnd, kRoundStart));
  if (!profile.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face notch = BRepBuilderAPI_MakeFace(profile.Wire(), true).Face();
  return cut(cup, BRepPrimAPI_MakePrism(notch, gp_Vec(0, -kNotchLength, 0)).Shape());
}

// The plane face of the body at height z.
TopoDS_Shape plane_at(const TopoDS_Shape& body, double z) {
  for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(faces.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - z) < 1e-6
        && surface.Plane().Axis().Direction().IsParallel(gp::DZ(), 1e-9)) {
      return faces.Current();
    }
  }
  return TopoDS_Shape();
}

// The cylinder face of the body of radius r.
TopoDS_Shape cylinder_of(const TopoDS_Shape& body, double r) {
  for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(faces.Current()));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - r) < 1e-6) {
      return faces.Current();
    }
  }
  return TopoDS_Shape();
}

// The shell 2 mm inside with sharp joins, `open` removed (none: the closed
// offset, the cavity), timed: ends within kWithin s, valid and of the volume
// `expected`.
void check_shell(const TopoDS_Shape& body, const TopoDS_Shape& open, const char* what, double expected) {
  const auto   start = std::chrono::steady_clock::now();
  TopoDS_Shape result;
  bool         done  = false;
  int          error = 0;
  try {
    OCC_CATCH_SIGNALS
    if (open.IsNull()) {
      BRepOffsetAPI_MakeOffsetShape maker;
      maker.PerformByJoin(body, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false);
      done  = maker.IsDone();
      error = static_cast<int>(maker.MakeOffset().Error());
      if (done) {
        result = maker.Shape();
      }
    } else {
      NCollection_List<TopoDS_Shape> closing;
      closing.Append(open);
      BRepOffsetAPI_MakeThickSolid maker;
      maker.MakeThickSolidByJoin(body, closing, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection,
                                 false);
      done  = maker.IsDone();
      error = static_cast<int>(maker.MakeOffset().Error());
      if (done) {
        result = maker.Shape();
      }
    }
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: raised '%s'\n", what, failure.what());
  }
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("%s: %s in %.2f s\n", what, done ? "done" : ("not done, error " + std::to_string(error)).c_str(),
              seconds);
  CHECK(mitcad::test_time::within(seconds, kWithin, std::string(what)));
  CHECK(done);
  if (!done) {
    return;
  }
  const double volume = port::volume_of(result);
  const double whole  = port::volume_of(body);
  std::printf("%s: volume %.0f of the cup's %.0f, valid %d\n", what, volume, whole, port::valid(result) ? 1 : 0);
  CHECK(port::valid(result));
  CHECK(std::abs(volume - expected) < 1e-6 * expected);
}

void test_notched_cup_sharp_shells_end_in_seconds() {
  const TopoDS_Shape body = notched_cup();
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  CHECK(port::count_of(body, TopAbs_FACE) == 8);
  const TopoDS_Shape cup_top      = plane_at(body, kCupHeight);
  const TopoDS_Shape pocket_floor = plane_at(body, kCupHeight - kPocketDepth);
  const TopoDS_Shape cup_bottom   = plane_at(body, 0.0);
  const TopoDS_Shape notch_round  = cylinder_of(body, kRoundCentre.Distance(kRoundStart));
  CHECK(!cup_top.IsNull());
  CHECK(!pocket_floor.IsNull());
  CHECK(!cup_bottom.IsNull());
  CHECK(!notch_round.IsNull());
  if (cup_top.IsNull() || pocket_floor.IsNull() || cup_bottom.IsNull() || notch_round.IsNull()) {
    return;
  }
  check_shell(body, cup_top, "the top removed", kTopWall);
  check_shell(body, notch_round, "the notch's round removed", kRoundWall);
  check_shell(body, pocket_floor, "the pocket's floor removed", kFloorWall);
  check_shell(body, cup_bottom, "the bottom removed", kBottomWall);
  // (the closed offset is the cavity)
  check_shell(body, TopoDS_Shape(), "closed", port::volume_of(body) - kClosedWall);
}

} // namespace

MITCAD_PORT_TEST("5467", test_notched_cup_sharp_shells_end_in_seconds);
