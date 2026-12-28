// SPDX-License-Identifier: MIT
#pragma once

// The body of port tests 7273 and 7353: the outside of a tube goes on into the
// hollow foot of a flange beside it, at a small angle to either side, the
// foot's rim was rounded before, and the tube's rim is rounded with the same
// radius up to there. The angle is given by how far the ball's other contact,
// sqrt(2) r from the vertex, moves as the ball turns by it about the vertex
// (`moved`, in mm): the walk's tolerance is 1e-4.

#include <algorithm>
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

namespace port {
namespace foot {

inline constexpr double kPi = 3.14159265358979323846;

struct Size {
  double tube;   // the tube's radius
  double foot;   // the foot's
  double radius; // both roundings'
};

inline constexpr Size kTenth{15.5, 8.0, 0.1};
inline constexpr Size kHalf{15.5, 8.0, 0.5};
inline constexpr Size kEight{20.0, 10.0, 0.8};
inline constexpr Size kOne{15.5, 8.0, 1.0};
inline constexpr Size kTwo{31.0, 16.0, 2.0};
inline constexpr Size kTen{155.0, 80.0, 10.0};

enum class Arcs { Forwards, Back };
enum class Cut { TwoPieces, OneTurn };

// Where the foot's circle leaves the tube's, at `angle` to it.
struct Foot {
  double x;          // of the foot's axis
  double y;          // of the foot's axis
  double angle;      // to the tube
  double tube_end;   // the tube's angle there, about its axis
  double foot_start; // the foot's angle there, about its own
};

inline Foot foot_at(const Size& size, double moved) {
  const double angle = moved / (std::sqrt(2.0) * size.radius);
  const double y     = 2.5 * size.tube / 15.5;
  const double apart = std::sqrt(size.tube * size.tube + size.foot * size.foot
                                 + 2.0 * size.tube * size.foot * std::cos(angle));
  const double x     = std::sqrt(apart * apart - y * y);
  const double mid   = std::atan2(y, x);
  return {x, y, angle, mid + std::asin(size.foot * std::sin(angle) / apart),
          kPi + mid - std::asin(size.tube * std::sin(angle) / apart)};
}

// An arc between two angles; `back`: its circle running the other way.
inline TopoDS_Edge arc(const gp_Pnt& centre, double radius, double from, double to, bool back) {
  const gp_Circ circle(gp_Ax2(centre, gp_Dir(0.0, 0.0, back ? -1.0 : 1.0), gp_Dir(1.0, 0.0, 0.0)), radius);
  return back ? BRepBuilderAPI_MakeEdge(circle, -to, -from).Edge() : BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
}

inline TopoDS_Edge line(const gp_Pnt& from, const gp_Pnt& to) {
  return BRepBuilderAPI_MakeEdge(from, to).Edge();
}

// The tube's quarter with the flange, before any rounding.
inline TopoDS_Shape plain(const Size& size, const Foot& at, bool back) {
  const double            unit = std::max(size.radius, 1.0);
  const double            low  = at.y - size.foot;
  const double            wide = at.x + 0.4 * size.foot;
  BRepBuilderAPI_MakeWire outline;
  outline.Add(arc(gp_Pnt(0.0, 0.0, 0.0), size.tube, at.tube_end, 0.5 * kPi, back));
  outline.Add(arc(gp_Pnt(at.x, at.y, 0.0), size.foot, at.foot_start, 1.5 * kPi, back));
  outline.Add(line(gp_Pnt(at.x, low, 0.0), gp_Pnt(wide, low, 0.0)));
  outline.Add(line(gp_Pnt(wide, low, 0.0), gp_Pnt(wide, low - 5.0 * unit, 0.0)));
  outline.Add(line(gp_Pnt(wide, low - 5.0 * unit, 0.0), gp_Pnt(0.0, low - 5.0 * unit, 0.0)));
  outline.Add(line(gp_Pnt(0.0, low - 5.0 * unit, 0.0), gp_Pnt(0.0, size.tube, 0.0)));
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(0.0, 0.0, 20.0 * unit)).Shape();
}

// The foot's rim rounded: the corner outside the torus taken off, from the
// foot's end into the tube, past where the torus leaves the tube's side.
inline TopoDS_Shape foot_rounded(const TopoDS_Shape& body, const Size& size, const Foot& foot, Cut cut) {
  const double r  = size.radius;
  const auto   at = [&](double out, double z) { return gp_Pnt(foot.x - out, foot.y, z); };
  const gp_Circ ball(gp_Ax2(at(size.foot + r, r), gp_Dir(0.0, 1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), r);
  BRepBuilderAPI_MakeWire profile;
  profile.Add(BRepBuilderAPI_MakeEdge(ball, 0.0, 0.5 * kPi).Edge());
  profile.Add(line(at(size.foot + r, 0.0), at(size.foot + r, -0.5 * r)));
  profile.Add(line(at(size.foot + r, -0.5 * r), at(size.foot - 0.5 * r, -0.5 * r)));
  profile.Add(line(at(size.foot - 0.5 * r, -0.5 * r), at(size.foot - 0.5 * r, r)));
  profile.Add(line(at(size.foot - 0.5 * r, r), at(size.foot, r)));
  const TopoDS_Shape face = BRepBuilderAPI_MakeFace(profile.Wire()).Face();
  const gp_Ax1       axis(gp_Pnt(foot.x, foot.y, 0.0), gp_Dir(0.0, 0.0, 1.0));
  const double       past = 40.0 * kPi / 180.0;
  TopoDS_Shape       left;
  if (cut == Cut::TwoPieces) {
    const TopoDS_Shape along = BRepPrimAPI_MakeRevol(face, axis, 0.5 * kPi).Shape();
    const TopoDS_Shape on    = BRepPrimAPI_MakeRevol(face, axis, -past).Shape();
    left                     = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(body, along).Shape(), on).Shape();
  } else {
    gp_Trsf back_by;
    back_by.SetRotation(axis, -past);
    const TopoDS_Shape start = BRepBuilderAPI_Transform(face, back_by, true).Shape();
    left = BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeRevol(start, axis, 0.5 * kPi + past).Shape()).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(left);
  unify.Build();
  return unify.Shape();
}

// The tube's rim beside the foot rounded, the body made of `outline`, a pocket
// of that shape in a block or the body itself: valid, one solid, and what both
// roundings took (or filled) in r^3; -1 where one of these fails. `widest` is the
// result's largest tolerance.
inline double taken_by_both(const TopoDS_Shape& body, const TopoDS_Shape& outline, const Size& size, int& new_faces,
                            double& widest) {
  const double r = size.radius;
  CHECK(port::valid(body));
  const double                   tube = size.tube;
  const std::vector<TopoDS_Edge> rim  = port::edges_where(body, [tube](const gp_Pnt& mid) {
    return std::abs(mid.Z()) < 1e-6 && std::abs(std::hypot(mid.X(), mid.Y()) - tube) < 1e-5 && mid.Y() > 0.4 * tube;
  });
  CHECK(rim.size() == 1);
  if (rim.size() != 1) {
    return -1.0;
  }
  const TopoDS_Shape result = port::rounded(body, rim, r);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return -1.0;
  }
  CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
  new_faces = port::count_of(result, TopAbs_FACE) - port::count_of(body, TopAbs_FACE);
  widest    = port::max_tolerance(result);
  return std::abs(port::volume_of(outline) - port::volume_of(result)) / (r * r * r);
}

