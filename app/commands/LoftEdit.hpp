// SPDX-License-Identifier: MIT
#pragma once

// Saved Loft and Surface Loft features edited in their panels (mitcad#4625,
// GitHub mitcad/Mitcad#1608, app/COMMANDS.md "Editing saved lofts"): what an
// edited loft keeps of its saved inputs that the panels' shared controls do
// not hold, and the input that still blocks an edit, in words for the
// notice. Plain Qt Core: read by SweepCommands.cpp (Loft),
// SurfaceCommands.cpp (Surface Loft) and the unit test loft_edit.

#include <functional>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QVector>

#include "../framework/Selection.hpp"

namespace mitcad::cmd {

// The panel that edits a loft: Loft (a solid, its sections the Profiles) or
// Surface Loft (`"surface": true`, its Sections).
enum class LoftPanel { Solid, Surface };

// --- Each path's own chain flag and direction
//
// A panel has one Chain Selection for every rail (Surface Loft's for its
// sections of sketch curves too). A saved loft's rails and sections may
// each have their own flag (an imported or a scripted loft). An edited
// loft's paths keep the flag they were saved with, and a planar sketch path
// its `reversed`, while their picks stay as loaded and Chain Selection is
// left as it loaded; a path picked anew, and every path once Chain
// Selection is changed, take the panel's. `kept` is a state object of the
// panel (CommandState::object), empty for a new loft.

// Records in `kept` the path whose picks are `picks`, saved as `path` (a
// rail, a centre line or a section of sketch curves: its `chain` and
// `reversed`).
void keepPathFlags(QJsonObject& kept, const Selection& picks, const QJsonValue& path);
// Records the Chain Selection the panel loaded with.
void keepPanelChain(QJsonObject& kept, bool chain);
// The chain flag the path of `picks` is written with: its saved one while
// its picks and the panel's Chain Selection (`panelChain`) are as loaded,
// else `panelChain`.
bool pathChainFlag(const QJsonObject& kept, const Selection& picks, bool panelChain);
// The same for a path that no Chain Selection holds (a centre line): its
// saved flag while its picks are as loaded, else unchained.
bool pathSavedChain(const QJsonObject& kept, const Selection& picks);
// Adds `"reversed": true` to `path`, a written planar sketch path (an
// object with `sketch`), when the path of `picks` was saved reversed and
// its picks are as loaded. A 3D sketch's path keeps its direction by its
// own means (keepPathDirection).
void addKeptReversed(QJsonValue& path, const QJsonObject& kept, const Selection& picks);

// --- Section boundaries
//
// The panels make sections of their picks: sketch curves on one plane
// picked one after another are one section (Loft), curves or edges that
// meet are one (Surface Loft). Two saved sections next to each other could
// thus become one. An edited loft keeps each saved section whole while its
// picks stay together in their order; picks added after it are grouped
// with it as a new loft groups them, so curves added to a section join it.

// The keys of the saved sections' picks, for keptSectionGroups.
QJsonArray sectionGroupKeys(const QVector<Selection>& groups);
// The sections of `picks`: each saved section (`kept`, sectionGroupKeys)
// found whole in order starts a section, and the picks up to the next one
// are grouped by `group` with it, as are picks before the first; a saved
// section without picks added after it is one section as it was.
QVector<Selection> keptSectionGroups(const Selection& picks, const QJsonArray& kept,
                                     const std::function<QVector<Selection>(const Selection&)>& group);

// --- The input that blocks an edit

// Whether a panel's controls can show each kind of a saved loft's inputs;
// an unset check takes every input.
struct LoftInputChecks {
  // A section of `sections`.
  std::function<bool(const QJsonObject&)> section;
  // A rail of `rails`.
  std::function<bool(const QJsonValue&)> rail;
  // The `centerline`.
  std::function<bool(const QJsonValue&)> centerline;
};

// Whether the loft is the panel's: Loft edits solids, Surface Loft surfaces
// (mitcad#455).
bool loftPanelEdits(const QJsonObject& feature, LoftPanel panel);

// The first saved input the panel cannot show, in words for the notice
// that keeps Edit Parameters offered (CommandDef::editRefusal), such as
// "Rail 2 is a path of fixed geometry, which the panel cannot pick.";
// empty when the panel shows them all. Sections first, then the rails and
// the centre line, numbered as the panel lists them.
QString loftEditBlocker(const QJsonObject& feature, LoftPanel panel, const LoftInputChecks& checks);

// --- Inputs the panel cannot show, kept as saved (mitcad#4669)
//
// Since mitcad#4669 such an input no longer blocks the edit: it is listed
// in its control as a kept pick (keptInputItem, framework/Selection.hpp),
// "Fixed path, kept as saved", which the user keeps, removes, or replaces
// by picking new geometry; the loft is written with it as saved while it
// stays alone in its input. Editing the loft never drops it silently.

// What a saved section the panel cannot show is, for its kept pick's
// words: "fixed_point" (a point given as coordinates, or one the panel
// cannot pick), "profile_curves", "curves" (sketch curves or a chain of
// edges), else "section".
QString keptSectionWhat(const QJsonObject& section);
// What a saved rail or centre line the panel cannot show is: "fixed_path"
// (a line, a helix, fixed curves), else "curves".
QString keptPathWhat(const QJsonValue& path);
// The kept pick of a saved section the panel cannot show.
SelectionItem keptSection(const QJsonObject& section);
// The kept pick of a saved rail or centre line the panel cannot show.
SelectionItem keptPath(const QJsonValue& path);
// The saved value of a path input's picks while they are its kept pick
// alone; undefined while they hold picks of geometry (which replace it) or
// nothing.
QJsonValue keptAlone(const Selection& picks);
// The picks without kept ones: what a path written from picks takes once
// new geometry is picked beside the kept pick.
Selection withoutKept(const Selection& picks);

} // namespace mitcad::cmd
