// SPDX-License-Identifier: MIT
// Port patch 7717: a rounding that ends at a corner where the face beside it
// meets itself (mitcad#7717).
//
// A boss of radius 10, 20 high, and a web 12 high from it to x = 40 (y from -9
// to 9), joined, then a channel 10 wide and 9 deep cut along the web, open at
// x = 40 and bounded by the boss at its other end; faces and edges merged after
// each boolean, the cutting body's too. The channel's end is one face with the
// boss's side. With the boss's seam at 0 that face runs on past a full turn
// (0 to 6.807 rad), and it meets itself in the arc at z = 12 from the seam to
// the channel's corner (8.66, 5, 12); so too with a conical boss (radius 12 at
// the foot, 8 at the top), its seam at 0 and at 10. With the round boss's seam
// at 30 the seam itself ends at that corner.
//
// The channel's rim at y = 5 and the upright edge at its end, each alone and the
// two together, rounded with 1.5. Without the patch the two together give no body
// on the round boss with the seam at 0, and on the conical one a body that is not
// valid, or named the other way round one of a wrong volume. The solid is the
// same wherever the seam lies, so the wanted volumes are those of the seam at 90.
//
// And the two arcs in which the round boss stands on the web's top, beside the
// channel, each alone: the rounding is computed, a torus, not walked. The face of
// a full turn and more has their contact at two places, and the arcs' curves do
// not start at 0: compared with the edge by the edge's own parameter, a contact
// was put a turn off, and that rounding was walked. The volume does not show it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi      = 3.14159265358979323846;
constexpr double kTop     = 12.0; // the web's top
constexpr double kChannel = 5.0;  // half the channel's width
constexpr double kRadius  = 1.5;

struct Volumes {
  double rim;     // the rim alone rounded
  double upright; // the upright edge at its end alone
  double both;
  double arc; // one of the arcs in which the boss stands on the web, 0 for none
};

TopoDS_Shape merged(BRepAlgoAPI_BooleanOperation& operation) {
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  operation.SimplifyResult(true, true);
  return operation.Shape();
}

// The boss about the z axis, its seam at `degrees`: a cylinder of radius 10,
// or a cone of radius 12 at its foot and 8 at its top.
TopoDS_Shape boss(bool conical, double degrees) {
  const double turn = degrees * kPi / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0));
  if (conical) {
    return BRepPrimAPI_MakeCone(axes, 12.0, 8.0, 20.0).Shape();
  }
  return BRepPrimAPI_MakeCylinder(axes, 10.0, 20.0).Shape();
}

TopoDS_Shape boss_with_channelled_web(bool conical, double degrees) {
  const TopoDS_Shape box =
    BRepPrimAPI_MakeBox(gp_Pnt(5, -kChannel, 3), gp_Pnt(50, kChannel, kTop)).Shape();
  BRepAlgoAPI_Cut    end(box, boss(conical, 0.0));
  const TopoDS_Shape channel = merged(end);
  const TopoDS_Shape web     = BRepPrimAPI_MakeBox(gp_Pnt(0, -9, 0), gp_Pnt(40, 9, kTop)).Shape();
  BRepAlgoAPI_Fuse   join(web, boss(conical, degrees));
  const TopoDS_Shape whole = merged(join);
  if (channel.IsNull() || whole.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(whole, channel);
  return merged(cut);
}

int torus_faces(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    n += BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == GeomAbs_Torus ? 1 : 0;
  }
  return n;
}

void check_rounded(const char* what, const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges,
                   double wanted, int tori = 0) {
  const TopoDS_Shape result = port::rounded(body, edges, kRadius);
  const double       volume = result.IsNull() ? 0.0 : port::volume_of(result);
  std::printf("%s: volume %.6f, wanted %.4f\n", what, volume, wanted);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(std::abs(volume - wanted) <= 1e-3);
  if (tori > 0) {
    CHECK(torus_faces(result) == tori);
  }
}

void check_body(bool conical, double degrees, const Volumes& wanted) {
  std::printf("%s boss, its seam at %.0f degrees\n", conical ? "conical" : "round", degrees);
  const TopoDS_Shape body = boss_with_channelled_web(conical, degrees);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 11);
  const double before = port::volume_of(body);
  const auto   rim    = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && std::abs(p.Z() - kTop) < 1e-6 && p.X() > 15.0;
  });
  const auto   upright = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && p.X() < 15.0 && p.Z() > 4.0 && p.Z() < kTop - 1.0;
  });
  CHECK(rim.size() == 1);
  CHECK(upright.size() == 1);
  if (rim.size() != 1 || upright.size() != 1) {
    return;
  }
  check_rounded("the rim", body, rim, wanted.rim);
  check_rounded("the upright edge", body, upright, wanted.upright);
  check_rounded("the rim, then the upright edge", body, {rim[0], upright[0]}, wanted.both);
  check_rounded("the upright edge, then the rim", body, {upright[0], rim[0]}, wanted.both);
  if (wanted.arc > 0.0) {
    for (const double side : {1.0, -1.0}) {
      const auto arc = port::edges_where(body, [side](const gp_Pnt& p) {
        return std::abs(p.Z() - kTop) < 1e-6 && p.X() > 0.0 && p.X() < 9.0 && side * p.Y() > 5.5
               && side * p.Y() < 8.9;
      });
      CHECK(arc.size() == 1);
      if (arc.size() == 1) {
        check_rounded(side > 0.0 ? "the arc at y > 0" : "the arc at y < 0", body, arc, wanted.arc, 1);
      }
    }
  }
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

void test_rounding_ending_where_a_face_meets_itself() {
  check_body(false, 0.0, {10354.4177, 10379.7223, 10363.7007, 10372.4144});
  // (The seam at 30 ends where the arc at y > 0 starts: port test 7925 rounds the arcs there.)
  check_body(false, 30.0, {10354.4177, 10379.7223, 10363.7007, 0.0});
  for (const double degrees : {0.0, 10.0}) {
    // (Not the arcs: port test 7925 rounds them on the conical boss.)
    check_body(true, degrees, {10278.9503, 10304.1677, 10287.7974, 0.0});
  }
}

} // namespace

MITCAD_PORT_TEST("7717", test_rounding_ending_where_a_face_meets_itself);
