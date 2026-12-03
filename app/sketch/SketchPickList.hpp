// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QString>
#include <QStringList>

#include "SketchGeometry.hpp"

namespace mitcad::sketch {

struct CurveData;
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

} // namespace mitcad::sketch
