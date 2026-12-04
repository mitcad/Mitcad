// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QString>
#include <QStringList>

#include "SketchGeometry.hpp"

namespace mitcad::sketch {

struct CurveData;
struct PointData;
class SketchModel;

// The pick list of sketch editing (mitcad#2957, GitHub mitcad/Mitcad#966,
// app/COMMANDS.md "Selection"): a press on a curve of the edited sketch held
// still lists the sketch's curves under it, so that one lying on top of
// another (a construction line drawn along a projected edge) can be chosen.
// Only the sketch model's data: the app's unit tests take this file alone.

// The sketch's own curves within `reach` pixels of `at` (sketch
// coordinates; `pixel` the sketch length of one pixel there) that
// `eligible` takes (the selection filter's rules), each once, nearest
// first; curves at the same distance keep the sketch's order (as the
// press's own hit test, which takes the first of them). The lines standing
// for the sketch's axes are not listed: they are drawn across the view.
QStringList curvesUnder(const SketchModel& model, const V2& at, double pixel, double reach,
                        const std::function<bool(const CurveData&)>& eligible);

// Whether the list opens for these curves: with two or more there is a
// choice to make; a press on a single curve stays a click or a drag, also
// held still.
bool pickListOffered(const QStringList& curves);

// Whether a curve reads as projected in the list's words: reference
// geometry, or a curve a linked projection lists without the flag (as
// Convert to Unlinked Sketch Geometry takes it, SketchConvertible.cpp).
bool projectedCurve(const SketchModel& model, const CurveData& curve);

// Points in the pick list (mitcad#3182, GitHub mitcad/Mitcad#1103): a press
// held still on a point where two or more points lie (a line's end held on
// a projected point, coincident points) lists them, then the curves under
// it, so that the one wanted can be chosen.

// The sketch's points within `reach` pixels of `at` that `eligible` takes,
// each once, nearest first, the sketch's order among equally near ones;
// not the hidden far ends of the axis lines.
QStringList pointsUnder(const SketchModel& model, const V2& at, double pixel, double reach,
                        const std::function<bool(const PointData&)>& eligible);

// Whether the list opens: on a press on a point, for two or more points
// under it; on a press on a curve, for two or more curves (as before).
bool pickListOffered(const QStringList& points, const QStringList& curves, bool onPoint);

// Whether a point reads as projected: reference geometry, or a point a
// linked projection lists without the flag.
bool projectedPoint(const SketchModel& model, const PointData& point);

// The curve a point belongs to, for its words ("Line end", "Circle
// center"): the first curve in the sketch's order that ends on it, or whose
// center it is (`center` then true); null for a free point.
const CurveData* pointOwner(const SketchModel& model, const QString& point, bool* center);

} // namespace mitcad::sketch
