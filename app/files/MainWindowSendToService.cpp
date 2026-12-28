// SPDX-License-Identifier: MIT
// Send to a manufacturing service (mitcad#2043, app/COMMANDS.md "Send to a
// manufacturing service"): a command per entry of ManufacturingServices.cpp.
// The selected bodies go into one Zip where the user says (beside the design
// unless changed), written by the model's `export_quote_package`: a STEP
// file of each, its drawings as PDF and, for sheet metal, its Flat Pattern
// as DXF. Then the file manager shows the Zip and the browser opens the
// service's quote page, where the user drops it. MitCad sends nothing
// itself, and the design does not change.
#include "../MainWindow.hpp"

#include <exception>
#include <utility>

#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QMessageBox>
#include <QStringList>
#include <QUrl>
#include <QtLogging>

#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ShowFile.hpp"
#include "../framework/UserText.hpp"
#include "../report/ReportCenter.hpp"
#include "LeftOutWings.hpp"
#include "ManufacturingServices.hpp"
#include "Print3d.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

void MainWindow::registerSendToServiceCommands() {
  for (const ManufacturingService& service : manufacturingServices()) {
    // The table lives as long as the program.
    const ManufacturingService* to = &service;
    const bool sheets = service.process == ManufacturingService::Process::SheetMetal;
    CommandDef def;
    def.id = QString::fromLatin1(service.command);
    def.name = service.displayName();
    def.icon = QStringLiteral("export");
    def.tooltip = service.displayTooltip();
    def.keywords = {QString::fromLatin1(service.company).toLower(), QStringLiteral("quote"),
                    QStringLiteral("order"),                        QStringLiteral("manufacture"),
                    QStringLiteral("online"),                       QStringLiteral("step"),
                    QStringLiteral("zip")};
    if (sheets) {
      def.keywords << QStringLiteral("sheet metal") << QStringLiteral("laser") << QStringLiteral("bending");
    } else {
      def.keywords << QStringLiteral("cnc") << QStringLiteral("machining") << QStringLiteral("milling");
    }
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Model;
    def.run = [this, to] { sendToService(*to); };
    def.enabled = [this, sheets] { return sheets ? !sheetBodyUids().isEmpty() : !m_snapshot.bodies.isEmpty(); };
    def.disabledReason = [sheets] {
      return sheets ? tr("the design has no sheet-metal body") : tr("the design has no bodies");
    };
    m_registry->add(def);
  }
}

QStringList MainWindow::sheetBodyUids() const {
  QStringList uids;
  try {
    for (const QJsonValue& value : queryArray(QStringLiteral("sheet_bodies"))) {
      uids << value.toObject().value(QStringLiteral("body")).toString();
    }
  } catch (const std::exception&) {
  }
  return uids;
}

QStringList MainWindow::bodiesForService(const ManufacturingService& service, QStringList* leftOut) const {
  QStringList bodies;
  for (const SelectionItem& item : m_selection) {
    const bool ofBody = item.kind == SelectKind::Body || item.kind == SelectKind::Face ||
                        item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
    if (ofBody && !item.owner.isEmpty() && !bodies.contains(item.owner)) {
      bodies << item.owner;
    }
  }
  if (!bodies.isEmpty()) {
    return bodies;
  }
  // Nothing selected: the only body there is to send, not counting a wing
  // that is only its structure's reference (mitcad#7196).
  QStringList all;
  if (service.process == ManufacturingService::Process::SheetMetal) {
    all = sheetBodyUids();
  } else {
    for (const DocumentSnapshot::Body& body : std::as_const(m_snapshot.bodies)) {
      if (!body.reference) {
        all << body.uid;
      }
    }
    if (all.size() == 1) {
      try {
        *leftOut = leftOutWings(queryArray(QStringLiteral("bodies")));
      } catch (const std::exception& e) {
        qWarning().noquote() << QStringLiteral("The bodies could not be read: %1")
                                    .arg(logname::text(QString::fromUtf8(e.what())));
      }
    }
  }
  return all.size() == 1 ? all : QStringList();
}

