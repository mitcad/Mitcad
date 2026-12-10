// SPDX-License-Identifier: MIT
#pragma once

// The 3D mouse's orbit centre from the selection (mitcad#4007, GitHub
// mitcad/Mitcad#1359): with the 3D Mouse tab's Orbit center Selection,
// Object mode turns the model about the selected geometry instead of the
// middle of what is shown. MainWindow::spaceMouseSelectionCenter resolves
// each selected item's shape where the view shows it (an occurrence's
// geometry placed by the occurrence) into a pick here; this header's pure
// functions say which kinds take part and where the centre is, which the
// unit test space_mouse_orbit_center checks.

#include <cmath>
#include <optional>
#include <vector>

#include <gp_Pnt.hxx>

#include "../framework/Selection.hpp"

namespace mitcad {

// One selected item's place: a point (low and high the same point, used
// as it is), or the box of its shape from low to high.
struct SpaceMouseOrbitPick {
  bool point = false;
  gp_Pnt low;
  gp_Pnt high;
};

// Where Object mode turns about, and what it came from (for the log).
struct SpaceMouseSelectionCenter {
  gp_Pnt center;
  int picks = 0;      // the items that took part
  bool point = false; // one selected point, used as it is
};

// The kinds that give the orbit a centre: faces, edges, points (a body's
// vertex, a sketch point, a construction point), bodies, components and
// sketch curves. Planes and axes reach far beyond what they mark, and
// profiles, sketches, features, constraints and dimensions are not
// geometry one turns about.
inline bool spaceMouseOrbitPickable(SelectKind kind) {
  switch (kind) {
  case SelectKind::Face:
  case SelectKind::Edge:
  case SelectKind::Vertex:
  case SelectKind::Body:
  case SelectKind::Component:
  case SelectKind::SketchCurve:
  case SelectKind::SketchPoint:
  case SelectKind::Point:
    return true;
  default:
    return false;
  }
}

inline bool spaceMouseOrbitFinite(const gp_Pnt& at) {
  return std::isfinite(at.X()) && std::isfinite(at.Y()) && std::isfinite(at.Z());
}

// The centre of the picks: one point itself; otherwise the middle of the
// box around every pick (points as points). None without a usable pick:
// Object mode then turns about the middle of what is shown, as with
// Orbit center Model.
inline std::optional<SpaceMouseSelectionCenter> spaceMouseSelectionCenter(
    const std::vector<SpaceMouseOrbitPick>& picks) {
  bool any = false;
  int count = 0;
  double low[3] = {0.0, 0.0, 0.0};
  double high[3] = {0.0, 0.0, 0.0};
  const SpaceMouseOrbitPick* only = nullptr;
  for (const SpaceMouseOrbitPick& pick : picks) {
    if (!spaceMouseOrbitFinite(pick.low) || !spaceMouseOrbitFinite(pick.high)) {
      continue;
    }
    const double from[3] = {pick.low.X(), pick.low.Y(), pick.low.Z()};
    const double to[3] = {pick.high.X(), pick.high.Y(), pick.high.Z()};
    for (int axis = 0; axis < 3; ++axis) {
      const double a = std::fmin(from[axis], to[axis]);
      const double b = std::fmax(from[axis], to[axis]);
      low[axis] = any ? std::fmin(low[axis], a) : a;
      high[axis] = any ? std::fmax(high[axis], b) : b;
    }
    any = true;
    only = &pick;
    ++count;
  }
  if (!any) {
    return std::nullopt;
  }
  SpaceMouseSelectionCenter center;
  center.picks = count;
  if (count == 1 && only->point) {
    center.center = only->low;
    center.point = true;
    return center;
  }
  center.center = gp_Pnt((low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0, (low[2] + high[2]) / 2.0);
  return center;
}

} // namespace mitcad
