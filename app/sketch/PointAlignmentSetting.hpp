// SPDX-License-Identifier: MIT
#pragma once

namespace mitcad::sketch {

// The Sketch Palette's Point Alignment (mitcad#4282, setting
// "sketch/pointAlignment"), on by default (mitcad#8066): a drawing tool
// acquires a point the pointer rests on and snaps level or plumb with it. The
// setting is stored only when the user changes the box, so a stored off is a
// choice and stays off. The same default stands in
// core/cloud/src/settings/defaults.tsv for the settings sync. Plain Qt Core;
// SketchPreferences.hpp includes it with the other Sketch preferences.
bool snapToPointAlignment();
void saveSnapToPointAlignment(bool on);

} // namespace mitcad::sketch
