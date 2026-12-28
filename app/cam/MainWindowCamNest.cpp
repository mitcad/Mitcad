// SPDX-License-Identifier: MIT
// CNC › Setup › Nest Parts… and Export Nest PDF… (mitcad#3362, GitHub
// mitcad/Mitcad#1127, app/command-notes/sheet-cutting.md): the design's parts
// laid out on stock sheets for a router by the model's `nest_parts`, each
// sheet a milling setup of its own, and the job's PDF with a page per
// sheet (`export_nest_pdf`).

#include "../MainWindow.hpp"

#include <exception>
#include <optional>

#include <QDir>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QStringList>
#include <QtLogging>

#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/SheetStockFields.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "NestPartsDialog.hpp"

namespace mitcad {

void MainWindow::registerCamNestCommands() {
  CommandDef nest;
  nest.id = QStringLiteral("make.cam_nest_parts");
  nest.name = tr("Nest Parts…");
  nest.icon = QStringLiteral("cell-grid");
  nest.tooltip = tr("Lays components out on stock sheets for the router, a setup per sheet");
  nest.keywords = {QStringLiteral("nest"),  QStringLiteral("nesting"), QStringLiteral("cnc"),
                   QStringLiteral("router"), QStringLiteral("sheet"),  QStringLiteral("plywood"),
                   QStringLiteral("grain"), QStringLiteral("offcut"), QStringLiteral("woodworking")};
  nest.kind = CommandDef::Kind::Action;
  nest.mode = CommandDef::Mode::Model;
  nest.run = [this] { nestParts(); };
  m_registry->add(nest);

  CommandDef pdf;
  pdf.id = QStringLiteral("make.cam_nest_pdf");
  pdf.name = tr("Export Nest PDF…");
  pdf.icon = QStringLiteral("drawing-parts-list");
  pdf.tooltip = tr("Writes a nest's sheets as one PDF, a page per sheet with every component named");
  pdf.keywords = {QStringLiteral("nest"), QStringLiteral("pdf"),   QStringLiteral("sheet"),
                  QStringLiteral("label"), QStringLiteral("print"), QStringLiteral("cnc")};
  pdf.kind = CommandDef::Kind::Action;
  pdf.mode = CommandDef::Mode::Model;
  pdf.run = [this] { exportNestPdf(); };
  m_registry->add(pdf);
}

void MainWindow::nestParts(const QJsonObject& edited) {
  if (m_mode != Mode::Idle || !canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  QList<cam::NestPartRow> parts;
  QList<sheetstock::Offcut> offcuts;
  try {
    for (const QJsonValue& value : query({{QStringLiteral("query"), QStringLiteral("instances")}}).toArray()) {
      const QJsonObject instance = value.toObject();
      QStringList path;
      for (const QJsonValue& step : instance.value(QStringLiteral("path")).toArray()) {
        path << step.toVariant().toString();
      }
      const QString occurrence = instance.value(QStringLiteral("occurrence")).toString();
      const QString name = instance.value(QStringLiteral("name")).toString();
      parts.append({instance.value(QStringLiteral("body")).toString(), path.join(QLatin1Char('/')),
                    occurrence.isEmpty() ? name : QStringLiteral("%1 / %2").arg(occurrence, name),
                    instance.value(QStringLiteral("reference")).toBool()});
    }
    offcuts = sheetstock::offcutsOf(query({{QStringLiteral("query"), QStringLiteral("profiles")}}).toArray());
  } catch (const std::exception& e) {
    showError(mitcad::modelMessage(QString::fromUtf8(e.what())));
    return;
  }
  if (parts.isEmpty()) {
    showError(tr("The design has no body to nest."));
    return;
  }
  QStringList selected;
  for (const QJsonValue& body : selectedModelBodies()) {
    if (body.isObject()) {
      const QJsonObject placed = body.toObject();
      selected << placed.value(QStringLiteral("body")).toString() + QLatin1Char('|') +
                      placed.value(QStringLiteral("occurrence")).toString();
    } else {
      selected << body.toString() + QLatin1Char('|');
    }
  }
  QList<cam::NestTemplate> templates;
  for (const QJsonValue& value : m_snapshot.camSetups) {
    const QJsonObject setup = value.toObject();
    if (setup.value(QStringLiteral("nest")).isObject() || setup.value(QStringLiteral("lathe")).isObject()) {
      continue;
    }
    templates.append({setup.value(QStringLiteral("id")).toInt(), setup.value(QStringLiteral("name")).toString()});
  }
  const std::optional<cam::NestPartsChoice> choice =
      cam::askNestParts(this, parts, selected, offcuts, templates, lengthUnit(), edited);
  if (!choice) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("nest_parts")},
                      {QStringLiteral("parts"), choice->parts},
                      {QStringLiteral("stocks"), choice->stocks},
                      {QStringLiteral("spacing"), choice->spacing},
                      {QStringLiteral("edge"), choice->edge}};
  if (!edited.isEmpty()) {
    command.insert(QStringLiteral("nest"), edited.value(QStringLiteral("id")));
    command.insert(QStringLiteral("thickness"), choice->thickness);
  } else if (!choice->thickness.isNull()) {
    command.insert(QStringLiteral("thickness"), choice->thickness);
  }
  if (choice->templateSetup > 0) {
    command.insert(QStringLiteral("template"), choice->templateSetup);
  }
  runNestParts(command, choice->copies);
}

