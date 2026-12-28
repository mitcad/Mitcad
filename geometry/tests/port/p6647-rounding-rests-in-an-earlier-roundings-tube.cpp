// SPDX-License-Identifier: MIT
// Port patch 6647 (mitcad#6647): a rounding whose ball comes to rest in the
// tube of an earlier rounding ends at its end section, which lies on that
// tube.
//
// The outside of a tube (radius 15.5) goes on tangentially into the hollow
// foot of a flange beside it (radius 8, the axes 23.5 apart). The foot's rim
// was rounded with 1 before: a torus of 9 and 1 about the foot's axis. The
// tube's rim is then rounded with 1 up to there. Its ball runs on a circle
// of 14.5 and 14.5 + 9 = 23.5: at the end it stands in the earlier torus,
// the two surfaces tangent along the whole end section, one contact at the
// vertex where the tube, the foot and the torus meet, the other on the
// torus's edge with the flat face, which its line touches without crossing.
// Whether the walk finds that contact on the edge or just short of it is a
// matter of the last digits and of the way it runs. On it, the walk went on
// into the torus, the ball turning about the vertex, and the corner looked
// for the curve where the torus cuts the rounding, which it does not. So the
// body is built with the outline's arcs running either way, turned about the
// tube's axis, and mirrored: without the patch the three of these twelve with the
// arcs running back, not mirrored, fail.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kTube   = 15.5;
constexpr double kFoot   = 8.0;
constexpr double kRadius = 1.0;
constexpr double kFootY  = 2.5;
constexpr double kHeight = 20.0;

// Where the foot's circle leaves the tube's, at `angle` to it (0: tangent).
struct Foot {
  double x;          // of the foot's axis
  double tube_end;   // the tube's angle there, about its axis
  double foot_start; // the foot's angle there, about its own
};

Foot foot_at(double angle) {
  const double apart = std::sqrt(kTube * kTube + kFoot * kFoot + 2.0 * kTube * kFoot * std::cos(angle));
  const double x     = std::sqrt(apart * apart - kFootY * kFootY);
  const double mid   = std::atan2(kFootY, x);
  return {x, mid + std::asin(kFoot * std::sin(angle) / apart), kPi + mid - std::asin(kTube * std::sin(angle) / apart)};
}

// An arc between two angles; `back`: its circle running the other way.
TopoDS_Edge arc(const gp_Pnt& centre, double radius, double from, double to, bool back) {
  const gp_Circ circle(gp_Ax2(centre, gp_Dir(0.0, 0.0, back ? -1.0 : 1.0), gp_Dir(1.0, 0.0, 0.0)), radius);
  return back ? BRepBuilderAPI_MakeEdge(circle, -to, -from).Edge() : BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
}

TopoDS_Edge line(const gp_Pnt& from, const gp_Pnt& to) {
  return BRepBuilderAPI_MakeEdge(from, to).Edge();
}

// The tube's quarter with the flange, before any rounding.
TopoDS_Shape plain(bool back, double angle) {
  const Foot              at = foot_at(angle);
  const double            cx = at.x;
  const gp_Pnt            foot(cx, kFootY, 0.0);
  const double            low = kFootY - kFoot;
  const double            wide = cx + 0.4 * kFoot;
  BRepBuilderAPI_MakeWire outline;
  outline.Add(arc(gp_Pnt(0.0, 0.0, 0.0), kTube, at.tube_end, 0.5 * kPi, back));
  outline.Add(arc(foot, kFoot, at.foot_start, 1.5 * kPi, back));
  outline.Add(line(gp_Pnt(cx, low, 0.0), gp_Pnt(wide, low, 0.0)));
  outline.Add(line(gp_Pnt(wide, low, 0.0), gp_Pnt(wide, low - 5.0, 0.0)));
  outline.Add(line(gp_Pnt(wide, low - 5.0, 0.0), gp_Pnt(0.0, low - 5.0, 0.0)));
  outline.Add(line(gp_Pnt(0.0, low - 5.0, 0.0), gp_Pnt(0.0, kTube, 0.0)));
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(0.0, 0.0, kHeight)).Shape();
}

