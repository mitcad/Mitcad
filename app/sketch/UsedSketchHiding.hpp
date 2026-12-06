// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

namespace mitcad::sketch {

// "Hide a sketch when a feature uses it" (mitcad#2393, GitHub
// mitcad/Mitcad#652; a choice since mitcad#3414, GitHub mitcad/Mitcad#1145;
// settings "sketch/hideUsedSketches": "none", "all" or "non_construction",
// the model's ids), All features by default (the model's rule of mitcad#7).
// None: a shown planar sketch that a feature starts to use keeps its light
// bulb on, set by the model in that feature's undo step; sketches already
// hidden stay hidden. Non-construction features: the same while the
// features using it are construction ones (the Browser's Construction
// folder: Helix Curve, Plane Along Path, ...), and it hides when another
// feature (Extrude, ...) starts to use it. A value saved before the choice
// (the check box's true or false) reads as All features or None. Plain Qt
// Core: SketchPreferences.hpp's saveUsedSketchHiding stores it and tells
// the model.
enum class UsedSketchHiding { None, All, NonConstruction };
// The choice saved (All features when nothing is).
UsedSketchHiding usedSketchHiding();
// Saves the choice only; saveUsedSketchHiding also tells the model.
void storeUsedSketchHiding(UsedSketchHiding choice);
// "none", "all", "non_construction": the setting's value, and the choice
// of one (the legacy "true" is All features, "false" None; an unknown or
// missing value All features).
QString usedSketchHidingId(UsedSketchHiding choice);
UsedSketchHiding usedSketchHidingOf(const QString& id);

} // namespace mitcad::sketch