inline void print_case(const Size& size, Arcs arcs, Cut cut, double moved) {
  std::printf("rounded with %g, the arcs %s, the foot cut in %s, moved %.3g\n", size.radius,
              arcs == Arcs::Back ? "back" : "forwards", cut == Cut::OneTurn ? "one turn" : "two pieces", moved);
}

inline void check_end(const Size& size, Arcs arcs, Cut cut, double moved) {
  print_case(size, arcs, cut, moved);
  const double       r         = size.radius;
  const Foot         foot      = foot_at(size, moved);
  const TopoDS_Shape outline   = plain(size, foot, arcs == Arcs::Back);
  int                new_faces = 0;
  double             widest    = 0.0;
  const double       got = taken_by_both(foot_rounded(outline, size, foot, cut), outline, size, new_faces, widest);
  if (got < 0.0) {
    return;
  }
  // The section taken off a rim, (1 - pi/4) r^2, turned about the axis: the
  // tube's from the end section to the quarter's wall, the foot's from there
  // to the foot's end (as in 6647's test). In r^3; an angle at the foot
  // changes a little more, 0.06 of it.
  const double turned  = 0.5 * kPi - foot.tube_end;
  const double section = 1.0 - 0.25 * kPi;
  const double taken   = turned * ((size.tube - r) * section + r / 6.0)
                       + (1.5 * kPi - foot.foot_start) * ((size.foot + r) * section - r / 6.0);
  std::printf("  %d faces more, off by %.2e r^3, tolerances up to %.1e\n", new_faces, got - taken / r, widest);
  CHECK_NEAR_TOL(got, taken / r, 1e-3 + 0.06 * std::abs(foot.angle));
}

} // namespace foot
} // namespace port
