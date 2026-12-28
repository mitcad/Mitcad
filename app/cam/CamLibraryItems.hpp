// SPDX-License-Identifier: MIT
#pragma once

// The CNC libraries' items as the CNC Libraries window and the pickers list
// them (mitcad#7226): machines, tool libraries and tool cribs, holders,
// fixtures and templates, each where it lives, as the print managers'
// items (print/PrintLibrary.hpp's LibraryItem): This design's copies, This
// project's, My library's and the built-in ones.

#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../print/PrintLibrary.hpp"
#include "CamMachinesDialog.hpp"

namespace mitcad::camlibrary {

// An item's kind: `machine`, `crib`, `tool_library`, `holder`, `fixture` or
// `template`; the commands' (`cam_item_copy`) is commandKind's.
QString commandKind(const LibraryItem& item);

// The items of a tab in the places' order, each place's by name; the hidden
// built-ins marked. `project` in the host's place.
QVector<LibraryItem> machines(const CamMachinesDialog::Host& host);
// The tool libraries (group Tool Libraries) and the machines' tools (group
// Tool Cribs) of each place, and the design's machines' tools.
QVector<LibraryItem> tools(const CamMachinesDialog::Host& host);
QVector<LibraryItem> holders(const CamMachinesDialog::Host& host);
QVector<LibraryItem> fixtures(const CamMachinesDialog::Host& host);
QVector<LibraryItem> templates(const CamMachinesDialog::Host& host);

// The places of a tab: This design with a design (`design`: the tab has
// copies of a design's), This project in one, My library, Built-in where
// MitCad has some.
QStringList placesOf(const CamMachinesDialog::Host& host, bool design, bool builtIn);

// A query with the host's project; an empty object (logged) when refused.
QJsonObject ask(const CamMachinesDialog::Host& host, QJsonObject query);

// Who uses a library's item (`cam_item_uses`), in words.
QStringList usesOf(const CamMachinesDialog::Host& host, const LibraryItem& item);

} // namespace mitcad::camlibrary