void MainWindow::sendToService(const ManufacturingService& service) {
  QString title = service.displayName();
  title.remove(QChar(0x2026));
  QStringList leftOut;
  const QStringList bodies = bodiesForService(service, &leftOut);
  if (bodies.isEmpty()) {
    qInfo().noquote() << QStringLiteral("%1: no body selected").arg(QLatin1String(service.command));
    showHint(service.process == ManufacturingService::Process::SheetMetal
                 ? tr("%1: select a sheet-metal body first.").arg(title)
                 : tr("%1: select a body first.").arg(title));
    return;
  }

  // Beside the design; the exports' folder while it has no file. Named
  // after the design, and the body when it is one: "Vise - Jaw - JLCCNC.zip".
  const QString design = QFileInfo(documentName()).completeBaseName();
  const QString base = bodies.size() == 1 ? designBodyFileBase(m_filePath, bodyName(bodies.first()))
                                          : safeFileName(design);
  const QString folder =
      m_filePath.isEmpty() ? dialogFolder(DialogGroup::Export) : QFileInfo(m_filePath).absolutePath();
  const QString suggested =
      QDir(folder).filePath(QStringLiteral("%1 - %2.zip").arg(base, QLatin1String(service.company)));
  qInfo().noquote() << QStringLiteral("%1 suggests %2").arg(QLatin1String(service.command), suggested);
  QString path = dialogSaveFileName(this, title, suggested, tr("Zip files (*.zip)"));
  if (path.isEmpty()) {
    return;
  }
  if (QFileInfo(path).suffix().compare(QLatin1String("zip"), Qt::CaseInsensitive) != 0) {
    path += QStringLiteral(".zip");
    // The dialog asked about the name as typed, not about this one.
    if (QFileInfo::exists(path) &&
        sheetQuestion(this, title, tr("%1 already exists. Replace it?").arg(QDir::toNativeSeparators(path)),
                      QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel) != QMessageBox::Yes) {
      return;
    }
  }

  QJsonObject result;
  if (!runCommand({{QStringLiteral("cmd"), QStringLiteral("export_quote_package")},
                   {QStringLiteral("path"), path},
                   {QStringLiteral("bodies"), QJsonArray::fromStringList(bodies)},
                   {QStringLiteral("process"), service.processKey()},
                   {QStringLiteral("formats"), QJsonArray::fromStringList(service.formatList())},
                   {QStringLiteral("max_bytes"), service.maxBytes},
                   {QStringLiteral("title"), design}},
                  &result)) {
    // runCommand has shown why; with the body it is about, the message
    // marks it in the view while the pointer is over it.
    qInfo().noquote() << QStringLiteral("%1 refused: %2")
                             .arg(QLatin1String(service.command), logname::text(m_lastError));
    const QJsonArray places = userPlaces(m_lastModelError);
    if (!places.isEmpty()) {
      showPlacedStatus(m_lastError, NoticeLevel::Error, places);
    }
    return;
  }
  QStringList files;
  for (const QJsonValue& file : result.value(QStringLiteral("files")).toArray()) {
    files << file.toObject().value(QStringLiteral("name")).toString();
  }
  qInfo().noquote() << QStringLiteral("%1 wrote %2: %3")
                           .arg(QLatin1String(service.command), path, logname::file(files).join(QStringLiteral(" | ")));
  // The file manager first, so that the browser comes up over it.
  showFileInManager(path);
  openExternalUrl(QUrl(QString::fromLatin1(service.quoteUrl)));
  const QString wrote = tr("Wrote %1. Drop it on the upload area of the quote page in your browser.")
                            .arg(QDir::toNativeSeparators(path));
  showStatus((QStringList{wrote} + leftOut).join(QLatin1Char(' ')),
             leftOut.isEmpty() ? NoticeLevel::Success : NoticeLevel::Warning);
}

} // namespace mitcad
