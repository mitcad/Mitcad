// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <vector>

#include <AIS_Shape.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

namespace mitcad {

// An edge's polyline where it is located: its own 3D polygon (a copy of
// ViewEdges carries the view's one, a sketch entity's edge the one
// giveViewEdgePolygons gave it), else the view's polyline of its curve (an
// edge drawn as it is), else its polygon on a mesh (a mesh body's). In the
// direction of the edge's curve, whatever its orientation. Nothing for a
// degenerated edge or one without any of them.
std::vector<gp_Pnt> edgePolyline(const TopoDS_Edge& edge);

// The polylines of a construction curve's wires (featureCurveShape), each
// connected run one polyline, where the shape is located: a wire's edges in
// their order, joined where one starts at the end of the one before. Two
// wires are never joined (an Isoparametric Curve's separate curves).
std::vector<std::vector<gp_Pnt>> connectedPolylines(const TopoDS_Shape& wires);

// A body's edges, or a construction curve (mitcad#8053), behind the faces in
// the hidden-edge styles (Shaded with
// Hidden Edges, Wireframe with Hidden Edges; mitcad#2661), and solid behind
// the faces of the body Shaded with Hidden Edges on Hover reveals
// (OcctViewer::drawHoverReveal, no period; mitcad#6972): the edges of
// `drawn` (ViewEdges::drawn: copies that carry their polylines, or a mesh
// body's edges with their polygons on its meshes) drawn as dashes laid on
// the edges themselves (view/AnchoredDashes.hpp), in the line aspect the
// drawer gives the wires, solid; its free vertices as the base class draws
// them. The dashes are in the shape's coordinates, so the camera and the
// object's placement (a component's occurrence) move them with the body;
// only a new period (setPeriod, a zoom) lays them again.
class HiddenEdgeLines : public AIS_Shape {
public:
  explicit HiddenEdgeLines(const TopoDS_Shape& drawn);
  // The runs given (connectedPolylines), each one line: the dashes go on
  // over the joints between its pieces, as a polygon's many short edges
  // would else each start with a dash and look solid (mitcad#8053).
  HiddenEdgeLines(const TopoDS_Shape& drawn, std::vector<std::vector<gp_Pnt>> runs);

  // The view's period in model units (hiddenDashPeriod), capped for this
  // body's edges (cappedDashPeriod). Returns whether the dashes change:
  // the presentation is to be computed again then.
  bool setPeriod(double period);
  // The period the dashes are laid with (0: not yet, the edges solid).
  double period() const { return m_period; }
  // How many pieces the last computed presentation drew.
  std::size_t pieces() const { return m_pieces; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override;

private:
  // The edges' polylines, in the shape's coordinates.
  std::vector<std::vector<gp_Pnt>> m_polylines;
  double m_length = 0.0;
  double m_period = 0.0;
  std::size_t m_pieces = 0;
};

} // namespace mitcad
