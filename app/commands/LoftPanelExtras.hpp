// SPDX-License-Identifier: MIT
#pragma once

// The Loft and Surface Loft panels' inputs for how a loft's sections meet
// and how it runs through them (mitcad#4669, app/COMMANDS.md "Loft matching
// points, tangent sections and section sketches"): Matching Points (a row
// per match, a point on each section in their order), Tangent Sections
// (the inner sections the loft crosses at right angles), the connection
// lines the preview reports, drawn while the panel is open, and Section
// Sketches (each section's sketch opened without leaving the panel).
// Shared by SweepCommands.cpp (Loft) and SurfaceCommands.cpp (Surface
// Loft).

#include <functional>
#include <vector>

#include <QJsonObject>
#include <QString>
#include <QVector>

#include <gp_Pnt.hxx>

#include "../framework/Command.hpp"
#include "../framework/Selection.hpp"

namespace mitcad::cmd {

// Matching Points: a list of matches, each a row of points (sketch points,
// vertices, construction points), one on every section that is not a
// point, in the sections' order; shown while `shown` says so.
InputDef loftMatchingInput(std::function<bool(const CommandState&)> shown);
// Tangent Sections: the inner sections (profiles, faces, curves on a plane)
// the loft runs through at right angles to their plane, picked among the
// loft's sections (`kinds` as the sections input takes them).
InputDef loftTangentSectionsInput(SelectFilter kinds, std::function<bool(const CommandState&)> shown);
// Section Sketches: a button per sketch of the sections, which opens it
// without leaving the panel of command `commandId` (the panel comes back
// when the sketch is finished); shown while a section is of a sketch.
InputDef loftSectionSketchesInput(const QString& commandId);

// The sketches of the sections' picks, kept for Section Sketches' buttons:
// asked again when the sections change and when the panel loads.
void noteLoftSectionSketches(CommandState& state, const CommandContext& context);

// The matches and the tangent sections into a loft's definition
// (`matching`, `inner_tangency`), each while its input is shown
// (`matching`, `tangent`); `sections` are the panel's sections in order,
// each its picks. False with `result`'s error set when a tangent section is
// not an inner section of the loft.
bool addLoftMatching(QJsonObject& def, const CommandState& state, const QVector<Selection>& sections, bool matching,
                     bool tangent, Built& result);
// An edited loft's matches and tangent sections into the panel: a match
// whose points it cannot show stays one kept pick of its row
// (keptInputItem); `sections` as addLoftMatching's.
void loadLoftMatching(const QJsonObject& feature, CommandState& state, const CommandContext& context,
                      const QVector<Selection>& sections);

// A kept pick (keptInputItem) gives way to geometry picked beside it
// (mitcad#4669): taken out of input `id` once it holds other picks too, so
// that the picks replace the input kept as saved. For an input of a list's
// rows, `list` names the list: every row's `id` is looked at.
void replaceKeptByPicks(CommandState& state, const QString& id, const QString& list = QString());
// The same as an onChange that runs `then` after it (an input's own).
std::function<void(CommandState&, const CommandContext&)>
replacingKept(const QString& id, const QString& list, std::function<void(CommandState&, const CommandContext&)> then);

// The connection lines of the preview (`preview_lines`), kept for
// loftConnectionLines (CommandDef::previewReported; true never: the lines
// change no input).
bool takeLoftConnectionLines(QJsonObject& report, CommandState& state);
// The lines drawn over the view while the panel is open (CommandDef::viewLines).
std::vector<std::vector<gp_Pnt>> loftConnectionLines(const CommandState& state, const CommandContext& context);

} // namespace mitcad::cmd
