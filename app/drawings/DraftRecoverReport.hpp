// SPDX-License-Identifier: MIT
// Recover of a damaged DXF or DWG file (mitcad#5229, app/COMMANDS.md "2D
// drafting: Recover of a damaged drawing file"): File › Open of a .dxf or
// .dwg that the reader refuses offers Recover, and Recover typed on the
// drafting command line asks for such a file; either reads it with the
// model's `recover` (drafting_import_dxf, or drafting_import_dwg in the
// import process) into a new design, never written over the file. The
// answer's `recovered` counts the repairs by kind and Audit's fixes; the
// status line says them in words (docs/ui-conventions.md "Messages and
// severity"), where each fault was goes to the log only. Plain Qt Core,
// read by the unit test draft_recover_report.
#pragma once

#include <QJsonObject>
#include <QString>

namespace mitcad::drawings {

// Whether Recover can read a file: a .dxf or .dwg file, by its extension.
bool isDraftRecoverable(const QString& path);

// The next open of `path` reads it with Recover (markDraftRecover), taken
// once by the open (takeDraftRecover: whether it was marked; the mark goes).
void markDraftRecover(const QString& path);
bool takeDraftRecover(const QString& path);

// The status line's words of an answer's `recovered`: the entities read of
// `file`, each repair with its count and Audit's fixes; no handles, lines
// or places.
QString draftRecoverMessage(const QString& file, const QJsonObject& recovered);

// The log line of the same, for the UI tests and the agents: the model's
// summary in English ("Recovered plan.dxf: Recovered 2 entities: …").
QString draftRecoverLog(const QString& file, const QJsonObject& recovered);

} // namespace mitcad::drawings
