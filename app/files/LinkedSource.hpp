// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QString>

#include "../browser/DocumentSnapshot.hpp"
#include "../framework/Selection.hpp"

namespace mitcad {

// Linked component editing started from the Browser and from the notice of
// a refused edit (mitcad#3617, app/COMMANDS.md "Linked component editing
// from the Browser"): which linked design a row or a refusal stands for,
// and which of its source commands (Edit in Place, Open Linked Design) are
// offered. Read from the snapshot and the window's state only: no file or
// network is read before a command is chosen, and the command checks its
// file, lock and session again when it runs.

// The linked design that owns `component` (a uid): the component itself
// when it is linked from another file (not a library part), the linked
// design it is part of when it belongs to a design linked with its
// components (`linkedIn`, mitcad#2209), else empty.
QString linkedSourceOwner(const DocumentSnapshot& snapshot, const QString& component);

// The linked design a refusal names (LinkedRefusal: the owner's name and the
// link's path): the one linked design, not a library part, with that name
// and that path; empty when none has or several have them, so that an
// ambiguous refusal (two occurrences' components named alike from one file)
// offers no edit.
QString linkedRefusalOwner(const DocumentSnapshot& snapshot, const QString& owner, const QString& path);

// The component inside the linked design `owner` (a uid) that a refusal
// names by `part` (LinkedRefusal::part, mitcad#3894): the one component
// named so whose `linkedIn` is `owner`; empty when none or several are, so
// that Edit in Place then edits the linked design without guessing which
// of its components to make active.
QString linkedRefusalPart(const DocumentSnapshot& snapshot, const QString& owner, const QString& part);

// The source commands offered for a linked design `owner` (a uid from
// linkedSourceOwner or linkedRefusalOwner).
struct LinkedSourceCommands {
  bool open = false;        // Open Linked Design: a separate tab
  bool editInPlace = false; // Edit in Place: inside this design
};
// Nothing for an owner that is not a linked design (none, a library part,
// gone from the snapshot); Open Linked Design unless its link is a MitCad
// Cloud file the user cannot read (`withoutAccess` of the link's path,
// mitcad#1957); Edit in Place with it unless the window is read-only
// (`readOnly`).
LinkedSourceCommands linkedSourceCommands(const DocumentSnapshot& snapshot, const QString& owner, bool readOnly,
                                          const std::function<bool(const QString&)>& withoutAccess);

// Open Linked Design's target, decided here alone for the command
// (assemble.open_linked_design, mitcad#6574), the view's context menu and
// the Browser row's.

// The component (a uid) a selection stands for: the one component selected,
// or the component of the one body, face, edge or vertex selected; empty
// for nothing, several items or any other item.
QString selectedComponent(const DocumentSnapshot& snapshot, const Selection& selection);

// The linked design (a uid) Open Linked Design is offered for `component`
// by: its linkedSourceOwner where linkedSourceCommands offers to open it,
// else empty. The design opened is the one that owns the component, which
// that one may link in turn: found when it is chosen, from the files
// (MainWindow::openLinkedDesign, mitcad#7205).
QString linkedDesignToOpen(const DocumentSnapshot& snapshot, const QString& component,
                           const std::function<bool(const QString&)>& withoutAccess);

} // namespace mitcad
