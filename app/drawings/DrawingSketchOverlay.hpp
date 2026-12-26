// SPDX-License-Identifier: MIT
#pragma once

// The editing overlays of an open drawing sketch (mitcad#5832,
// app/COMMANDS.md "Drawing sketches: editing overlays on the sheet"): what
// the model's `drawing_sketch` query answers, drawn over the sheet while
// the sketch is open, at a fixed size on the screen and never plotted:
// - the sketch's construction curves and its hidden ones dimmed (the sheet
//   leaves them out), the projected ones in the sketch's projected color,
//   the curves the constraints and dimensions do not yet hold in place (the
//   query's `free`) in the sketch's free color;
// - its points as handles: a free point's handle can be dragged (the
//   `move` edit), a projected point's is drawn as fixed;
// - the constraint marks and the dimensions' values (the query's `marks`,
//   drawn by DraftConstraintMarks as the 2D drafting constraints are).
//
// Plain Qt: the colors come from the caller (DrawingSketchLook), so that
// the unit test drawing_sketch_overlay reads the layout without the theme.

#include <functional>
#include <optional>

#include <QColor>
#include <QJsonObject>
#include <QPointF>
#include <QRectF>
#include <QSet>
#include <QString>
#include <QVector>

#include "DraftConstraintMarks.hpp"

class QPainter;

namespace mitcad::drawings {

// A curve of the sketch as the sheet shows it (sheet millimetres, y up):
// a line's two ends, an arc or a circle in pieces.
struct DrawingSketchCurve {
  QString id;
  QVector<QPointF> points;
  // What is drawn of it: the whole curve, or what the view's breaks leave
  // of it (mitcad#6318), nothing when it lies in a part left out.
  QVector<QVector<QPointF>> pieces;
  bool construction = false;
  bool hidden = false;
  // Projected from the view (a linked reference curve).
  bool reference = false;
  // Not yet held in place by the constraints and dimensions.
  bool free = false;
};

// A point of the sketch and whether it can be dragged (a projected point
// follows its edge and cannot).
struct DrawingSketchHandle {
  QString id;
  QPointF at;
  bool fixed = false;
};

struct DrawingSketchOverlay {
  // Whether a sketch is open and its answer was read.
  bool present = false;
  QVector<DrawingSketchCurve> curves;
  QVector<DrawingSketchHandle> handles;
  DraftConstraintMarks marks;
  // The driven dimensions' ids: they measure and take no value.
  QSet<QString> driven;
  // The degrees of freedom left; -1 when it does not solve.
  int dof = -1;
  bool solved = false;
};

// The `drawing_sketch` query's answer read; none present for an empty one.
DrawingSketchOverlay parseDrawingSketchOverlay(const QJsonObject& answer);

// The colors of the overlays: the sketch's roles in the caller's theme.
struct DrawingSketchLook {
  QColor construction; // construction curves
  QColor hidden;       // hidden curves
  QColor projected;    // projected curves
  QColor free;         // curves not yet held in place
  QColor handle;       // a handle's frame
  QColor handleFill;   // a handle's inside
  QColor fixed;        // a projected point's handle
  QColor hovered;      // the handle under the pointer
  QColor dragged;      // the handle being dragged
};

// A handle drawn: its point and where it lies on the widget.
struct DrawingSketchHandleHit {
  QString id;
  QRectF box;
  bool fixed = false;
};

// A handle's size on the screen and how far off it the pointer still
// takes it, pixels.
constexpr double kSketchHandleSize = 8.0;
constexpr double kSketchHandleReach = 6.0;

// Lays the curves and the handles out on the widget (`toWidget` maps sheet
// millimetres to it; what lies outside `area` is left out) and paints them
// when `painter` is given: the curves under the handles, the handle
// `hovered` and the one `dragged` (drawn at `draggedAt`, a widget point,
// when given) in their colors. The handles placed.
QVector<DrawingSketchHandleHit> placeDrawingSketchOverlay(QPainter* painter, const DrawingSketchOverlay& overlay,
                                                          const std::function<QPointF(const QPointF&)>& toWidget,
                                                          const QRectF& area, const DrawingSketchLook& look,
                                                          const QString& hovered, const QString& dragged,
                                                          const std::optional<QPointF>& draggedAt);

// The handle under a widget point: the nearest within kSketchHandleReach
// of its middle.
std::optional<DrawingSketchHandleHit> drawingSketchHandleAt(const QVector<DrawingSketchHandleHit>& hits,
                                                            const QPointF& at);

// What the log says of the overlays, for the UI tests: "curves 3 (free
// c3, c5; construction c4; hidden none; projected c1); points 5 (fixed 2);
// dof 3", "not solved" in place of the dof when it does not solve.
QString drawingSketchOverlayText(const DrawingSketchOverlay& overlay);

} // namespace mitcad::drawings
