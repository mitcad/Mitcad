// SPDX-License-Identifier: MIT

// What Duplicate Design (mitcad#6254) and Version History's Save Copy As
// share: the question about linked designs that are outside the copy's
// project (mitcad#6383), asked before anything is written, and what
// follows once the copy is written: its version sent, the Projects panel
// read again, the outcome told and a MitCad Cloud project's upload.

#include "../MainWindow.hpp"

#include <QDir>
#include <QFileInfo>
#include <QMessageBox>
#include <QPushButton>
#include <QSettings>
#include <QtLogging>

#include "../cloud/CloudController.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/InitialFolder.hpp"
#include "FileDialogs.hpp"
#include "Projects.hpp"
#include "RemoteController.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

namespace {

// The designs named in the question before "and … more".
constexpr int kNamedDesigns = 8;

QString withoutMnemonic(const QPushButton* button) { return button->text().remove(QLatin1Char('&')); }

} // namespace

QStringList MainWindow::pathList(const rust::Vec<rust::String>& paths) {
  QStringList list;
  for (const rust::String& path : paths) {
    list << QDir::cleanPath(
        QDir::fromNativeSeparators(QString::fromUtf8(path.data(), static_cast<qsizetype>(path.size()))));
  }
  return list;
}

std::optional<bool> MainWindow::askBringLinked(QWidget* parent, const QString& title, const QStringList& linked,
                                               const QString& target) {
  if (linked.isEmpty()) {
    return false;
  }
  const bool inProject = projectOfFile(target).isProject();
  const auto count = static_cast<int>(linked.size());
  QStringList names;
  for (const QString& file : linked.mid(0, kNamedDesigns)) {
    names << QFileInfo(file).fileName();
  }
  QString listed = names.join(QStringLiteral(", "));
  if (count > kNamedDesigns) {
    listed = tr("%1 and %n more", nullptr, count - kNamedDesigns).arg(listed);
  }
  QString text;
  QString more;
  if (count == 1) {
    text = inProject ? tr("%1 is outside the copy's project, so a link to it is not followed: changes to the file "
                          "will not come in.")
                           .arg(listed)
                     : tr("%1 is outside the copy's folder, so a link to it is not followed: changes to the file "
                          "will not come in.")
                           .arg(listed);
    more = inProject ? tr("Copy it into the project's parts folder and link that copy, or keep only the bodies saved "
                          "in this design.")
                     : tr("Copy it into the parts folder beside the copy and link it there, or keep only the bodies "
                          "saved in this design.");
  } else {
    text = inProject ? tr("%n linked designs are outside the copy's project, so links to them are not followed: "
                          "changes to their files will not come in.",
                          nullptr, count)
                     : tr("%n linked designs are outside the copy's folder, so links to them are not followed: "
                          "changes to their files will not come in.",
                          nullptr, count);
    more = inProject ? tr("Copy them into the project's parts folder and link those copies, or keep only the bodies "
                          "saved in this design.")
                     : tr("Copy them into the parts folder beside the copy and link them there, or keep only the "
                          "bodies saved in this design.");
    more = QStringLiteral("%1\n\n%2").arg(listed, more);
  }
  // A question, not a warning: no answer loses anything (docs/ui/feedback.md,
  // "Waiting and confirmation"), as Insert Component's (askOutsideLink),
  // with its button (mitcad#6509).
  QMessageBox box(QMessageBox::Question, title, text, QMessageBox::Cancel, parent);
  box.setObjectName(QStringLiteral("copyOutsideLinks"));
  box.setInformativeText(more);
  QPushButton* bring = addCopyAndLinkButton(box, inProject, count == 1);
  QPushButton* keep = box.addButton(tr("Keep &Saved Bodies"), QMessageBox::AcceptRole);
  keep->setToolTip(tr("The links are not followed: the components keep the bodies saved with this design"));
  box.setDefaultButton(bring);
  qInfo().noquote() << QStringLiteral("%1 outside the project: %2 designs: %3 (%4); choices %5 | %6 | Cancel; icon %7")
                           .arg(title)
                           .arg(count)
                           .arg(logname::file(listed), inProject ? QStringLiteral("project") : QStringLiteral("folder"),
                                withoutMnemonic(bring), withoutMnemonic(keep), messageIconName(box));
  prepareModal(&box);
  execDialog(&box);
  std::optional<bool> chosen;
  if (box.clickedButton() == bring) {
    chosen = true;
  } else if (box.clickedButton() == keep) {
    chosen = false;
  }
  qInfo().noquote() << QStringLiteral("%1 outside the project: %2")
                           .arg(title, !chosen   ? QStringLiteral("cancelled")
                                       : *chosen ? QStringLiteral("copy into the project and link")
                                                 : QStringLiteral("keep the saved bodies"));
  return chosen;
}

bool MainWindow::isCurrentProject(const ProjectState& place) const {
  return place.hasHistory() && m_project.hasHistory() && sameFolderPath(place.root, m_project.root);
}

void MainWindow::finishDesignCopy(const QString& target, const CopiedDesignFiles& copied, VersionRecord status,
                                  bool recorded) {
  const ProjectState place = projectOfFile(target);
  const QStringList brought = pathList(copied.brought);
  {
    // The files may have been other designs' until now (mitcad#7912).
    QSettings settings;
    for (const QString& file : QStringList{target} + brought) {
      initial_folder::forget(settings, file);
    }
  }
  if (recorded) {
    // Sent as Save's versions are.
    if (isCurrentProject(place)) {
      m_remote->versionRecorded(target);
    } else {
      sendPanelProjectVersions(place.root);
    }
  }
  if (!brought.isEmpty()) {
    QStringList names;
    for (const QString& file : brought) {
      names << QFileInfo(file).fileName();
    }
    qInfo().noquote() << QStringLiteral("Copied design: %1 linked design(s) copied along: %2")
                             .arg(brought.size())
                             .arg(logname::file(names).join(QStringLiteral(", ")));
    status.status += QLatin1Char(' ') + tr("%n linked design(s) copied along into the parts folder.", nullptr,
                                           static_cast<int>(brought.size()));
  }
  const std::size_t notFollowed = copied.links_not_followed;
  if (notFollowed > 0) {
    qInfo().noquote() << QStringLiteral("Copied design: %1 linked component(s) not followed").arg(notFollowed);
    status.status += QLatin1Char(' ') + tr("%n linked component(s) in the copy keep their saved bodies and do not "
                                           "update: their designs are outside its project.",
                                           nullptr, static_cast<int>(notFollowed));
  }
  refreshProjectsPanel();
  // The copy is there without something it links: a warning, not a hint
  // (docs/ui/feedback.md, "Decide by outcome").
  if (status.problem) {
    showError(status.status);
  } else if (notFollowed > 0) {
    showWarning(status.status);
  } else {
    showHint(status.status);
  }
  if (place.kind == ProjectState::Kind::MitCadCloud && m_cloud != nullptr) {
    // The linked designs first: they are there when the copy arrives.
    m_cloud->designsAdded(place.root, brought + QStringList{target});
  }
}

} // namespace mitcad
