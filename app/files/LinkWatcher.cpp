// SPDX-License-Identifier: MIT
#include "LinkWatcher.hpp"
#include "../mcp/LogNames.hpp"

#include <utility>

#include <QFileInfo>
#include <QFileSystemWatcher>
#include <QtLogging>

namespace mitcad {
namespace {

// How long a file must be quiet before it counts as changed: a save's
// temporary file and its rename come within it.
constexpr int kSettleMs = 400;

// The folder that shows a file coming or going: its own, or, while that is
// gone too (renamed with what is in it, mitcad#7826), the nearest above it.
QString watchedFolder(const QString& file) {
  QString folder = QFileInfo(file).absolutePath();
  while (!QFileInfo(folder).isDir()) {
    const QString above = QFileInfo(folder).absolutePath();
    if (above == folder) {
      return QString();
    }
    folder = above;
  }
  return folder;
}

} // namespace

LinkWatcher::LinkWatcher(QObject* parent, const QString& what) : QObject(parent), m_what(what) {
  m_watcher = new QFileSystemWatcher(this);
  m_settle.setSingleShot(true);
  m_settle.setInterval(kSettleMs);
  connect(m_watcher, &QFileSystemWatcher::fileChanged, this, &LinkWatcher::touched);
  // The folder sees a file renamed over the watched one (the watch on the
  // old file is gone then), and a file that goes with a folder renamed.
  connect(m_watcher, &QFileSystemWatcher::directoryChanged, this, [this](const QString& folder) {
    const QString inside = folder.endsWith(QLatin1Char('/')) ? folder : folder + QLatin1Char('/');
    for (const QString& file : std::as_const(m_files)) {
      if (!file.startsWith(inside)) {
        continue;
      }
      // The file's folder may be back before the file is.
      if (const QString nearest = watchedFolder(file);
          !nearest.isEmpty() && !m_watcher->directories().contains(nearest)) {
        m_watcher->addPath(nearest);
      }
      if (m_watcher->files().contains(file) != QFileInfo::exists(file)) {
        touched(file);
      }
    }
  });
  connect(&m_settle, &QTimer::timeout, this, &LinkWatcher::settle);
}

void LinkWatcher::setFiles(const QStringList& files) {
  QStringList wanted = files;
  wanted.removeDuplicates();
  wanted.sort();
  if (wanted == m_files) {
    return;
  }
  m_files = wanted;
  if (!m_watcher->files().isEmpty()) {
    m_watcher->removePaths(m_watcher->files());
  }
  if (!m_watcher->directories().isEmpty()) {
    m_watcher->removePaths(m_watcher->directories());
  }
  QStringList folders;
  for (const QString& file : std::as_const(m_files)) {
    if (QFileInfo::exists(file)) {
      m_watcher->addPath(file);
    }
    folders << watchedFolder(file);
  }
  folders.removeDuplicates();
  for (const QString& folder : std::as_const(folders)) {
    if (QFileInfo(folder).isDir()) {
      m_watcher->addPath(folder);
    }
  }
  m_pending.clear();
  qDebug().noquote() << QStringLiteral("%1s watched: %2").arg(m_what, QString::number(m_files.size()));
}

void LinkWatcher::touched(const QString& file) {
  if (!m_files.contains(file)) {
    return;
  }
  m_pending.insert(file);
  m_settle.start();
}

void LinkWatcher::settle() {
  const QSet<QString> pending = std::exchange(m_pending, {});
  for (const QString& file : pending) {
    if (!m_files.contains(file)) {
      continue; // an answer to another file's change let it go
    }
    // Renamed over: watched again now that it is back. Also when the
    // watcher still lists it (mitcad#5170): its watch may be on the old
    // file, which another program holds open.
    m_watcher->removePath(file);
    if (const QString folder = watchedFolder(file); !folder.isEmpty() && !m_watcher->directories().contains(folder)) {
      m_watcher->addPath(folder);
    }
    if (!QFileInfo::exists(file)) {
      emit removed(file); // for now: nothing to read
      continue;
    }
    m_watcher->addPath(file);
    qDebug().noquote() << QStringLiteral("%1 changed on disk: %2").arg(m_what, logname::file(file));
    emit changed(file);
  }
}

} // namespace mitcad
