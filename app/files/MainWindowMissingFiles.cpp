// SPDX-License-Identifier: MIT
// Locate Missing File… (mitcad#2658, app/COMMANDS.md "Missing files of an
// assembly"): the empty component an .iam import made for a file it did not
// find (the components query's `missing_file`) filled from a file the user
// chooses now, which may have another name: the model's
// locate_missing_file imports it into the component as the import would
// have (its parts with their design history as Import Assembly chose
// last), its occurrences keeping their placements, as one undo step.
#include "../MainWindow.hpp"

#include <utility>

#include <QFileInfo>
#include <QJsonObject>
#include <QRegularExpression>
#include <QScopedValueRollback>
#include <QSettings>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "IamImport.hpp"
#include "IamMissingFiles.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

void MainWindow::locateMissingFile(const QString& component) {
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  QString saved;
  QString componentName;
  for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
    if (c.uid == component) {
      saved = c.missingFile;
      componentName = c.name;
      // A linked design's file renamed or moved (mitcad#7826).
      if (saved.isEmpty() && !c.missingLinkFile.isEmpty()) {
        locateMissingLink(component);
        return;
      }
      break;
    }
  }
  if (saved.isEmpty()) {
    showWarning(tr("The component does not stand for a missing file."));
    return;
  }
  // The saved path's file name, with either separator whatever the system.
  const QString name = saved.section(QRegularExpression(QStringLiteral("[\\\\/]")), -1);
  const bool assembly = name.endsWith(QStringLiteral(".iam"), Qt::CaseInsensitive) ||
                        name.endsWith(QStringLiteral(".sldasm"), Qt::CaseInsensitive) ||
                        name.endsWith(QStringLiteral(".asm"), Qt::CaseInsensitive);
  // Files of the missing one's own extension (.ipt and .iam, .sldprt and
  // .sldasm, mitcad#2929, or .par, .psm and .asm, mitcad#6766), in both
  // spellings.
  const QString suffix = QFileInfo(name).suffix().toLower();
  const QString patterns = suffix.isEmpty() ? QStringLiteral("*")
                                            : QStringLiteral("*.%1 *.%2").arg(suffix, suffix.toUpper());
  // From the design's folder, else the folder searched last.
  QString start = m_filePath.isEmpty() ? QString() : QFileInfo(m_filePath).absolutePath();
  if (const QStringList folders = iamSearchFolders(QSettings()); start.isEmpty() && !folders.isEmpty()) {
    start = folders.first();
  }
  qInfo().noquote() << QStringLiteral("Locate Missing File of %1: %2").arg(componentName, logname::file(name));
  const QString file =
      dialogChooseFile(this, tr("Locate %1").arg(name), start,
                       assembly ? tr("Assemblies (%1)").arg(patterns) : tr("Parts (%1)").arg(patterns), tr("&Use"),
                       tr("Cancel"));
  if (file.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Locate Missing File of %1 cancelled").arg(componentName);
    return;
  }
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("locate_missing_file")},
                            {QStringLiteral("component"), component},
                            {QStringLiteral("path"), file},
                            {QStringLiteral("history"), iamPartsHistory(QSettings())}};
  QJsonObject result;
  {
    // A refusal is about the file chosen (mitcad#7827).
    const QScopedValueRollback<QStringList> about(m_commandFiles, QStringList{file});
    if (!runModelCommand(command, &result)) {
      return; // the model's refusal is shown
    }
  }
  const bool renamed = result.value(QStringLiteral("renamed")).toBool();
  const int bodies = result.value(QStringLiteral("part")).toObject().value(QStringLiteral("bodies")).toInt();
  const int placed =
      result.value(QStringLiteral("occurrences")).toObject().value(QStringLiteral("placed")).toInt();
  const int missing = result.value(QStringLiteral("missing")).toInt();
  qInfo().noquote() << QStringLiteral("Locate Missing File of %1: %2 %3 imported, %4 bodies, %5 occurrences placed%6; "
                                      "%7 of its files missing")
                           .arg(componentName, assembly ? QStringLiteral("assembly") : QStringLiteral("part"),
                                logname::file(QFileInfo(file).fileName()))
                           .arg(bodies)
                           .arg(placed)
                           .arg(renamed ? QStringLiteral(", another name") : QString())
                           .arg(missing);
  const QString chosen = QFileInfo(file).fileName();
  QString message = renamed ? tr("%1 is filled from %2, which has another name than the missing file.")
                                  .arg(componentName, chosen)
                            : tr("%1 is filled from %2.").arg(componentName, chosen);
  if (missing > 0) {
    message += QLatin1Char(' ') + tr("%n of its files were not found.", nullptr, missing);
  }
  // The file it was filled from; with files of its own not found, those.
  const QStringList gone = missingFilePaths(result, QFileInfo(file).absolutePath());
  showFileStatus(message, missing > 0 ? NoticeLevel::Warning : NoticeLevel::Information,
                 gone.isEmpty() ? QStringList{file} : gone);
}

} // namespace mitcad
