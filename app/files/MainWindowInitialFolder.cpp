// SPDX-License-Identifier: MIT
// Follow the initial folder (mitcad#7912, app/command-notes/initial-folder.md):
// Preferences › Files and Saving › Saving. While it is on, Save As on this
// computer, File › Export and the kinds of file Export hands over to start in
// the folder the design was first saved in; their groups' last folders
// (framework/DialogFolders) are kept as ever and used without it.
#include "../MainWindow.hpp"

#include <QSettings>
#include <QString>
#include <QtLogging>

#include "../framework/AppSettings.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/InitialFolder.hpp"
#include "Projects.hpp"

namespace mitcad {
namespace {

// The user does not see the folder of a MitCad Cloud working copy.
initial_folder::DesignPlace placeOf(const QString& file) {
  return {file, projectOfFile(file).kind != ProjectState::Kind::MitCadCloud};
}

} // namespace

QString MainWindow::followedFolder(DialogGroup group) const {
  if (m_filePath.isEmpty() || !GeneralSettings::load().followInitialFolder) {
    return {};
  }
  const QSettings settings;
  const QString folder = initial_folder::startFolder(settings, placeOf(m_filePath));
  if (!folder.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Dialog folder %1: %2 (the design's initial folder)")
                             .arg(dialogGroupName(group), folder);
  }
  return folder;
}

QString MainWindow::saveAsStartFolder() const {
  const QString initial = followedFolder(DialogGroup::Open);
  return initial.isEmpty() ? dialogFolder(DialogGroup::Open) : initial;
}

QString MainWindow::exportStartFolder(const QString& fallback) const {
  const QString initial = followedFolder(DialogGroup::Export);
  return initial.isEmpty() ? dialogStartFolder(DialogGroup::Export, fallback) : initial;
}

void MainWindow::keepInitialFolder(const QString& previous, const QString& path) const {
  if (!previous.isEmpty() && sameFolderPath(previous, path)) {
    return; // Save: nothing to look up
  }
  // Whether the preference is on or not: turned on later, it finds them.
  QSettings settings;
  initial_folder::noteSaved(settings, placeOf(previous), placeOf(path));
  settings.sync(); // a killed app keeps it
}

} // namespace mitcad
