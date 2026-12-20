// SPDX-License-Identifier: MIT
// External references loaded when a DXF file opens (mitcad#5192,
// app/COMMANDS.md "2D drafting: external references loaded on opening"):
// the model's drafting_import_dxf answer counts in `xrefs` the references
// loaded from their files, those not found and those that refer back to a
// drawing holding them; the status line says the last two once, as a
// warning with their count (docs/ui-conventions.md "Messages and
// severity", as a drawing's fonts not found are said).
#pragma once

#include <QJsonObject>
#include <QString>

namespace mitcad::drawings {

// The warning of a drafting_import_dxf (or drafting_import_dwg) answer:
// how many external references were not found and how many were not
// loaded for a loop, in words; empty when every one was loaded.
QString draftXrefOpenMessage(const QJsonObject& answer);

// The log line of the same answer, for the UI tests: the counts loaded,
// not found and in a loop.
QString draftXrefOpenLog(const QString& file, const QJsonObject& answer);

} // namespace mitcad::drawings
