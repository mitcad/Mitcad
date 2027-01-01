// SPDX-License-Identifier: MIT
// Sanity Check of a CNC setup (mitcad#8011, docs/cam.md "Sanity Check"): on
// a setup's Browser row and in its panel. The model makes the report
// (`cam_sanity_check`); this file asks for it, shows it (CamSanityDialog),
// saves it, and keeps for each setup of the open design, for this session
// only, what the check after posting needs: the program an earlier check
// reviewed and the file Post Process saved last. Neither is part of the
// design nor of its post history, and the check changes nothing: it
// generates no toolpath and neither holds nor lets a program through.
#include "../MainWindow.hpp"

#include <exception>
#include <utility>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QMessageBox>
#include <QSaveFile>
#include <QStringList>
#include <QtLogging>

#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "CamPlayerDock.hpp"
#include "CamSanityDialog.hpp"

namespace mitcad {

// The words of the pages the model makes for the operator (the setup sheet
// and the Sanity Check) in MitCad's language: the model lists them in
// English, each translated as its messages are.
QJsonObject MainWindow::camPageLabels() {
  QJsonObject labels;
  const QJsonArray english = query({{QStringLiteral("query"), QStringLiteral("cam_setup_sheet_labels")}})
                                 .toObject()
                                 .value(QStringLiteral("labels"))
                                 .toArray();
  for (const QJsonValue& word : english) {
    const QString shown = modelMessage(word.toString());
    if (shown != word.toString()) {
      labels.insert(word.toString(), shown);
    }
  }
  return labels;
}

// What this session keeps of `setup` of the open design; another design's is
// dropped.
MainWindow::CamReview& MainWindow::camReview(int setup) {
  if (m_camReviewsDesign != m_mcpDocumentId) {
    m_camReviews.clear();
    m_camReviewsDesign = m_mcpDocumentId;
  }
  return m_camReviews[setup];
}

// Post Process wrote `path`: `asked` is its cam_post, `posted` the answer;
// `files`: how many files Split output by tool wrote (0: one program).
void MainWindow::keepCamPosted(int setup, const QString& path, const QJsonObject& asked, const QJsonObject& posted,
                               int files) {
  QJsonObject kept{{QStringLiteral("file"), QFileInfo(path).fileName()},
                   {QStringLiteral("dialect"), str(posted, "dialect")},
                   {QStringLiteral("label"), str(posted, "label")},
                   {QStringLiteral("units"), str(posted, "units")}};
  if (files > 0) {
    kept.insert(QStringLiteral("files"), files);
  } else {
    for (const QString& some : {QStringLiteral("operations"), QStringLiteral("copies")}) {
      if (asked.contains(some)) {
        kept.insert(some, asked.value(some));
      }
    }
  }
  CamReview& review = camReview(setup);
  review.posted = kept;
  review.path = path;
}

void MainWindow::checkCamSetup(int setup) {
  if (!designOpen()) {
    return;
  }
  const QString name = str(m_snapshot.camSetup(setup), "name");
  if (name.isEmpty()) {
    showHint(tr("Add a setup first: New Setup."));
    return;
  }
  const CamReview kept = camReview(setup);
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_sanity_check")},
                    {QStringLiteral("setup"), setup},
                    {QStringLiteral("design"), m_filePath.isEmpty() ? QString() : QFileInfo(m_filePath).completeBaseName()},
                    {QStringLiteral("version"), savedVersion()}};
  // On Simulate's grid (Stock Detail), as Post Process checks.
  const CamPlayerDock::StockDetail detail = CamPlayerDock::stockDetail();
  asked.insert(QStringLiteral("max_nodes"), CamPlayerDock::stockNodes(detail));
  if (CamPlayerDock::stockResolution(detail) > 0.0) {
    asked.insert(QStringLiteral("resolution"), CamPlayerDock::stockResolution(detail));
  }
  if (!kept.reviewed.isEmpty()) {
    asked.insert(QStringLiteral("reviewed"), kept.reviewed);
  }
  if (!kept.posted.isEmpty()) {
    QJsonObject posted = kept.posted;
    if (!posted.contains(QStringLiteral("files"))) {
      // As it is on disk now: it may have been edited since.
      QFile file(kept.path);
      if (file.open(QIODevice::ReadOnly | QIODevice::Text)) {
        const QByteArray text = file.readAll();
        if (file.error() == QFileDevice::NoError) {
          posted.insert(QStringLiteral("text"), QString::fromUtf8(text));
        }
      }
      if (!posted.contains(QStringLiteral("text"))) {
        posted.insert(QStringLiteral("error"), file.errorString());
      }
    }
    asked.insert(QStringLiteral("posted"), posted);
  }
  QJsonObject report;
  try {
    asked.insert(QStringLiteral("labels"), camPageLabels());
    report = jobQuery(asked, tr("Checking %1").arg(name));
  } catch (const ComputationCancelled&) {
    qInfo().noquote() << QStringLiteral("CAM sanity check cancelled: setup %1").arg(setup);
    showHint(tr("Sanity Check was canceled."));
    return;
  } catch (const std::exception& e) {
    const QString error = QString::fromUtf8(e.what());
    qInfo().noquote() << QStringLiteral("CAM sanity check not made: %1").arg(logname::text(agentText(error)));
    showStatus(tr("No Sanity Check: %1").arg(modelMessage(userText(error))), NoticeLevel::Warning);
    return;
  }
  // Only a program that passed takes the kept one's place.
  const QJsonObject reviewed = report.value(QStringLiteral("reviewed")).toObject();
  if (!reviewed.isEmpty()) {
    camReview(setup).reviewed = reviewed;
  }
  for (const QJsonValue& value : report.value(QStringLiteral("flags")).toArray()) {
    const QJsonObject flag = value.toObject();
    qInfo().noquote() << QStringLiteral("CAM sanity check: %1 %2: %3%4")
                             .arg(str(flag, "level"), str(flag, "check"),
                                  flag.contains(QStringLiteral("name")) ? logname::text(str(flag, "name")) + QStringLiteral(": ")
                                                                        : QString(),
                                  logname::text(agentText(str(flag, "message"))));
  }
  qInfo().noquote() << QStringLiteral("CAM sanity check made: setup %1, %2, program %3, saved file %4")
                           .arg(setup)
                           .arg(report.value(QStringLiteral("passed")).toBool() ? QStringLiteral("passed")
                                                                                : QStringLiteral("did not pass"),
                                reviewed.isEmpty() ? QStringLiteral("not kept") : QStringLiteral("kept"),
                                str(report.value(QStringLiteral("compare")).toObject(), "state"));
  const QString html = camSanityPage(str(report, "html"),
                                     [](const QString& said) { return modelMessage(userText(said)); });
  const QString title = str(report, "title");
  CamSanityDialog dialog(tr("Sanity Check: %1").arg(name), html,
                         [this, title, html](QWidget* parent) { saveCamSanityCheck(title, html, parent); }, this);
  prepareModal(&dialog);
  execDialog(&dialog);
}

