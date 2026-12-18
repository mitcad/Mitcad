// SPDX-License-Identifier: MIT
// The open design's own file watched (mitcad#5170, DesignFileWatch.hpp): a
// warning when another program or another MitCad changed it, once for each
// change. The unsaved edits stay and nothing is read again; Save compares
// the file before it writes over it (MainWindow::askOverwrite).
#include "../MainWindow.hpp"

#include <QString>
#include <QTimer>

#include "../framework/Json.hpp"
#include "Autosave.hpp"
#include "DesignFileWatch.hpp"
#include "Projects.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {
namespace {

// How often the file is looked at where its folder tells of no changes (a
// network folder).
constexpr int kPollMs = 15000;

} // namespace

void MainWindow::createFileWatch() {
  m_fileWatch = new DesignFileWatch([this] { return m_autosave->baseDigest(); }, kPollMs, this);
  connect(m_fileWatch, &DesignFileWatch::changedOnDisk, this, [this](const QString& path) {
    if (path == m_filePath) {
      showWarning(tr("%1 changed on disk since you opened it. Save asks before writing over it.")
                      .arg(documentName()));
    }
  });
  // Opened, saved (also by Edit in Place from another tab), recovered or
  // replaced: a reading under way is of the file before.
  connect(m_autosave, &AutosaveManager::baseChanged, this, [this] {
    m_fileWatch->baseChanged();
    scheduleFileWatch();
  });
}

void MainWindow::scheduleFileWatch() {
  if (m_fileWatchPending || m_fileWatch == nullptr) {
    return;
  }
  // Once the open or the save is done: its path, its project.
  m_fileWatchPending = true;
  QTimer::singleShot(0, this, [this] {
    m_fileWatchPending = false;
    refreshFileWatch();
  });
}

void MainWindow::refreshFileWatch() {
  // A design whose project keeps versions is compared with them
  // (askVersionConflict), and its file changes with every sync.
  bool watched = !m_filePath.isEmpty() && !communityReadOnly();
  if (watched) {
    const rust::String found = find_project(rustStr(m_filePath.toUtf8()));
    const QString root = QString::fromUtf8(found.data(), static_cast<qsizetype>(found.size()));
    watched = root.isEmpty() ||
              (m_project.kind == ProjectState::Kind::NoHistory && sameFolderPath(root, m_project.root));
  }
  m_fileWatch->watch(watched ? m_filePath : QString(), m_recoveredDigest.has_value());
}

} // namespace mitcad
