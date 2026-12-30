// SPDX-License-Identifier: MIT
// The 3D mouse's Orbit center Selection (mitcad#4007, GitHub
// mitcad/Mitcad#1359, docs/user-guide.md "3D mouse"): the selected faces,
// edges, points, bodies and components resolved where the view shows them
// (itemShape places an occurrence's geometry by the occurrence, as Fit and
// ui_select's frame take it), each a point or a box, for
// view/SpaceMouseOrbitCenter.hpp to centre. OcctViewer asks it once as a
// 3D mouse turn begins in Object mode (view/SpaceMouseView.cpp).
#include "MainWindow.hpp"

#include <exception>
#include <optional>
#include <utility>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

#include "OcctViewer.hpp"
#include "view/SpaceMouseOrbitCenter.hpp"

namespace mitcad {

namespace {

// The place of a shape that is one vertex and nothing else: itemShape
// gives a selected vertex in a compound (moved by its occurrence), so the
// vertex is looked for inside it; the explorer carries the placement.
std::optional<gp_Pnt> onlyVertex(const TopoDS_Shape& shape) {
  if (TopExp_Explorer edges(shape, TopAbs_EDGE); edges.More()) {
    return std::nullopt;
  }
  TopoDS_Shape first;
  for (TopExp_Explorer vertices(shape, TopAbs_VERTEX); vertices.More(); vertices.Next()) {
    if (first.IsNull()) {
      first = vertices.Current();
    } else if (!first.IsSame(vertices.Current())) {
      return std::nullopt; // several points: their box
    }
  }
  if (first.IsNull()) {
    return std::nullopt;
  }
  return BRep_Tool::Pnt(TopoDS::Vertex(first));
}

} // namespace

std::optional<SpaceMouseSelectionCenter> MainWindow::spaceMouseSelectionCenter() const {
  // Outside commands and sketches (their picks are inputs, as for Fit),
  // and not while a job computes the model (itemShape cannot run then).
  if (m_mode != Mode::Idle || m_selection.isEmpty() || modelBusy()) {
    return std::nullopt;
  }
  std::vector<SpaceMouseOrbitPick> picks;
  const Selection selection = m_selection; // the shapes' reads may wait (mitcad#7748)
  for (const SelectionItem& item : selection) {
    if (!spaceMouseOrbitPickable(item.kind)) {
      continue;
    }
    TopoDS_Shape shape;
    try {
      shape = itemShape(item);
    } catch (const Standard_Failure&) {
      shape.Nullify(); // gone from the model: it takes no part
    } catch (const std::exception&) {
      shape.Nullify();
    }
    if (shape.IsNull()) {
      continue;
    }
    SpaceMouseOrbitPick pick;
    if (const std::optional<gp_Pnt> point = onlyVertex(shape)) {
      // A point itself, with the vertex's place (an occurrence's too).
      pick.point = true;
      pick.low = *point;
      pick.high = pick.low;
      picks.push_back(pick);
      continue;
    }
    Bnd_Box box;
    try {
      // The tight box (from the shown triangulation where there is one),
      // so that a curved face's or edge's centre is its middle and not
      // its control points'.
      BRepBndLib::AddOptimal(shape, box, true, false);
    } catch (const Standard_Failure&) {
      box.SetVoid();
    }
    if (box.IsVoid()) {
      continue;
    }
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    pick.low = gp_Pnt(x0, y0, z0);
    pick.high = gp_Pnt(x1, y1, z1);
    picks.push_back(pick);
  }
  return mitcad::spaceMouseSelectionCenter(picks);
}

} // namespace mitcad
