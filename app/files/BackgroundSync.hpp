// SPDX-License-Identifier: MIT
#pragma once

// Git projects follow their remote by themselves (mitcad#2348): the
// background sync of the listed git projects that are not open, one for the
// whole application.
//
// - **Which.** The git projects (ProjectRow::Kind::Cloud) as the Start page
//   last read them (setProjects), except those that a window has as its
//   current project: that window's remote work (files/RemoteController)
//   checks it and takes its newer versions when its designs allow.
// - **When.** Each one at the Start page's show, then at the project's own
//   check interval (Project Settings, else Preferences › Cloud; 0 never),
//   one at a time, each in its project's version queue
//   (files/VersionQueue.hpp), off the UI thread (files/RemoteTask.hpp).
// - **What.** The version history's `background_sync`: a fetch, then the
//   remote's newer versions taken by a fast-forward (with "Get newer
//   versions automatically" on: Project Settings, else Preferences), or the
//   versions that wait sent (with "Send each version at once"), only when
//   nothing local is in the way; else nothing changes, and the project's
//   marks say why in their tooltip (state()).
// - **Told.** Logged ("Background sync: Shop took 2 versions", "Background
//   sync: Shop left: local changes: …"), never a dialog; projectSynced()
//   lets the windows read their Projects panel and Start page again.
//
// MITCAD_TEST_BACKGROUND_SYNC_SECONDS (tests): every listed project synced
// again after that many seconds instead of its interval.

#include <functional>
#include <vector>

#include <QDateTime>
#include <QHash>
#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../projects/ProjectRowText.hpp"
#include "../projects/ProjectsTree.hpp"

class QTimer;

namespace mitcad {

class RemoteTask;

class BackgroundSync : public QObject {
  Q_OBJECT

public:
  // The application's one (made with the first window, the application's
  // child).
  static BackgroundSync& instance();

  // A window and its current project's folder ("" none): that project is
  // not synced here while the window has it. Forgotten with the window.
  void addWindow(QObject* window, std::function<QString()> currentRoot);
  // The projects listed (the Start page's read); `shown`: read for the
  // page's show, so every git project is synced now.
  void setProjects(const QVector<ProjectRow>& projects, bool shown);

  // What the last background sync of the project in `root` left for its
  // marks: the failure's class ("" none) and why it changed nothing, in
  // words ("" nothing to tell).
  struct State {
    QString problem;
    QString words;
  };
  State state(const QString& root) const;

signals:
  // A background sync of the project in `root` ended (`changed`: it took
  // or sent versions): its marks again.
  void projectSynced(const QString& root, bool changed);

private:
  explicit BackgroundSync(QObject* parent);
  struct Entry {
    QString root;
    QString name;
    QDateTime last; // the last background sync (invalid: none yet)
    int minutes = 10; // the project's check interval, as its last sync read it
    QJsonObject answer; // its answer
  };
  // The projects that are due go to the line, the next one starts.
  void queueDue();
  void runNext();
  void finished(const QString& key, const QJsonObject& answer);
  bool isOpen(const QString& root) const;

  QHash<QString, Entry> m_entries; // by VersionQueue::keyOf of the root
  QStringList m_line;              // the keys waiting, in order
  QPointer<RemoteTask> m_task;
  QString m_running; // its key
  QTimer* m_tick = nullptr;
  std::vector<std::pair<QPointer<QObject>, std::function<QString()>>> m_windows;
};

// The marks of a project that is not the window's current one (the Start
// page's and the Projects panel's rows): its sync state from its local
// references (projectMarks), with the failure of its last background sync
// and, in the tooltip, why it changed nothing.
RowMarks backgroundMarks(const ProjectRow& row);

} // namespace mitcad
