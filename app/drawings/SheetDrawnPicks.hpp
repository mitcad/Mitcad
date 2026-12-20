// SPDX-License-Identifier: MIT
// What is drawn on a drawing's sheet picked and snapped to (mitcad#5553):
// the lines, arcs and circles the sheet's Line, Rectangle, Circle and Arc
// drew there, as the `drawing_pick` query answers on them with `"view": 0`
// (reference/drawing-annotations.md, "Annotations of what is drawn on the
// sheet"). Plain Qt Core, read by the unit test sheet_drawn_picks.
#pragma once

#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QPointF>
#include <QString>

namespace mitcad::drawings {

// Whether a drawing tool's picks may be lines, arcs and circles drawn on
// the sheet: the Dimension tool (not its Parallel to Edge or
// Perpendicular to Edge, whose third pick is a view's edge, nor its Tangent
// Near or Tangent Far, whose round is a view's, and not its Ordinate or
// Baseline), Centerline and Center Mark; Note's and Balloon's arrow
// (mitcad#5682). `dimensionType` is the Dimension tool's Type option.
bool takesDrawnPicks(const QString& toolId, const QString& dimensionType);

// Whether a drawing tool's place click snaps to the points of what is
// drawn on the sheet (mitcad#5682), as Line's clicks do: Text's and Custom
// Table's click, and the Hole Table's, Bill of Materials' and Bend Table's
// click that places the table once its view is picked (`placing`).
bool placeSnapsToDrawn(const QString& toolId, bool placing);

// The point a `drawing_pick` answer with `"want": "snap"` on what is drawn
// on the sheet snaps a click to; none for another answer.
std::optional<QPointF> drawnSnapPoint(const QJsonObject& answer);

// Whether a `drawing_pick` answer is of what is drawn on the sheet: its
// view 0 and a pick that names a drawn item.
bool isDrawnAnswer(const QJsonObject& answer);

// Whether every one of an annotation's picks names a drawn item (and there
// is one at least): its command goes without a view, on the sheet.
bool allDrawnPicks(const QJsonArray& picks);

// A drawn answer's pick in words, as the hover names it: "End of Line on
// Sheet", "Midpoint of Line on Sheet", "Center of Circle on Sheet",
// "Quadrant of Arc on Sheet", "Intersection on Sheet", "Arc on Sheet"…
QString drawnPickWords(const QJsonObject& answer);

// Of a view's snap answer and the sheet's (either may be empty: none),
// which a click at `at` takes: the one whose point (`at`) is nearer, the
// view's on a tie; 0 the view's, 1 the sheet's, -1 neither.
int nearerSnap(const QJsonObject& view, const QJsonObject& sheet, const QPointF& at);

} // namespace mitcad::drawings
