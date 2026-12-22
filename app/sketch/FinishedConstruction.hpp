// SPDX-License-Identifier: MIT
#pragma once

// "Hide construction geometry of finished sketches" (mitcad#5841, GitHub
// mitcad/Mitcad#1835, settings "sketch/hideFinishedConstruction"), off by
// default: while it is on, every shown sketch that is not being edited,
// planar and 3D alike, leaves its construction curves out of the view:
// they are neither drawn nor picked, and neither are their faint copies
// through bodies (MainWindow::showSketches). Points, ordinary curves,
// projected curves, centre lines and texts stay. The edited sketch shows
// all of its construction geometry. While a command's input takes sketch
// curves (Revolve's Axis, Project's picks, ...), every shown sketch's
// construction curves are drawn and pickable for that time, as a sketch a
// command uses is shown for it (view/CommandSketches.hpp). A view state:
// no model command, nothing saved in the design, no undo step.
// Plain Qt Core: SketchPreferences.hpp's saveHideFinishedConstruction
// stores it and tells the windows.

#include <QString>

namespace mitcad::sketch {

// The preference; off when nothing is saved.
bool hideFinishedConstruction();
// Saves it only; saveHideFinishedConstruction also tells the windows.
void storeHideFinishedConstruction(bool on);

// Whether a shown sketch's construction curves are left out of the view
// now: the preference on (`hiding`), the sketch not the edited one, and no
// command input taking sketch curves.
bool leavesOutConstructionOf(bool hiding, bool edited, bool inputTakesSketchCurves);

// Whether an entity of such a sketch is one of the curves left out: a
// construction curve (`construction`), not a point or a text (`geometry`
// "point" or "text"), not a centre line and not a projected curve
// (`projected`: SketchEntityDisplay::reference).
bool isLeftOutConstruction(bool construction, const QString& geometry, bool centerline, bool projected);

} // namespace mitcad::sketch
