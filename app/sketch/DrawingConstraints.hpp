// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

namespace mitcad::sketch {

// "Add constraints while drawing" (mitcad#4341, settings
// "sketch/addConstraintsWhileDrawing"), on by default: whether the drawing
// tools, a dragged point's drop, Paste, Move/Copy and a text's frame add
// the constraints their snaps and inferences show (SketchOp::constrain,
// SketchOp::addAuto, SketchOp::addTangents and the tools' holds through
// snapped points). Off, a point still snaps where the marker shows and an
// existing sketch point is still shared, also by a rectangle, polygon,
// slot or ellipse clicked on it (mitcad#4465), but nothing is added: a snap to
// the origin gives a free point at (0, 0) instead of the sketch's fixed
// origin point, and a body snap projects nothing. What the user chooses
// stays: typed dimensions, Sketch Dimension, the constraint commands,
// Auto Constrain, the palette's Auto constraint section and the shape
// constraints a tool makes as its definition. Plain Qt Core;
// SketchPreferences.hpp includes it with the other Sketch preferences.
bool addConstraintsWhileDrawing();
void saveAddConstraintsWhileDrawing(bool on);
// No saved value (Preferences › Restore Defaults): on again.
void resetAddConstraintsWhileDrawing();
// The setting's key, for the settings transfer and the tests.
QString addConstraintsWhileDrawingKey();

} // namespace mitcad::sketch
