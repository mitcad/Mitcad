// SPDX-License-Identifier: MIT
#pragma once

// Which sketch curves the commands' inputs take, and what those tests read
// of the curve's sketch (app/COMMANDS.md, "Sketch curves under the
// pointer"). The view asks for each curve under the pointer or in a
// window, so what a sketch answers for all of its curves is read once for
// each state of the model (CommandContext::sketchFacts, mitcad#6628).
// Plain Qt Core, read from the model's JSON answers.

#include <optional>

#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

// Whether a feature is a 3D sketch (mitcad#1524), by the `feature` query
// without what a sketch draws (`brief`).
bool isSpatialSketch(const QString& uid, const CommandContext& context);
// The `sketch3d` query's answer for a 3D sketch; empty for anything else.
QJsonObject spatialSketchOf(const QString& uid, const CommandContext& context);
// The type of a sketch's curve ("line", "circle"), of a 2D or a 3D sketch,
// as an edited feature's inputs hold it (mitcad#6640); empty when the model
// knows no such sketch or the sketch no such curve.
QString sketchCurveType(const QString& sketch, const QString& curve, const CommandContext& context);

// --- Curves that grow walls and surfaces from their sketch's plane
// (mitcad#1550): Rib and Web, Thin Extrude's curves and the curves of
// Surface Extrude, Surface Revolve and Surface Sweep take a 3D sketch's
// curves in its sketch plane (the `sketch3d` query's `plane_curves`), as
// a 2D sketch's.

// Whether such an input takes an item: anything but a 3D sketch's curve
// out of its sketch plane or a reference curve of it.
bool planeCurveTakes(const SelectionItem& item, const CommandContext& context);
// Why a click on a 3D sketch's curve is not taken; empty when it is.
QString planeCurveRefusal(const SelectionItem& item, const CommandContext& context);

// --- Closed flat loops of a 3D sketch out of its sketch plane
// (mitcad#7383): Extrude, Revolve, Sweep and Loft take one by a click
// inside it (InputDef::spatialLoops), as a profile (SelectKind::Profile)
// named as the `spatial_profiles` query names it, and write it as a profile
// of its curves (CommandSupport.hpp, spatialLoopEntries).

// The loop a picked profile is; none for a region of a sketch plane and
// anything else. While a job computes the model, as it was last read
// (CommandContext::lastSpatialLoops): the rules that show and hide a
// panel's rows ask this at any time.
std::optional<CommandContext::SpatialLoop> spatialLoopOf(const SelectionItem& item, const CommandContext& context);
// Whether one of the items is such a loop.
bool holdsSpatialLoop(const Selection& items, const CommandContext& context);
// The loops a saved profile of curves takes, as picked profiles; none when
// it takes anything else (curves in a sketch plane or of several sketches,
// a loop that closes no more), which the panel shows as before.
std::optional<Selection> spatialLoopItems(const QJsonValue& entries, const CommandContext& context);
// planeCurveRefusal in the Profiles of those commands: a curve that bounds
// such a loop says to click inside it.
QString profileCurveRefusal(const SelectionItem& item, const CommandContext& context);

// Whether a path input takes an item: a 3D sketch's curve only when it can
// be a path piece, a whole 3D sketch only when it is one route, a feature
// only when it is an Intersection Curve's curve; anything else as it is.
bool spatialPathTakes(const SelectionItem& item, const CommandContext& context);

// Whether a sketch curve bounds none of its sketch's profiles: no region
// key of the model's `profiles` query for the sketch names it. False when
// the model cannot say (the click then picks nothing, and the refused hint
// says what to do), and for a text, whose glyphs bound its letters.
bool boundsNoProfile(const SelectionItem& item, const CommandContext& context);
// Whether Extrude's Profiles take a sketch curve while Type is Extrude
// (mitcad#2594): one that walls can grow from and that bounds no profile.
bool openCurveTakes(const SelectionItem& item, const CommandContext& context);
// Whether a curve of a 2D sketch has an end that meets nothing (mitcad#8067:
// the note about an open curve clicked beside profiles), as Open Ends in the
// Sketch Palette marks it. False for a 3D sketch's and when the model cannot
// say.
bool hasOpenEnd(const SelectionItem& item, const CommandContext& context);

} // namespace mitcad::cmd
