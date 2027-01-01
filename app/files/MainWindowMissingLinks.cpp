// SPDX-License-Identifier: MIT
// Linked designs whose file is not where the link says (mitcad#7826,
// app/command-notes/missing-linked-files.md): renamed or moved outside
// MitCad. The snapshot marks their components (the Browser's warning),
// Locate Missing File… gives one its file and Resolve Missing Links… all of
// them: the model's set_link_path changes the links' paths in place, as one
// undo step, and the project's repair_links those of its other designs.
#include "../MainWindow.hpp"

#include <algorithm>
#include <exception>
#include <optional>
#include <utility>

#include <QDir>
#include <QFileInfo>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QMessageBox>
#include <QPushButton>
#include <QStringList>
#include <QtLogging>

#include "../browser/BrowserController.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"
#include "Autosave.hpp"
#include "LinkedFiles.hpp"
#include "MissingLinks.hpp"
#include "MissingLinksDialog.hpp"
#include "Projects.hpp"
#include "RemoteTask.hpp"

namespace mitcad {
namespace {

QString fileName(const QString& path) { return QFileInfo(path).fileName(); }

// The designs a repair_links answer names, by their paths in the project.
QStringList linksUpdated(const QJsonObject& answer) {
  QStringList designs;
  for (const QJsonValue& value : answer.value(QStringLiteral("links_updated")).toArray()) {
    designs << value.toString();
  }
  return designs;
}

} // namespace

bool MainWindow::markMissingLinks() {
  const bool linked =
      std::any_of(m_snapshot.components.cbegin(), m_snapshot.components.cend(),
                  [](const DocumentSnapshot::Component& c) { return c.linked && !c.library; });
  QHash<QString, QString> missing;
  if (linked && !m_filePath.isEmpty()) {
    try {
      const QJsonObject answer = queryObject({{QStringLiteral("query"), QStringLiteral("missing_links")},
                                              {QStringLiteral("base"), QFileInfo(editedDesignFile()).absolutePath()}});
      for (const MissingLink& link : missingLinks(answer)) {
        // A MitCad Cloud file the user cannot read is shown as saved
        // (mitcad#1957): nothing to locate.
        if (!linkWithoutAccess(link.path)) {
          missing.insert(link.component, link.file);
        }
      }
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Missing links not read: %1").arg(logname::text(errorText(e)));
      return false;
    }
  }
  bool changed = false;
  QStringList names;
  for (DocumentSnapshot::Component& component : m_snapshot.components) {
    const QString file = missing.value(component.uid);
    if (!file.isEmpty()) {
      names << component.name;
    }
    if (component.missingLinkFile != file) {
      component.missingLinkFile = file;
      changed = true;
      // The Browser is built again for it.
      m_snapshot.key += QByteArrayLiteral("\nmissing ") + component.uid.toUtf8() + ' ' + file.toUtf8();
    }
  }
  // For UI tests, once per change.
  const QString said = names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", "));
  if (said != m_loggedMissingLinks && (linked || !m_loggedMissingLinks.isEmpty())) {
    m_loggedMissingLinks = said;
    qInfo().noquote() << QStringLiteral("Missing links: %1").arg(said);
  }
  return changed;
}

void MainWindow::followMissingLinks() {
  if (modelBusy()) {
    whenIdle(this, [this] { followMissingLinks(); });
    return;
  }
  if (markMissingLinks() && m_controller != nullptr) {
    m_controller->refresh(m_snapshot);
  }
}

QString MainWindow::linkFileRefusal(const QString& component, const QString& file) {
  const QFileInfo own(editedDesignFile());
  try {
    queryObject({{QStringLiteral("query"), QStringLiteral("link_path_check")},
                 {QStringLiteral("component"), component},
                 {QStringLiteral("path"), file},
                 {QStringLiteral("base"), own.absolutePath()},
                 {QStringLiteral("design"), own.absoluteFilePath()}});
  } catch (const std::exception& e) {
    return errorText(e);
  }
  return QString();
}

bool MainWindow::setLinkFiles(const QVector<QPair<QString, QString>>& files, const QString& logName) {
  if (files.isEmpty()) {
    return false;
  }
  const QFileInfo own(editedDesignFile());
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_link_path")},
                      {QStringLiteral("component"), files.first().first},
                      {QStringLiteral("path"), files.first().second},
                      {QStringLiteral("base"), own.absolutePath()},
                      {QStringLiteral("design"), own.absoluteFilePath()}};
  QJsonArray with;
  for (qsizetype i = 1; i < files.size(); ++i) {
    with.append(QJsonObject{{QStringLiteral("component"), files.at(i).first},
                            {QStringLiteral("path"), files.at(i).second}});
  }
  if (!with.isEmpty()) {
    command.insert(QStringLiteral("with"), with);
  }
  return runLinkUpdate(command, false, logName);
}

