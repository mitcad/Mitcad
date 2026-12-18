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

#include "view/SketchDashes.hpp"
#include "view/SketchEntityBatch.hpp"

namespace mitcad {

// A sketch curve's line in the view with its pattern laid on the curve
// (view/SketchDashes.hpp, mitcad#3076): the curve itself, its halo, its
// copy through the bodies and the view's selection highlight of it. A
// solid one is drawn as AIS_Shape draws it (its edges' polylines, the
// look it always had); a dashed or dash-dot one as the pieces of its
// edges' polylines in the wire aspect the drawer gives (solid: the
// pattern is in the pieces, not in OCCT's stipple). The pieces are in the
// shape's coordinates, so the camera and the sketch's placement move them
// with the curve; only a new period (setPeriod, a zoom) or pattern lays
// them again. Picking is AIS_Shape's, on the whole curve: a click in a
// gap picks it as before.
//
// A wire's edges (a curve drawn on a curved face, mitcad#1768) are one run
// end to end, measured as one curve; free edges each one.
//
// A shown curve and its copy through the bodies are drawn by the view's
// sketch batches (SketchEntityShape, mitcad#5257): the same pieces, taken
// by computeSegments.
class SketchDashLines : public SketchEntityShape {
public:
  explicit SketchDashLines(const TopoDS_Shape& shape);

  // The pattern, and how far its pieces are laid short at their inner ends
  // as a share of the view's period (insetDashSpans: half the line's width
  // over the period, both in device pixels, where the view draws wide
  // lines as quads; else 0). Returns whether the drawing changes: the
  // presentation is to be computed again then.
  bool setDash(SketchDash dash, double insetShare);
  // The view's period in model units (OcctViewer::sketchDashPeriodNow).
  // Returns whether the drawing changes (never for a solid line).
  bool setPeriod(double period);
  SketchDash dash() const { return m_dash; }
  double period() const { return m_period; }
  // How many pieces the last computed presentation drew (0 for a solid
  // line).
  std::size_t pieces() const { return m_pieces; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override;
  void computeSegments(std::vector<gp_Pnt>& segments) override;

private:
  // A run of the shape's polylines end to end, with each point's arc
  // length (scaled per edge to the edge's own length, scaleAlong).
  struct Run {
    std::vector<gp_Pnt> points;
    std::vector<double> along;
    bool closed = false;
  };
  void makeRuns();
  // The pattern's pieces' segments (end points in pairs, none without
  // length); returns how many pieces they are.
  std::size_t dashSegments(std::vector<gp_Pnt>& segments);
  static void appendEdge(const TopoDS_Edge& edge, Run& run);
  void addRun(Run&& run);

  std::vector<Run> m_runs;
  bool m_runsMade = false;
  SketchDash m_dash = SketchDash::Solid;
  double m_insetShare = 0.0;
  double m_period = 0.0;
  std::size_t m_pieces = 0;
};

} // namespace mitcad
