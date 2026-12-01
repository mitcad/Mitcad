// SPDX-License-Identifier: MIT
#pragma once

// An edited loft's ends keep what the Loft and Surface Loft panels do not
// show (mitcad#2885, app/COMMANDS.md "Loft"): an end's keys other than its
// condition, Takeoff Angle, Takeoff Weight and Face (the `.f3d` import's
// `"fit": "quarters"` of a Direction end, mitcad#2794) stay in the edited
// definition while the end keeps its condition; a new loft has none.

#include <QJsonObject>
#include <QString>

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

} // namespace mitcad::cmd
