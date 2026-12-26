// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

namespace mitcad {

class DocumentHost;

// A board that Bend Board bent, switched between its flat and its bent
// shape (the model's `switch_board` and `board_states`,
// core/model-api/src/reference/manufacturing.md, "Flatten Board and Bend
// Again"): Flatten Board and Bend Again of the Solid tab's Modify group and
// of a board's menus, and the click on its Flat or Bent in the Browser. A
// shape is the model's word for it, "flat" or "bent".

// The shape a board of the shape `shape` is switched to.
QString otherBoardShape(const QString& shape);

// The command that gives a board the shape `to`: its name and its icon.
QString boardSwitchName(const QString& to);
QString boardSwitchIcon(const QString& to);

// Why neither command runs on several boards at once.
QString oneBoardOnlyReason();

// Gives the board `body` the shape `to`, one undo step. The model decides
// whether that adds a step to the timeline or takes the board's last switch
// away; which it was is logged ("Board Body1: flat (added FlattenBoard1)").
// False, with the model's reason shown, when it refuses: nothing changed.
bool switchBoard(DocumentHost& host, const QString& body, const QString& to);

} // namespace mitcad
