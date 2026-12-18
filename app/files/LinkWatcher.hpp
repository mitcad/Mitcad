// SPDX-License-Identifier: MIT
#pragma once

#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QTimer>

class QFileSystemWatcher;

namespace mitcad {

// Watches the files of a design's linked designs (mitcad#1416): changed()
// once a file stopped changing for a moment. A save writes a temporary file
// and renames it over the old one, which a watcher sees as the file
// removed: the file is watched again as soon as it is back. Nothing is
// read or updated here; the window asks the model what changed.
//
// The open design's own file and its owner file are watched the same way
// (mitcad#5170, DesignFileWatch.hpp, DesignFileLock.hpp), each with a
// watcher and a name of its own in the log.
//
// Logged: `Linked files watched: <n>` when the files change, `Linked file
// changed on disk: <file>` (`Design file`, `Design lock file`: `what`).
class LinkWatcher : public QObject {
  Q_OBJECT

public:
  explicit LinkWatcher(QObject* parent = nullptr, const QString& what = QStringLiteral("Linked file"));

  // The files to watch (absolute paths); the others are no longer watched.
  void setFiles(const QStringList& files);
  const QStringList& files() const { return m_files; }

signals:
  void changed(const QString& file);
  // A watched file is gone (and did not come back within the moment).
  void removed(const QString& file);

private:
  void touched(const QString& file);
  void settle();

  QString m_what; // in the log
  QFileSystemWatcher* m_watcher = nullptr;
  QStringList m_files;
  QSet<QString> m_pending;
  QTimer m_settle;
};

} // namespace mitcad