void MainWindow::nestPartsOf(int setup, bool again) {
  const int id = m_snapshot.camSetup(setup)
                     .value(QStringLiteral("nest"))
                     .toObject()
                     .value(QStringLiteral("nest"))
                     .toInt();
  QJsonObject nest;
  try {
    for (const QJsonValue& value : queryObject({{QStringLiteral("query"), QStringLiteral("cam_nests")}})
                                       .value(QStringLiteral("nests"))
                                       .toArray()) {
      if (value.toObject().value(QStringLiteral("id")).toInt() == id) {
        nest = value.toObject();
      }
    }
  } catch (const std::exception& e) {
    showError(mitcad::modelMessage(QString::fromUtf8(e.what())));
    return;
  }
  if (nest.isEmpty()) {
    return;
  }
  if (!again) {
    nestParts(nest);
    return;
  }
  if (m_mode != Mode::Idle || !canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  int copies = 0;
  for (const QJsonValue& part : nest.value(QStringLiteral("parts")).toArray()) {
    copies += part.toObject().value(QStringLiteral("count")).toInt(1);
  }
  runNestParts({{QStringLiteral("cmd"), QStringLiteral("nest_parts")}, {QStringLiteral("nest"), id}}, copies);
}

void MainWindow::runNestParts(const QJsonObject& command, int asked) {
  // Through runModelCommand, which refreshes the window after it: the new
  // setups in the Browser, the CAM states and the copies in the view
  // (mitcad#3698).
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    if (!m_lastCancelled) {
      showError(mitcad::modelMessage(m_lastError));
    }
    return;
  }
  // The sheets as Nest Flat Patterns tells them: each with how much of it
  // the parts cover.
  QJsonArray used;
  const QJsonArray names = result.value(QStringLiteral("sheets")).toArray();
  const QJsonArray shares = result.value(QStringLiteral("used")).toArray();
  for (int i = 0; i < names.size(); ++i) {
    used.append(QJsonObject{{QStringLiteral("name"), names.at(i)}, {QStringLiteral("used"), shares.at(i)}});
  }
  const int sheets = static_cast<int>(names.size());
  const int copies = result.value(QStringLiteral("copies")).toInt();
  const QJsonArray warnings = result.value(QStringLiteral("warnings")).toArray();
  qInfo().noquote() << QStringLiteral("Nest Parts: %1 of %2 copies on %3 sheet(s), %4 issue(s)")
                           .arg(copies)
                           .arg(asked)
                           .arg(sheets)
                           .arg(warnings.size());
  const QJsonArray setups = result.value(QStringLiteral("setups")).toArray();
  if (!setups.isEmpty()) {
    m_camCurrentSetup = setups.first().toInt();
  }
  if (warnings.isEmpty()) {
    showHint(tr("Components nested: %1, on %2, each with a setup of its own: %3.")
                 .arg(copies)
                 .arg(tr("%n sheet(s)", nullptr, sheets), sheetstock::sheetsUsed(used)));
    return;
  }
  QStringList lines;
  for (const QJsonValue& warning : warnings) {
    lines << mitcad::modelMessage(warning.toString());
  }
  sheetWarning(this, tr("Nest Parts"),
               tr("%n sheet(s) used; components nested: %1. Not nested:\n%2", nullptr, sheets)
                   .arg(copies)
                   .arg(lines.join(QLatin1Char('\n'))));
}

void MainWindow::exportNestPdf() {
  QJsonArray nests;
  try {
    nests = queryObject({{QStringLiteral("query"), QStringLiteral("cam_nests")}})
                .value(QStringLiteral("nests"))
                .toArray();
  } catch (const std::exception& e) {
    showError(mitcad::modelMessage(QString::fromUtf8(e.what())));
    return;
  }
  if (nests.isEmpty()) {
    showError(tr("The design has no nest: lay its components out with Nest Parts… first."));
    return;
  }
  QJsonObject nest = nests.first().toObject();
  if (nests.size() > 1) {
    QStringList names;
    for (const QJsonValue& value : nests) {
      names << value.toObject().value(QStringLiteral("name")).toString();
    }
    bool accepted = false;
    const QString chosen = dialogItem(this, tr("Export Nest PDF"), tr("Nest:"), names, 0, &accepted);
    if (!accepted) {
      return;
    }
    nest = nests.at(names.indexOf(chosen)).toObject();
  }
  const QString name = nest.value(QStringLiteral("name")).toString();
  const QString suggested = QDir(dialogFolder(DialogGroup::Export)).filePath(name + QStringLiteral(".pdf"));
  const QString path =
      dialogSaveFileName(this, tr("Export Nest PDF"), suggested, tr("PDF document (*.pdf)"));
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  QJsonObject result;
  if (!runCommand({{QStringLiteral("cmd"), QStringLiteral("export_nest_pdf")},
                   {QStringLiteral("nest"), nest.value(QStringLiteral("id")).toInt()},
                   {QStringLiteral("path"), path}},
                  &result)) {
    sheetWarning(this, tr("Export Nest PDF"), tr("Could not export:\n%1").arg(mitcad::modelMessage(m_lastError)));
    qInfo().noquote() << QStringLiteral("Export of the nest %1 refused: %2").arg(name, logname::text(m_lastError));
    return;
  }
  const int pages = result.value(QStringLiteral("pages")).toInt();
  qInfo().noquote() << QStringLiteral("Exported %1: nest %2, %3 page(s), %4 part(s)")
                           .arg(path, name)
                           .arg(pages)
                           .arg(result.value(QStringLiteral("copies")).toInt());
  showHint(tr("Exported %n sheet(s) of %1 to %2.", nullptr, pages).arg(name, QDir::toNativeSeparators(path)));
}

} // namespace mitcad
