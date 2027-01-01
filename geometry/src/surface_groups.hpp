// SPDX-License-Identifier: MIT
#pragma once

// The faces of a cut surface grouped into its pieces, and a piece as a sheet
// of its own: what Trim Surface and Split Body of a surface body share.
// Internal to the geometry library.

#include <functional>
#include <vector>

#include <BRepAlgoAPI_Splitter.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// Whether an edge parts the faces at it (the faces that have it, one listed
// again for each time it has the edge).
using PartsFaces = std::function<bool(const TopoDS_Edge& edge, const NCollection_List<TopoDS_Shape>& faces)>;

// The faces of the shape grouped into the pieces that hang together through
// shared edges, not through one that `parts` them, in the faces' order of
// TopExp.
std::vector<std::vector<TopoDS_Shape>> joined_faces(const TopoDS_Shape& shape, const PartsFaces& parts);

// The faces of the shape in groups that hang together through shared edges.
std::vector<std::vector<TopoDS_Shape>> sheets_of(const TopoDS_Shape& shape);

// How near the tool a cut's edge lies (mm); an edge the kernel made less
// exactly has its own tolerance.
constexpr double kOnTool = 1.0e-5;

// The pieces that a split leaves of a body of sheets: the faces of `result`
// (the splitter's shape) that hang together through edges that are no cut of
// the tool. `tools` are the tool's faces, or the edges of curves that lie on
// the body; not a solid, as every edge inside one is at no distance from it.
// Sheets that `body` holds apart stay apart, also where the tool runs along
// two that touch. None when the tool divides no sheet.
std::vector<std::vector<TopoDS_Shape>> divided_sheets(BRepAlgoAPI_Splitter& splitter, const TopoDS_Shape& body,
                                                      const TopoDS_Shape& result,
                                                      const std::vector<TopoDS_Shape>& tools,
                                                      double within = kOnTool);

// A shell of the faces as they are.
TopoDS_Shell shell_of(const std::vector<TopoDS_Shape>& faces);

// Some faces of a shape as a sheet of its own: a shell in new sub-shapes
// (InputCopy), so that a cut is its own boundary and it shares no edge with
// the pieces beside it, with the names its faces and open edges have there.
struct OwnSheet {
  TopoDS_Shape shape;
  std::vector<Shape::NamedFace> faces;
  std::vector<Shape::NamedOpenEdge> open_edges;
};
OwnSheet own_sheet(const Shape& all, const std::vector<TopoDS_Shape>& faces);

} // namespace mitcad::geometry::detail