// The foot's rim rounded: the corner outside the torus taken off, from the
// foot's end into the tube, past where the torus leaves the tube's side.
TopoDS_Shape foot_rounded(const TopoDS_Shape& body, double angle) {
  const double cx = foot_at(angle).x;
  const auto   at = [&](double r, double z) { return gp_Pnt(cx - r, kFootY, z); };
  // (The ball's circle in the plane of the profile, from the point nearest
  // the foot's axis to the lowest one.)
  const gp_Circ ball(gp_Ax2(at(kFoot + kRadius, kRadius), gp_Dir(0.0, 1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), kRadius);
  BRepBuilderAPI_MakeWire profile;
  profile.Add(BRepBuilderAPI_MakeEdge(ball, 0.0, 0.5 * kPi).Edge());
  profile.Add(line(at(kFoot + kRadius, 0.0), at(kFoot + kRadius, -0.5)));
  profile.Add(line(at(kFoot + kRadius, -0.5), at(kFoot - 0.5, -0.5)));
  profile.Add(line(at(kFoot - 0.5, -0.5), at(kFoot - 0.5, kRadius)));
  profile.Add(line(at(kFoot - 0.5, kRadius), at(kFoot, kRadius)));
  const TopoDS_Shape face = BRepBuilderAPI_MakeFace(profile.Wire()).Face();
  const gp_Ax1       axis(gp_Pnt(cx, kFootY, 0.0), gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Shape along = BRepPrimAPI_MakeRevol(face, axis, 0.5 * kPi).Shape();
  const TopoDS_Shape past  = BRepPrimAPI_MakeRevol(face, axis, -40.0 * kPi / 180.0).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(body, along).Shape(), past).Shape());
  unify.Build();
  return unify.Shape();
}

void check_end(bool back, double turn, bool upside_down, double angle = 0.0) {
  char what[128];
  std::snprintf(what, sizeof(what), "the arcs %s, turned %.1f%s, the foot at %g rad", back ? "back" : "forwards", turn,
                upside_down ? ", mirrored" : "", angle);
  const TopoDS_Shape outline = plain(back, angle);
  TopoDS_Shape       body    = foot_rounded(outline, angle);
  if (upside_down) {
    gp_Trsf mirror;
    mirror.SetMirror(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)));
    body = BRepBuilderAPI_Transform(body, mirror, true).Shape();
  }
  if (turn != 0.0) {
    gp_Trsf about;
    about.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), turn);
    body = BRepBuilderAPI_Transform(body, about, true).Shape();
  }
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> rim = port::edges_where(body, [turn](const gp_Pnt& mid) {
    const double y = mid.Y() * std::cos(turn) - mid.X() * std::sin(turn);
    return std::abs(mid.Z()) < 1e-6 && std::abs(std::hypot(mid.X(), mid.Y()) - kTube) < 1e-5 && y > 6.0;
  });
  CHECK(rim.size() == 1);
  if (rim.size() != 1) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, rim, kRadius);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
  // The section taken off a rim, (1 - pi/4) r^2, turned about the axis: the
  // tube's from the end section to the quarter's wall, the foot's from there
  // to the foot's end. What the foot's torus had taken on the tube's side of
  // the end section lies wholly within what the tube's rounding takes.
  const double turned  = 0.5 * kPi - foot_at(angle).tube_end;
  const double section = 1.0 - 0.25 * kPi;
  const double taken   = turned * ((kTube - kRadius) * section + 1.0 / 6.0)
                       + (1.5 * kPi - foot_at(angle).foot_start) * ((kFoot + kRadius) * section - 1.0 / 6.0);
  const double got     = port::volume_of(outline) - port::volume_of(result);
  std::printf("%s: %d faces (the body before %d), %.7f mm3 taken of both rims, worked out %.7f\n", what,
              port::count_of(result, TopAbs_FACE), port::count_of(body, TopAbs_FACE), got, taken);
  // (An angle at the foot changes a little more, 0.05 r^3 of it.)
  CHECK_NEAR_TOL(got, taken, 1e-5 + 0.05 * std::abs(angle));
  // The rounding is one face, or two pieces of one torus: along the rim, and
  // on along the edge the foot's rounding left on the tube.
  const int more = port::count_of(result, TopAbs_FACE) - port::count_of(body, TopAbs_FACE);
  CHECK(more == 1 || more == 2);
}

void test_a_rounding_rests_in_an_earlier_roundings_tube() {
  for (const bool back : {false, true}) {
    for (const double turn : {0.0, 0.3, 1.0}) {
      for (const bool upside_down : {false, true}) {
        check_end(back, turn, upside_down);
      }
    }
  }
}

// The foot leaves the tube at a small angle, to either side: the ball turns by
// it about the vertex before it rests, its other contact, sqrt(2) r away, moving
// by `moved` in all. Up to twice the walk's tolerance, 2e-4, the walk ends there
// (mitcad#7181): inside (0.9e-4, to one side not built or not valid without that
// rule, and 1.9e-4) and outside, where port patch 7273 ends it (2.1e-4, or
// 2.4e-4 with the arcs forwards; p7273-rounding-ends-beside-a-face-a-hair-off-
// tangent.cpp has the bodies between the two).
void test_a_rounding_nearly_rests_in_an_earlier_roundings_tube() {
  const double width = std::sqrt(2.0) * kRadius;
  for (const bool back : {false, true}) {
    for (const double moved : {0.9e-4, 1.9e-4, back ? 2.1e-4 : 2.4e-4}) {
      for (const double to : {-1.0, 1.0}) {
        check_end(back, 0.0, false, to * moved / width);
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("6647", test_a_rounding_rests_in_an_earlier_roundings_tube);
MITCAD_PORT_TEST("6647", test_a_rounding_nearly_rests_in_an_earlier_roundings_tube);
