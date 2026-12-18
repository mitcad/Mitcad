// SPDX-License-Identifier: MIT
#pragma once

#include <atomic>
#include <functional>
#include <memory>

#include <QObject>
#include <QString>
#include <QTimer>
#include <QtGlobal>

#include "DiskChange.hpp"

namespace mitcad {

class LinkWatcher;

// Watches the open design's own file (mitcad#5170): changedOnDisk() once
// for each content that is not the one the window opened or last saved. A
// save of the window's own is not one: its digest is the base then
// (AutosaveManager::baseChanged). Nothing is read into the design.
//
// The folder tells of a change (LinkWatcher, a file renamed over the
// watched one too); a network folder that does not is looked at every
// `pollMs` by the file's size and time. The file is read on a thread of its
// own (FileWorker.hpp).
//
// Logged: `Design file changed on disk: <file>` (each change the folder
// tells of), `Design changed outside this window: <file>` (told).
class DesignFileWatch : public QObject {
  Q_OBJECT

public:
  // `base`: the digest of the design's file as the window knows it.
  DesignFileWatch(std::function<QString()> base, int pollMs, QObject* parent = nullptr);
  ~DesignFileWatch() override;

  // The design's file (absolute; "" for none). `known`: the user knows
  // already that it may have changed (a recovered design): what it holds
  // now is not told.
  void watch(const QString& path, bool known);
  // The base is another one: a read under way is of the file before.
  void baseChanged();
  // Before the window writes the file: a reading under way ends (waited for
  // at most a second), as an open file cannot be renamed over on every
  // system. The next watch() reads it again.
  void stopReading();

signals:
  void changedOnDisk(const QString& path);

private:
  // What the worker read.
  struct Reading {
    FileStamp stamp;
    QString digest; // "" not read: as at the last look, gone or unreadable
    bool steady = true; // the file did not change while it was read
  };
  // `touched`: the folder told of a change; else only a file whose size or
  // time is another one is read.
  void look(bool touched);
  void read(const Reading& reading);
  void dropReading();

  std::function<QString()> m_base;
  QString m_path;
  bool m_known = false;
  ToldChanges m_told;
  FileStamp m_stamp; // as last read
  LinkWatcher* m_watcher = nullptr;
  QTimer m_poll;
  QTimer m_again; // a file that changed while it was read
  bool m_reading = false;
  bool m_readAgain = false;
  quint64 m_generation = 0;
  std::shared_ptr<std::atomic_bool> m_canceled; // the reading under way
};

} // namespace mitcad
