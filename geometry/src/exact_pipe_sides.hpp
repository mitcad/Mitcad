// SPDX-License-Identifier: MIT
#pragma once

// (mitcad#5958) The sides that a pipe shell sweeps along the straight and
// circular pieces of a path in no plane, on their exact surfaces. Along such
// a path the sweep's frames are carried along it (spine.cpp carried_mode)
// or are the corrected Frenet frame, which OCCT approximates as a B-spline
// surface over every piece, also over a line or an arc. Along a line the
// carried frame does not turn (the section moves straight: an extrusion
// surface, a cylinder for a circle square to the line, a plane for a line)
// and along an arc it turns about the arc's axis (a surface of revolution:
// a torus for a circle centred on the path, a cylinder, cone or plane for a
// line), so those sides are those surfaces exactly, which later booleans
// and roundings take more readily than the approximations.

#include <vector>

#include "mitcad/geometry/shape.hpp"
#include "spine.hpp"

namespace mitcad::geometry::detail {

// `shape`, a sweep's or a pipe's solid or a surface sweep's open sheet
// (mitcad#5971: its faces' validity, areas and boundaries are checked as a
// solid's, its open edges with the boundaries; it has no volume to keep)
// built by pipe shells along `spine`
// in `mode` from the profile loops `loops` (their edges named after the
// sides they sweep) lying at arc length `at` along the spine, with each side
// that a profile edge sweeps along one straight or circular piece of the
// spine on the surface that the edge, moved to the piece's start by the
// frames carried along the spine (follow_frames), sweeps along the piece:
// a plane, cylinder, cone or torus where the edge and the piece give one,
// else the edge's surface of linear extrusion or of revolution. A side
// keeps its names and edges and stays as OCCT built it where its surface
// lies farther from that surface than twice `tolerance` (the pipe's
// approximation, with the frames' own error), where it covers more than one
// piece, or where the body with it on that surface does not check valid
// (exact_surfaces). Only for a spine in no plane in the carried or the
// corrected Frenet mode (a plane's binormal mode builds such sides exact
// already, and a frame the user picks is left as it is). With
// MITCAD_SWEEP_TRACE set a "sweep-trace:" line on the standard error names
// each side left as built and why. Null when no side changes.
ShapePtr exact_piece_sides(const Shape& shape, const Spine& spine, double at, const std::vector<NamedWire>& loops,
                           const PipeMode& mode, double tolerance);
// Whether the sides of a sweep left as built are named on the standard error:
// MITCAD_SWEEP_TRACE is set.
bool sweep_tracing();

} // namespace mitcad::geometry::detail
