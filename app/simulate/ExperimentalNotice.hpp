// SPDX-License-Identifier: MIT
// Simulation is experimental (the owner's order of 23.12.2026): a user is
// told so before a study is made and wherever its numbers are read
// (app/COMMANDS.md "The Simulate workspace: simulation is experimental").
// The texts, and the note rows of the panels that say them.
#pragma once

#include <QString>

namespace mitcad {
struct InputDef;
}

namespace mitcad::simulate {

// The warning of New Study, and Test Flight's, about an aircraft.
QString experimentalText();
QString experimentalAircraftText();
// The short line where results are read: the legend's, and the panels'
// whose numbers have no legend beside them.
QString experimentalLine();

// New Study's row: the warning in its highlight box.
InputDef experimentalBox();
// A panel of numbers' row: the short line, plain grey, while the model's
// answer kept in the panel's state as `answer` has results.
InputDef experimentalNote(const QString& answer);

} // namespace mitcad::simulate
