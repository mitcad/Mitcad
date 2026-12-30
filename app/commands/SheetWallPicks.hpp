// SPDX-License-Identifier: MIT
#pragma once

// Which faces and edges the sheet metal commands take as a wall of a sheet
// (Flange, Hem, Contour Flange and the others), also a wall an Extrude cut
// into the sheet or the side of what it joined, which carries that
// feature's own name until a sheet feature builds the body again
// (mitcad#7820, app/command-notes/sheet-wall-picks.md). Plain Qt Core, read
// from the model's JSON answers.

#include <functional>

#include <QJsonArray>
#include <QJsonObject>

#include "../framework/Command.hpp"
#include "../framework/Selection.hpp"

namespace mitcad::cmd {

// The test of an input that takes walls: a side face of a flat face of a
// sheet, or an edge on one. A wall with the sheet's own name is told by it;
// any other face or edge the model is asked about (`sheet_reference`,
// `flat_face`), once for each while the model stays the same, as the view
// asks for everything under the pointer.
std::function<bool(const SelectionItem&)> takesSheetWalls(const CommandContext& context);

// Every boundary the model's answer for a picked wall (`sheet_reference`)
// stands for, in order: several where the body has one edge along a side
// the sheet keeps in pieces, else the one.
QJsonArray wallBoundaries(const QJsonObject& pick);

} // namespace mitcad::cmd
