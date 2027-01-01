// SPDX-License-Identifier: MIT
#pragma once

// Helices built directly as B-reps (mitcad#235): a profile loop moved by a
// screw motion, each of its edges sweeping one face over all the turns, as
// the bodies stored in files keep threads. A thread whose profile has a side
// on a cylinder as long as the pitch has turns that meet in one edge there;
// its solid then also holds a core beyond that side, so that the turns join
// along a face instead of touching along an edge. Internal to the geometry
// library.

#include <optional>
#include <string>
#include <vector>

#include <Geom_Surface.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>

#include "mitcad/geometry/shape.hpp"
#include "spine.hpp"

namespace mitcad::geometry::detail {

// A side of the profile along the axis, as long as the pitch, whose turns
// meet: `away` lies in the profile's plane, across the side, away from the
// profile; the core reaches `depth` beyond the side that way (and twice as
// far at the side's middle).
struct MeetingSide {
  TopoDS_Edge edge;
  gp_Dir away;
  double depth = 0.0;
};

// The rise of a helix with flat ends (HelixSweepSpec and CoilSpec,
// mitcad#235, mitcad#3361) at each angle of its turn: none over a flat part,
// over a transition its slope changing linearly between zero and that of the
// full pitch (a parabola), and in proportion to the turn in the middle.
struct RiseLaw {
  double per_radian = 0.0; // the rise per radian at the full pitch
  double start_flat = 0.0;
  double start_transition = 0.0;
  double middle = 0.0;
  double end_transition = 0.0;
  double end_flat = 0.0;

  double total() const { return start_flat + start_transition + middle + end_transition + end_flat; }

  // The angles where the pieces meet, from the start (inside the turn).
  std::vector<double> breaks() const {
    std::vector<double> out;
    double at = 0.0;
    for (const double piece : {start_flat, start_transition, middle, end_transition}) {
      at += piece;
      if (piece > 0.0 && at > 0.0 && at < total()) {
        out.push_back(at);
      }
    }
    return out;
  }

  // The rise at `phi` radians from the start and its first and second
  // derivatives by the angle.
  void at(double phi, double& z, double& dz, double& d2z) const {
    const double k = per_radian;
    double t = phi - start_flat;
    z = dz = d2z = 0.0;
    if (t <= 0.0) {
      return;
    }
    if (t <= start_transition) {
      z = k * t * t / (2.0 * start_transition);
      dz = k * t / start_transition;
      d2z = k / start_transition;
      return;
    }
    double base = k * start_transition / 2.0;
    t -= start_transition;
    if (t <= middle) {
      z = base + k * t;
      dz = k;
      return;
    }
    base += k * middle;
    t -= middle;
    if (t <= end_transition) {
      z = base + k * (t - t * t / (2.0 * end_transition));
      dz = k * (1.0 - t / end_transition);
      d2z = -k / end_transition;
      return;
    }
    z = base + k * end_transition / 2.0;
  }
};

// The loop moved by the screw motion about `axis` that turns once (against
// the clock about the axis' direction, or with it when `left_handed`) while
// it rises `pitch` along it, for `revolutions` turns from where it lies. Its
// edges sweep one face each, with every name the loop gives the edge (two
// touching profiles' curves on one line are one edge); the caps are
// named `first` and `last`. With `meeting` the side's turns meet: the side
// is replaced by the core beyond it (faces named as the side), and the
// faces either side of it meet in one edge between the turns. The faces are
// split every `piece_turns` turns (0: not split) into pieces that share
// their surface. Throws when the solid cannot be built: a profile edge
// without a B-spline form, edges that do not join, or a result that is not
// one valid solid. The helices are cubic, or of `helix_degree` (7: far
// fewer spans, for a tool that booleans cut with, mitcad#4160), within the
// same distance of the screw motion.
//
// With `law` the rise follows it and not the pitch (flat ends, mitcad#7961):
// the turn is the law's whole one, `pitch` and `revolutions` are not used,
// and the helices are of degree 7 with knots where the law's pieces meet, at
// which they are C1 as the motion is; the cylinders and the curves on them
// are exact there too. The law's slope must not jump (a flat part has its
// transition), and `meeting` is not for it.
ShapePtr screwed_brep(const NamedWire& loop, const gp_Ax1& axis, double pitch, double revolutions,
                      bool left_handed, const NameList& first, const NameList& last,
                      const std::optional<MeetingSide>& meeting, double piece_turns, int helix_degree = 3,
                      const std::optional<RiseLaw>& law = std::nullopt);

// The surfaces screwed_brep sweeps (a loop without a side whose turns
// meet), each edge's over all the turns, without building the solid: a
// cylinder for an edge along the axis, a B-spline for the others, its
// helices of degree 7 within `exact` of the screw motion (far fewer spans
// than the solid's cubic ones, for booleans on faces on them).
std::vector<occ::handle<Geom_Surface>> screwed_surfaces(const NamedWire& loop, const gp_Ax1& axis, double pitch,
                                                        double revolutions, bool left_handed, double exact);

// Whether the surface is a B-spline that screwed_brep sweeps with cubic
// helices, moved or not: its second parameter is the angle of the screw
// motion, from two turns before the loop (no other surface starts there).
bool is_screwed(const occ::handle<Geom_Surface>& surface);

} // namespace mitcad::geometry::detail
