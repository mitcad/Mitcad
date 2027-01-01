// SPDX-License-Identifier: MIT
// The name and the file of a new design (mitcad#8218,
// app/command-notes/new-design-names.md): Preferences › Files and Saving ›
// Name of a new design names an untitled one, and Save new designs at once
// in gives it its file: at File › New Design, or at the first change of the
// one MitCad starts with or keeps under the Start page.
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"

#include <QDir>
#include <QSet>
#include <QString>
#include <QTimer>
#include <QtLogging>

#include "../framework/AppSettings.hpp"
#include "../framework/NewDesignName.hpp"
#include "../framework/SavedState.hpp"
#include "../mcp/LogNames.hpp"
#include "F3dImport.hpp"

namespace mitcad {

void MainWindow::beginNewDesign() {
  m_newDesignFileDue = true;
  nameNewDesign();
}

void MainWindow::nameNewDesign() {
  const GeneralSettings general = GeneralSettings::load();
  m_proposed = {};
  m_proposed.pattern = general.newDesignName;
  m_proposed.base = newDesignNameFrom(general.newDesignName, newDesignTime());
  if (!m_proposed.base.isEmpty()) {
    // Free where its first save goes, and among the open designs that have
    // no file yet: two made in one minute can go into one folder.
    const bool atOnce = general.saveNewDesigns && !general.newDesignFolder.isEmpty();
    QSet<QString> taken = namesTakenIn(atOnce ? general.newDesignFolder : saveAsStartFolder());
    if (m_windowManager != nullptr) {
      for (const MainWindow* other : m_windowManager->windows()) {
        if (other != nullptr && other != this && !other->m_noDesign && other->m_filePath.isEmpty()) {
          taken.insert(other->documentName().toLower());
        }
      }
    }
    m_proposed.name = freeDesignName(m_proposed.base, taken);
    qInfo().noquote() << QStringLiteral("New design named %1").arg(logname::design(m_proposed.name));
  }
  updateWindowTitle();
}

void MainWindow::newDesignNameChanged(const QString& pattern) {
  if (m_newDesignFileDue && m_proposed.pattern != pattern && emptyUntitledDesign()) {
    nameNewDesign();
  }
}

bool MainWindow::newDesignHasWork() const {
  // An open command may have a preview in the model; its end comes here
  // again. An import gives the design a name of its own.
  return m_filePath.isEmpty() && m_documentName.isEmpty() && !m_session && !modelBusy() && !m_import &&
         !m_inPlaceHolder && !m_inPlaceBorrower && editedByUser(m_documentSession->documentInfo());
}

void MainWindow::saveNewDesignAtFirstChange() {
  if (!m_newDesignFileDue || m_newDesignFileQueued || !newDesignHasWork()) {
    return;
  }
  // After the change's own refresh.
  m_newDesignFileQueued = true;
  QTimer::singleShot(0, this, [this] {
    m_newDesignFileQueued = false;
    if (m_newDesignFileDue && newDesignHasWork()) {
      saveNewDesignAtOnce();
    }
  });
}

void MainWindow::saveNewDesignAtOnce() {
  if (!m_newDesignFileDue || !m_filePath.isEmpty()) {
    return;
  }
  // Tried once for each design, so that a folder that is gone is said once.
  m_newDesignFileDue = false;
  const GeneralSettings general = GeneralSettings::load();
  if (!general.saveNewDesigns) {
    return;
  }
  if (!m_projectDir.isEmpty() || !usableNewWorkPlace().first.isEmpty()) {
    qInfo().noquote() << QStringLiteral("New design not saved at once: its first save offers its project");
    return;
  }
  const QString folder = general.newDesignFolder;
  if (const QString problem = newDesignFolderProblem(folder); !problem.isEmpty()) {
    qWarning().noquote() << QStringLiteral("New design not saved at once: %1").arg(logname::text(problem));
    showWarning(tr("%1 The new design has no file until you save it.").arg(problem));
    return;
  }
  // The name its tab has, unless a file took it since.
  const QSet<QString> taken = namesTakenIn(folder);
  QString name = documentName();
  if (freeDesignName(name, taken) != name) {
    name = freeDesignName(m_proposed.base.isEmpty() ? name : m_proposed.base, taken);
  }
  const QString path = QDir(folder).filePath(name + QStringLiteral(".mitcad"));
  qInfo().noquote() << QStringLiteral("New design saved at once: %1").arg(logname::file(path));
  writeFile(path); // it says why when it cannot
}

} // namespace mitcad
