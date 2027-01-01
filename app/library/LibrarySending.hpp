// SPDX-License-Identifier: MIT
#pragma once

// A library on its way to the Community library of MitCad Cloud
// (mitcad#8141), for Publish to Library and Submit to Community Library: the
// core says which components need a new 3D view (`library_views`), these are
// made one after another on a thread of their own
// (web::writeComponentViewOfFile), then the library is sent with them
// (`library_submit`). The window stays usable meanwhile. cancel() ends it at
// any time; until the last step has begun nothing at all has been sent, and
// a cancelled last step makes no version.
//
// A view that cannot be made stops nothing: the answer's `views.without`
// names the component (cloudlibrary::withoutText).
//
// Logs "Library sending: <id>: <n> 3D views made, <n> not made, <n> kept"
// and "Library sending: no 3D view of <component>: <why>".

#include <atomic>
#include <functional>
#include <memory>

#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QTimer>

class QTemporaryDir;

namespace mitcad {

class CloudCommunity;
class RemoteTask;

class LibrarySending : public QObject {
  Q_OBJECT

public:
  struct Library {
    QString dir;
    QString id;
    QString name; // for people
    QString notes;
  };
  LibrarySending(CloudCommunity* cloud, Library library, QObject* parent);
  // Still under way: cancelled, and a view being made ends by itself.
  ~LibrarySending() override;

  void start();
  void cancel();

signals:
  // What it is doing, in words.
  void progressed(const QString& text);
  // The end, once: library_submit's answer, or the error that came before
  // it; cancelled, one of the class "cancelled".
  void finished(const QJsonObject& answer);

private:
  void request(const QJsonObject& command, std::function<void(const QJsonObject& answer)> next);
  void makeViews(const QJsonObject& answer);
  void tellView();
  void submit(const QJsonArray& views);
  void finish(const QJsonObject& answer);

  QPointer<CloudCommunity> m_cloud;
  Library m_library;
  std::function<void()> m_cancelRequest;
  QPointer<RemoteTask> m_task;
  // The views' files, until they are sent.
  std::shared_ptr<QTemporaryDir> m_folder;
  // The names of the components whose views are made, and the one it is at.
  QStringList m_names;
  std::shared_ptr<std::atomic<int>> m_at;
  int m_told = -1;
  QTimer m_tick;
  bool m_submitting = false;
  bool m_done = false;
};

} // namespace mitcad
