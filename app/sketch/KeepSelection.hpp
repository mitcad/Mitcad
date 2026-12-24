// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

namespace mitcad::sketch {

// "Keep the selection after a constraint" (mitcad#4537, GitHub
// mitcad/Mitcad#1543, settings "sketch/keepSelectionAfterConstraint"), on
// by default: whether a constraint applied to the selection, or started
// from part of what it takes, leaves that selection selected for the next
// constraint or Construction (X) (mitcad#3232, sketch/EditTools.cpp
// constrainSelection and giveBackSelection), and whether Construction (X)
// on selected curves leaves them selected (SketchController::
// toggleConstruction). Off, each of them clears the selection once it is
// done. The Sketch Palette's Keep Selection and Preferences › Sketch show
// and change the same setting; it is read at each constraint. Plain Qt
// Core; SketchPreferences.hpp includes it with the other Sketch
// preferences and saves it there (saveKeepSelectionAfterConstraint, which
// tells the palettes).
bool keepSelectionAfterConstraint();
// Writes it; whether that changed it.
bool storeKeepSelectionAfterConstraint(bool on);
// The setting's key, for the settings transfer and the tests.
QString keepSelectionAfterConstraintKey();

} // namespace mitcad::sketch
