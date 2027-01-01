// SPDX-License-Identifier: MIT
#pragma once

// Several picks as one path (mitcad#4568, MitCad Cloud feedback report 1802,
// app/COMMANDS.md "Paths of curves from different sources"): a path input
// joins curves of one sketch or edges of one body by itself; curves of
// different sketches, bodies or curve features become one path as a
// Composite Curve, which an input that takes curve features takes as its one
// pick. Read by pathOf (CommandSupport.cpp) and the unit test path_sources.

#include <QString>

#include "../framework/Selection.hpp"

namespace mitcad::cmd {

// What a path input takes besides curves of one sketch or edges of one body.
enum class PathPicks {
  // Nothing else: Intersection Curve's curves, a surface's Profiles, Router
  // Edge's Path and Profile Curves.
  OneSource,
  // Curve features too (Sweep's Guide Rail and Second Rail, its Path of one
  // source: several it joins itself, mitcad#8169, SweepCommands.cpp; Pipe, a
  // loft's rails and center line, Offset Curve, Surface Sweep, Surface
  // Loft's rails, Pattern on Path, a plane or point along a path), and with
  // them a Composite Curve of curves of different sources.
  CurveFeatures,
};

// Whether the picks make one path's source by themselves: one pick, or
// curves of one sketch, or edges of one body. A curve feature among other
// picks, or two curve features, are not.
bool isOneSourcePath(const Selection& items);

// Why the picks are not one path for an input that takes `picks`, the same
// whichever was picked first; empty when they are one source. An input that
// takes curve features names Composite Curve as the way to join them.
QString mixedPathProblem(const Selection& items, PathPicks picks);

} // namespace mitcad::cmd
