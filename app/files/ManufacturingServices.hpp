// SPDX-License-Identifier: MIT
// The manufacturing services MitCad sends bodies to (mitcad#2043,
// app/COMMANDS.md "Send to a manufacturing service"): one entry each, from
// which the window makes the service's command
// (files/MainWindowSendToService.cpp) and the model its Zip
// (`export_quote_package`). A further
// service is an entry in ManufacturingServices.cpp and its command's place
// in resources/layout/default.json, no new code. Plain Qt Core.
#pragma once

#include <QString>
#include <QStringList>
#include <QVector>
#include <QtGlobal>

namespace mitcad {

struct ManufacturingService {
  // How the service makes the bodies: what it takes and what goes with
  // them (the model's `process`).
  enum class Process {
    Machining,  // solids, with their drawings
    SheetMetal, // sheet-metal bodies, with their Flat Patterns too
  };

  // The command's id ("make.send_to_…" on the CNC tab, "sheet.send_to_…"
  // on Sheet Parts), its name and its tooltip, both in the catalogues'
  // context ManufacturingService.
  const char* command;
  const char* name;
  const char* tooltip;
  // The company, for the Zip's file name and the command search.
  const char* company;
  Process process;
  // The page where the user uploads the Zip and gets the quote.
  const char* quoteUrl;
  // The formats it takes that a Zip can have, by the model's names (step,
  // pdf, dxf), separated by commas; step always.
  const char* formats;
  // An upload must be smaller than this many bytes.
  qint64 maxBytes;

  // The name and the tooltip in the interface language.
  QString displayName() const;
  QString displayTooltip() const;
  QStringList formatList() const;
  // The process by the model's name: "machining", "sheet_metal".
  QString processKey() const;
};

const QVector<ManufacturingService>& manufacturingServices();

// The service whose command this is; nullptr for another command's id.
const ManufacturingService* manufacturingServiceOf(const QString& command);

} // namespace mitcad