QStringList MainWindow::projectDesignsLinking(const QVector<QPair<QString, QString>>& files, QString* refused) {
  if (!m_project.hasHistory()) {
    return {};
  }
  QJsonObject command = repairLinksCommand(files);
  command.insert(QStringLiteral("dry_run"), true);
  try {
    const QJsonObject answer = projectCommandAside(m_project.root, command);
    if (!errorClassOf(answer).isEmpty()) {
      *refused = errorMessageOf(answer);
    }
    return linksUpdated(answer);
  } catch (const std::exception& e) {
    *refused = errorText(e);
    return {};
  }
}

QJsonObject MainWindow::repairLinksCommand(const QVector<QPair<QString, QString>>& files) const {
  QJsonArray links;
  for (const auto& [from, to] : files) {
    links.append(QJsonObject{{QStringLiteral("from"), from}, {QStringLiteral("to"), to}});
  }
  // This design's own links are the model's to repair, with its undo.
  QJsonArray open;
  QJsonArray modified;
  for (MainWindow* window : documentWindows()) {
    if (window == this || window->m_filePath.isEmpty() || sameFile(window->m_filePath, m_filePath)) {
      continue;
    }
    open.append(window->m_filePath);
    if (window->isModified()) {
      modified.append(window->m_filePath);
    }
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("repair_links")},
                      {QStringLiteral("links"), links},
                      {QStringLiteral("skip"), QJsonArray{QFileInfo(m_filePath).absoluteFilePath()}},
                      {QStringLiteral("open_designs"), open},
                      {QStringLiteral("modified_designs"), modified}};
  if (m_autosave != nullptr) {
    command.insert(QStringLiteral("session"), m_autosave->session());
  }
  return command;
}

void MainWindow::repairProjectLinks(const QVector<QPair<QString, QString>>& files, const QString& title) {
  if (!m_project.hasHistory() || files.isEmpty()) {
    return;
  }
  QJsonObject refused;
  const std::optional<QJsonObject> answer = projectWrite(m_project.root, repairLinksCommand(files), title, &refused);
  if (!answer) {
    if (!errorClassOf(refused).isEmpty()) {
      sheetWarning(this, title,
                   tr("The links of the project's other designs were not repaired: %1").arg(errorMessageOf(refused)));
    }
    return;
  }
  const QStringList designs = linksUpdated(*answer);
  qInfo().noquote() << QStringLiteral("Project links repaired: %1").arg(logname::file(designs).join(QStringLiteral(", ")));
  if (!designs.isEmpty()) {
    showStatus(tr("The links of %n other design(s) of the project were repaired too: %1", nullptr,
                  static_cast<int>(designs.size()))
                   .arg(designs.join(QStringLiteral(", "))),
               NoticeLevel::Information);
    refreshProjectsPanel();
  }
}

