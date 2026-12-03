// SPDX-License-Identifier: MIT
#pragma once

// Edit Options as a tool card (mitcad#2778; app/COMMANDS.md, "Edit
// Options"): the options of an inserted component (a library part, a
// linked design, a BUILD part) in a command panel, not a modal dialog. The
// Browser's gear on the component's row and Edit Options… of its context
// menu open it (BrowserController::editOptions, which says what it is
// opened on through DocumentHost::editComponentOptions); its content is
// the EditOptionsPanel the main window puts in the panel
// (MainWindow::addComponentOptions).
//
// The preview is live: what OK keeps (`set_component_parameters`, and
// `set_occurrence_parameters` for the per-occurrence options) is applied to
// the design while the card is open (CommandDef::sketchCommand), so that
// the view shows the component's shape, placement and mount frames with
// the options shown; each change takes the last one back first. OK keeps it
// as one undo step named as before ("Change Options of Shelf board"),
// Cancel (Esc) takes it back. The card's form reads the model with the
// preview taken back (CommandSession::takeBackPreviewForRead), so that it
// compares with the component's values before the card.
//
// Logged: "Edit Options accepted: <summary>" as OK comes, "Edit Options of
// <name>: <summary>" once kept (with "Edit Options of <name>: reused
// <component>" when only this occurrence took a component that has these
// values already), "Edit Options closed without a change" otherwise.

#include <memory>

#include <QJsonObject>
#include <QPointer>

namespace mitcad {

class CommandRegistry;
class DocumentHost;
class EditOptionsPanel;

// What the card is opened on and its content while it is open.
struct EditOptionsCard {
  // {"component" (uid), "name" (as the Browser shows it), "occurrence" (the
  // occurrence's uid; empty: none), "occurrences" (how many the component
  // has), "shown_name" (the occurrence's Browser name), "library_table"
  // (the library part's table, EditOptionsPanel's), "offer_rows" (a design
  // linked with its components: its rows offered)}; empty while no card is
  // asked for.
  QJsonObject target;
  // The card's content (made with its panel, gone with it).
  QPointer<EditOptionsPanel> panel;
  // The answer of the last command the preview applied.
  QJsonObject answer;
  // The bodies' volumes as the card opened (bodyVolumes, only while
  // volumes are logged): OK logs "Body <name> (<uid>): volume a -> b mm3"
  // for each that changed, as a model command run by the window does.
  QJsonObject volumes;
};

// The command's id: not in the toolbar, started from the Browser.
inline const char* const kEditOptionsCommand = "assemble.edit_options";

void registerEditOptionsCommand(CommandRegistry& registry, DocumentHost& host, std::shared_ptr<EditOptionsCard> card);

} // namespace mitcad
