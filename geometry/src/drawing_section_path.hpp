// SPDX-License-Identifier: MIT
#pragma once

// Sections along a cutting line of more than one leg (mitcad#3954), for
// project_view (drawing.cpp): what a section view shows of a shape and the
// faces its legs cut, and the lines its transitions would draw across the
// cut left out.

#include <optional>
#include <vector>

#include <TopoDS_Shape.hxx>

#include "mitcad/analysis/section.hpp"
#include "mitcad/geometry/drawing.hpp"

namespace mitcad::geometry::section_path {

// A shape cut along a path: what is left of it as the view shows it (an
// aligned section's other legs' parts turned into the first leg's plane),
// and the faces each leg cuts, in place for the view (turned with it).
struct PathCut {
  TopoDS_Shape kept;
  std::vector<analysis::Section> cuts;
};

// The shape cut along the path, with `depth` (mitcad#6983) without what lies
// farther behind each leg's plane; with `faces` false no cut faces are made
// (a shape the section leaves whole, mitcad#3135, asks only whether
// anything of it is left); with `keep` false only the cut faces are made,
// and `kept` is not what is left (a cross-section, mitcad#4013, draws
// nothing of the rest). The shape itself is not modified. Throws
// analysis::Error as analysis::clip_within does (an offset section cuts
// bodies with surfaces only).
PathCut cut(const TopoDS_Shape& shape, const DrawingSection& section, const DrawingSectionPath& path,
            const std::optional<double>& depth, bool faces, bool keep = true);

// A shape the section leaves whole (mitcad#3135) without what lies more than
// `depth` behind the legs' planes (mitcad#6983), each within its stretch: in
// its own place, neither cut nor turned. The shape itself is not modified.
TopoDS_Shape within_depth(const TopoDS_Shape& shape, const DrawingSection& section, const DrawingSectionPath& path,
                          double depth);

// Leaves out of a section view's visible lines those its path's transitions
// draw across the cut (an offset section's jogs, an aligned section's
// bend): straight lines lying on a transition's line in the view with cut
// faces on both sides of their middle. Nothing for a view without a path.
// `unhatched` are the faces a cross-section cuts of the shapes it leaves
// whole (mitcad#4032), drawn by their outlines alone: a line with them on
// both sides is left out too.
void drop_transition_lines(DrawnView& view, const DrawingViewSpec& spec,
                           const std::vector<CutFace>& unhatched = {});

} // namespace mitcad::geometry::section_path
