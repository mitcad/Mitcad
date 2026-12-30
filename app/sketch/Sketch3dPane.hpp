// SPDX-License-Identifier: MIT
#pragma once

#include <QPointF>
#include <QRectF>
#include <QString>

#include <gp_Pnt.hxx>

class QWidget;

namespace mitcad::sketch {

// Another view of the open 3D sketch beside the one the pointer works in
// (mitcad#7663, view/ViewPanes.hpp): where a point of the design is in it, by
// its own camera. The sketch's overlay is drawn over it with these places,
// so that the pending geometry, a drag and the dimensions show there as they
// do in the view.
class Sketch3dPane {
public:
  Sketch3dPane() = default;
  Sketch3dPane(const Sketch3dPane&) = delete;
  Sketch3dPane& operator=(const Sketch3dPane&) = delete;
  virtual ~Sketch3dPane() = default;

  // The widget the overlay lies over.
  virtual QWidget* paneWidget() = 0;
  // "top", "front", "right" or "isometric", for the log.
  virtual QString paneKey() const = 0;
  // Whether the view itself is over it now: its own overlay draws there.
  virtual bool paneActive() const = 0;
  virtual QPointF paneToWidget(const gp_Pnt& design) const = 0;
  // The point of the design at a place of the pane, at its target's depth.
  virtual gp_Pnt paneToDesign(const QPointF& at) const = 0;
  // The part no card floats over.
  virtual QRectF paneUncovered() const = 0;
};

} // namespace mitcad::sketch
