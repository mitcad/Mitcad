// SPDX-License-Identifier: MIT
#pragma once

// The selection card's values between two selected items (mitcad#6968,
// MitCad Cloud feedback report 2527): with exactly two picks that Measure
// takes, the card shows their distance and, where the picks have them,
// their angle and their axes' and centers' distances, named and written as
// Measure's panel does, from the same `measure` query with `a` and `b`.
// Plain Qt Core: the card (MainWindow::updateIdleCard) asks the model and
// gives the answer here; the rows are rich text as the card's other lines
// ("Minimum distance: <b>20 mm</b>").

#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "LengthUnits.hpp"
#include "Selection.hpp"

namespace mitcad {

// Whether the item can be one of the two: a face, an edge (a surface
// body's single free edge too, not a whole opening), a vertex, a sketch
// curve or point, or a datum plane, axis or point. Not a body, a profile
// or a definition's fixed plane, axis or point.
bool measurableInPair(const SelectionItem& item);

// Such an item as the measure query's `a` or `b`, with the occurrence
// that places it.
QJsonObject pairReference(const SelectionItem& item);

// The block's heading for two kinds in either order: "Between edges",
// "Between edge and vertex"; "Between picks" for a mix without words of
// its own.
QString pairHeading(SelectKind a, SelectKind b);

// The rows of the query's `answer`, in Measure's order: Distance for two
// parallel planes (with their Minimum distance where it differs) and for
// two points, else Minimum distance; then pairDirectionRows. Lengths in
// `format`, the design's unit and its display of lengths. Empty when the
// answer has no distance: the card then shows no block.
QStringList pairRows(const QJsonObject& answer, const LengthFormat& format);

// The rows that need directions or axes, of the answer's `between`: Angle,
// Axis distance and Center distance, each where the query gives it (two
// faces add them to their own distances).
QStringList pairDirectionRows(const QJsonObject& between, const LengthFormat& format);

} // namespace mitcad
