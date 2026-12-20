// SPDX-License-Identifier: MIT
#pragma once

// Where a click picks a sketch entity's display shape, for the UI tests'
// "Sketch entity <sketch>/<id> at x,y" lines (MainWindow::inputActivated,
// only with MITCAD_LOG_PICKS), and whether a display shape's edges have
// curves to draw and pick at all (mitcad#5659, GitHub mitcad/Mitcad#1782:
// an edge without a curve aborted the app as Extrude started), and a sketch
// line's edge built so that it always has one (mitcad#5725).

#include <functional>
#include <optional>

#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

namespace mitcad::sketch {

// True when every edge of `shape` has a curve to evaluate: a 3D curve or a
// curve on a surface, what BRepAdaptor_Curve needs. A null shape, a vertex
// and a shape without edges have no edge without one.
bool edgesHaveCurves(const TopoDS_Shape& shape);

// Where a click picks the entity drawn as `shape`: a point's place; a
// curve's middle (a text, a compound of its outline edges, by its first
// edge), else the nearest place along it that `clear` accepts (nothing
// over the view takes the click there), at 40 %, 60 %, 30 %, 70 %, 20 %
// and 80 % of its range in turn; the middle when none is clear. None for a
// null shape, a shape without a vertex or an edge, an edge without a curve
// and a curve the kernel cannot evaluate: such an entity is not logged.
std::optional<gp_Pnt> sketchEntityPickPoint(const TopoDS_Shape& shape,
                                            const std::function<bool(const gp_Pnt&)>& clear);

// A sketch line's edge from `start` to `end` for the sketch's display
// (mitcad#5725); null when the two are no farther apart than the kernel's
// precision (BRepLib::Precision(), 1e-7 mm unless changed) or not finite.
// The source of mitcad#5659's edge without a curve: the kernel's edge
// maker (BRepLib_MakeEdge from two points) makes so short a line a
// degenerated edge, which keeps no 3D curve, and reports it as done. Such a
// line is what a trim or a fillet leaves of a line whose ends met.
TopoDS_Shape sketchLineEdge(const gp_Pnt& start, const gp_Pnt& end);

} // namespace mitcad::sketch
