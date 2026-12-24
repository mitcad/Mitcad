// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

namespace mitcad::sketch {

// "Project body references as construction" (mitcad#5897, GitHub
// mitcad/Mitcad#1834, settings "sketch/projectBodyReferencesAsConstruction"),
// off by default: whether the curves a sketch action projects by itself from
// a body (SketchOp::projectBody: a drawing tool's snap to a body edge, its
// midpoint, a round edge's centre or a face's section; Point on an edge; a
// paste's or a drag's hold; Sketch Dimension and the constraint commands on
// body geometry) are new construction geometry, guides that bound no profile,
// rather than normal curves. Points stay points; an existing projection is
// taken as it is, whichever its type. Project and Project with Options… keep
// their own Geometry Type (projectAsConstruction, mitcad#4700), and a face's
// starting outline keeps its own. The Sketch Palette's Project Body
// References as Construction and Preferences › Sketch show and change the
// same setting; it is read when each sketch action begins. Plain Qt Core;
// SketchPreferences.hpp includes it with the other Sketch preferences and
// saves it there (saveProjectBodyReferencesAsConstruction, which tells the
// palettes and Preferences).
bool projectBodyReferencesAsConstruction();
// Writes it; whether that changed it.
bool storeProjectBodyReferencesAsConstruction(bool on);
// The setting's key, for the settings transfer and the tests.
QString projectBodyReferencesAsConstructionKey();

} // namespace mitcad::sketch
