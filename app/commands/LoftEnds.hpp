// SPDX-License-Identifier: MIT
#pragma once

// An edited loft's ends keep what the Loft and Surface Loft panels do not
// show (mitcad#2885, app/COMMANDS.md "Loft"): an end's keys other than its
// condition, Takeoff Angle, Takeoff Weight and Face (the `.f3d` import's
// `"fit": "quarters"` of a Direction end, mitcad#2794) stay in the edited
// definition while the end keeps its condition; a new loft has none.

#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QVector>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

// Keeps an edited loft's end (`start_condition` or `end_condition`, its
// definition's object; empty for a free end) in the state for
// `addKeptLoftEnd`.
void keepLoftEnd(CommandState& state, const QString& endKey, const QJsonObject& end);

// Adds to `end`, the panel's end of that key, the kept end's keys the panel
// does not write, when the end's condition (`type`) is the kept end's;
// nothing when the condition changed or nothing was kept.
void addKeptLoftEnd(QJsonObject& end, const CommandState& state, const QString& endKey);

// The conditions the first (`last`: the last) of the input "sections"
// takes, as (value, label) pairs: a direction at a sketch profile or sketch
// curves, tangent and smooth at a face, a sharp or rounded tip at a point;
// at right angles to a face at all but a point (Perpendicular to Face,
// mitcad#2345); at a chain of a body's edges free, tangent to a face
// (Tangent to Face, mitcad#4438, the value `tangent`) or at right angles
// to one (mitcad#3822, GitHub #1321: Point Sharp and Point Tangent were
// offered there). No sections: a profile's.
const QVector<QPair<QString, QString>>& loftEndChoices(const CommandState& state, bool last);

// Whether an end of the condition `condition` takes a Face: Perpendicular
// to Face anywhere, and Tangent to Face at a chain of a body's edges (the
// first, or with `last` the last, of the input "sections" an edge;
// mitcad#4438). A face section's Tangent continues the faces next to it
// and takes none.
bool loftEndTakesFace(const CommandState& state, bool last, const QString& condition);

// An end whose chosen condition (`start_condition`, `end_condition`) its
// section does not take, the sections changed or selected before the
// command, is Free again where the section takes Free (mitcad#3822); at a
// point, which has no Free, a condition it does not take is Point Sharp
// (mitcad#4290: a sharp tip is left out of the definition as Free is, so a
// loaded loft has none). For Surface Loft's Sections onChange, its
// selection made before the command and its load.
void settleLoftEnds(CommandState& state);

} // namespace mitcad::cmd