// Save… in the report: the page as it is shown, its pictures in it.
void MainWindow::saveCamSanityCheck(const QString& title, const QString& html, QWidget* parent) {
  QString base = title;
  for (const QChar bad : QStringLiteral("/\\:*?\"<>|")) {
    base.replace(bad, QLatin1Char('_'));
  }
  const QString suggested =
      QDir(dialogFolder(DialogGroup::Export)).filePath(base + tr(" - sanity check") + QStringLiteral(".html"));
  QString path = dialogSaveFileName(parent, tr("Save Sanity Check"), suggested, tr("Web page (*.html)"));
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  if (QFileInfo(path).suffix().isEmpty()) {
    path += QStringLiteral(".html");
    // The Save dialog asked about the name without it.
    if (QFileInfo::exists(path) &&
        sheetQuestion(parent, tr("Sanity Check"),
                      tr("There is a file named %1 already. Replace it?").arg(QFileInfo(path).fileName()),
                      QMessageBox::Yes | QMessageBox::No, QMessageBox::No) != QMessageBox::Yes) {
      return;
    }
  }
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly) || file.write(html.toUtf8()) < 0 || !file.commit()) {
    qInfo().noquote() << QStringLiteral("CAM sanity check not written: %1: %2").arg(path, file.errorString());
    sheetCritical(parent, tr("Sanity Check"),
                  tr("Could not write %1:\n%2").arg(QDir::toNativeSeparators(path), file.errorString()));
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM sanity check written: %1").arg(path);
  showStatus(tr("Wrote the Sanity Check to %1.").arg(QDir::toNativeSeparators(path)), NoticeLevel::Success);
}

} // namespace mitcad
