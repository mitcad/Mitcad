// SPDX-License-Identifier: MIT
#pragma once

// The arithmetic of putting the model space on a sheet (mitcad#5584,
// app/COMMANDS.md "2D drafting: the model space on a sheet"): Plot to
// Sheet's and Model Space View's scales, their typed points, a model space
// viewport's frame on the sheet from its window, scale and place, a window
// fitted into a frame, and the frame's resize handles. A model point p lies
// on the sheet at place + (p - middle) × scale × mm per unit, `middle` the
// window's middle, turned about the place as the view is (mitcad#6837;
// core/model-api/src/reference/drafting.md, "2D drafting: the model space on
// a sheet"). Plain Qt: app.unit tests it.

#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QPair>
#include <QPointF>
#include <QRectF>
#include <QString>
#include <QTransform>

namespace mitcad::drawings {

// The scales a model space viewport is offered (mitcad#5584), (value,
// label): "fit" first, labelled `fitLabel`, then 1:1, 1:2, 1:5, 1:10, 1:20,
// 1:50, 1:100, 1:200, 1:500, 1:1000, 2:1 and 5:1. Any other ratio is typed
// (the drop-down is editable, as a view's Scale is).
// `sheetLabel` (The Sheet's (1:2), mitcad#6965) adds "sheet", the sheet's
// scale followed as it changes, after Fit; empty where there is none.
QList<QPair<QString, QString>> viewportScaleChoices(const QString& fitLabel, const QString& sheetLabel = QString());

// A ratio as drawings write it: "1:10" for 0.1, "2:1" for 2, "1:2.5" for
// 0.4; empty for a ratio that is not positive.
QString viewportScaleText(double ratio);

// A scale typed or chosen: "fit" (also "f", any case), or a ratio "1:10",
// "2:1" (scaleRatio's form). `fit` gets whether it is Fit; none for
// anything else.
std::optional<double> viewportScaleOf(const QString& text, bool* fit);

// A point typed on the command line: "x,y" (also "x y"), numbers with a
// point; none for anything else.
std::optional<QPointF> typedPoint(const QString& text);

// The millimetres of one unit of a drawing's drafting units (the
// `drafting_view` answer's `units`, its `unit` by name: "millimeters" 1,
// "inches" 25.4, "feet" 304.8, …); 1 for a unitless drawing or a unit not
// known.
double millimetresPerUnit(const QJsonObject& units);

// Where a model space viewport lies: its window of the model space (the
// drawing's unit), its scale (sheet millimetres per model millimetre:
// 0.1 is 1:10), its place (the frame's middle, sheet millimetres) and how
// far the view is turned, degrees counter-clockwise (quarter turns).
struct ViewportPlacement {
  QRectF window;
  double scale = 0.0;
  QPointF place;
  double rotation = 0.0;
};

// Whether a view turned by `rotation` degrees is as wide as its window is
// high.
bool viewportSidesSwapped(double rotation);

// Its frame on the sheet: the window times scale × mm per unit, about the
// place, turned with the view.
QRectF viewportFrame(const QRectF& window, double scale, double mmPerUnit, const QPointF& place);
QRectF viewportFrame(const ViewportPlacement& placement, double mmPerUnit);

// A window fitted into a frame, as drafting_add_viewport's `fit` makes it:
// the largest scale at which the window fits the frame, its place the
// frame's middle. A scale of 0 for a window or a frame of no size.
ViewportPlacement fittedViewport(const QRectF& window, const QRectF& frame, double mmPerUnit);

// The map of the model space onto the sheet for a viewport at `placement`,
// `k` sheet millimetres to a unit.
QTransform viewportTransform(const ViewportPlacement& placement, double k);

// How far the window moves, in model units, for the model to follow a drag
// by `dragged` sheet millimetres, `k` sheet millimetres to a unit.
QPointF viewportPan(const QPointF& dragged, double rotation, double k);

// A model point on the sheet, and a sheet point in the model space, for a
// viewport at `placement`.
QPointF viewportToSheet(const ViewportPlacement& placement, double mmPerUnit, const QPointF& model);
QPointF viewportToModel(const ViewportPlacement& placement, double mmPerUnit, const QPointF& sheet);

// A frame's resize handles (sheet orientation: Bottom is its least y).
enum class FrameHandle { None, Left, Right, Bottom, Top, BottomLeft, BottomRight, TopLeft, TopRight };

// The handle of `frame` within `reach` of `at` (all sheet millimetres): a
// corner before a side; None when none is.
FrameHandle frameHandleAt(const QRectF& frame, const QPointF& at, double reach);

// The handles' points on the frame (corners and the sides' middles).
QPointF frameHandlePoint(const QRectF& frame, FrameHandle handle);

// The frame with the handle's sides moved to `to`, the others kept; never
// smaller than `least` across (it stops there).
QRectF draggedFrame(const QRectF& frame, FrameHandle handle, const QPointF& to, double least);

// What the handle is called in the log: "left", "top right", ….
QString frameHandleName(FrameHandle handle);

// Two corners as the model's commands take them: [[x0, y0], [x1, y1]],
// the least first.
QJsonArray rectCornersJson(const QRectF& rect);
// Two corners as the model gives them: [[x0, y0], [x1, y1]] or
// {"min": [x, y], "max": [x, y]}; none for anything else.
std::optional<QRectF> rectOfCorners(const QJsonValue& value);

} // namespace mitcad::drawings