void MainWindow::locateMissingLink(const QString& component) {
  const DocumentSnapshot::Component* own = m_snapshot.component(component);
  if (own == nullptr || own->missingLinkFile.isEmpty()) {
    showWarning(tr("The file of this component is not missing."));
    return;
  }
  const QString title = tr("Locate Missing File");
  const QString missing = own->missingLinkFile;
  const QString componentName = own->name;
  const QString name = fileName(missing);
  qInfo().noquote() << QStringLiteral("Locate Missing File of %1: %2").arg(componentName, logname::file(name));
  const QString chosen = dialogChooseFile(
      this, tr("Locate %1, expected in %2").arg(name, QDir::toNativeSeparators(QFileInfo(missing).absolutePath())),
      nearestFolder(missing), tr("Linked files (%1)").arg(sameEndingPatterns(name)), tr("&Use"), tr("Cancel"));
  if (chosen.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Locate Missing File of %1 cancelled").arg(componentName);
    return;
  }
  const QString file = QDir::cleanPath(QDir::fromNativeSeparators(chosen));
  if (const QString reason = linkFileRefusal(component, file); !reason.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Locate Missing File of %1 refused: %2")
                             .arg(componentName, logname::text(reason));
    sheetWarning(this, title, tr("%1 cannot be used: %2.").arg(fileName(file), reason));
    return;
  }
  // The other links to the same file, here and in the project's designs.
  QVector<QPair<QString, QString>> files{{component, file}};
  QStringList others;
  for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
    if (c.uid != component && c.missingLinkFile == missing && linkFileRefusal(c.uid, file).isEmpty()) {
      files.append({c.uid, file});
      others << c.name;
    }
  }
  const QVector<QPair<QString, QString>> moved{{missing, file}};
  QString refused;
  const QStringList designs = projectDesignsLinking(moved, &refused);
  bool all = false;
  if (!others.isEmpty() || !designs.isEmpty() || !refused.isEmpty()) {
    QMessageBox box(QMessageBox::Question, title,
                    others.isEmpty() && designs.isEmpty()
                        ? tr("Other designs of the project may link %1 too, but their links cannot be repaired now.")
                              .arg(name)
                        : tr("Other links name %1 too. Repair them with the same file?").arg(name),
                    QMessageBox::NoButton, this);
    QStringList lines;
    if (!others.isEmpty()) {
      lines << tr("Components of this design: %1").arg(others.join(QStringLiteral(", ")));
    }
    if (!designs.isEmpty()) {
      lines << tr("Other designs of the project: %1").arg(designs.join(QStringLiteral(", ")));
    }
    if (!refused.isEmpty()) {
      lines << tr("The project's other designs stay as they are: %1").arg(refused);
    }
    box.setInformativeText(lines.join(QLatin1Char('\n')));
    QPushButton* every = nullptr;
    if (!others.isEmpty() || !designs.isEmpty()) {
      every = box.addButton(tr("Repair &All"), QMessageBox::AcceptRole);
    }
    QPushButton* one = box.addButton(tr("&Only This One"), QMessageBox::ActionRole);
    QPushButton* cancel = box.addButton(QMessageBox::Cancel);
    box.setDefaultButton(every != nullptr ? every : one);
    box.setEscapeButton(cancel);
    qInfo().noquote() << QStringLiteral("Locate Missing File: other links: %1 component(s), %2 design(s)")
                             .arg(others.size())
                             .arg(designs.size());
    prepareModal(&box);
    execDialog(&box);
    if (box.clickedButton() == cancel || box.clickedButton() == nullptr) {
      qInfo().noquote() << QStringLiteral("Locate Missing File of %1 cancelled").arg(componentName);
      return;
    }
    all = every != nullptr && box.clickedButton() == every;
  }
  if (!all) {
    files.resize(1);
  }
  if (setLinkFiles(files, QStringLiteral("Locate Missing File of %1").arg(componentName)) && all && !designs.isEmpty()) {
    repairProjectLinks(moved, title);
  }
}

void MainWindow::resolveMissingLinks() {
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  const QString title = tr("Resolve Missing Links");
  QVector<MissingLink> links;
  if (!m_filePath.isEmpty()) {
    try {
      links = missingLinks(jobQuery({{QStringLiteral("query"), QStringLiteral("missing_links")},
                                     {QStringLiteral("base"), QFileInfo(editedDesignFile()).absolutePath()},
                                     {QStringLiteral("used_by"), true}},
                                    tr("Reading the linked designs")));
    } catch (const std::exception& e) {
      showError(errorText(e));
      return;
    }
  }
  links.erase(std::remove_if(links.begin(), links.end(),
                             [this](const MissingLink& link) { return linkWithoutAccess(link.path); }),
              links.end());
  if (links.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Resolve Missing Links: none missing");
    showStatus(tr("The files of all linked designs were found."), NoticeLevel::Information);
    return;
  }
  const std::optional<MissingLinksChoice> choice =
      askMissingLinks(this, fileName(m_filePath), links, m_project.hasHistory(),
                      [this](const QString& component, const QString& file) { return linkFileRefusal(component, file); });
  if (!choice) {
    return;
  }
  QVector<QPair<QString, QString>> files;
  QVector<QPair<QString, QString>> moved;
  for (const MissingLink& link : std::as_const(links)) {
    const QString file = choice->files.value(link.component);
    if (file.isEmpty()) {
      continue;
    }
    files.append({link.component, file});
    // Two components of one missing file may have got two files: the
    // project's other links follow the first.
    if (std::none_of(moved.cbegin(), moved.cend(), [&link](const auto& each) { return each.first == link.file; })) {
      moved.append({link.file, file});
    }
  }
  if (!setLinkFiles(files, title) || !choice->project) {
    return;
  }
  QString refused;
  const QStringList designs = projectDesignsLinking(moved, &refused);
  if (!refused.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Project links not repaired: %1").arg(logname::text(refused));
    sheetWarning(this, title, tr("The links of the project's other designs were not repaired: %1").arg(refused));
  } else if (!designs.isEmpty()) {
    repairProjectLinks(moved, title);
  }
}

} // namespace mitcad
