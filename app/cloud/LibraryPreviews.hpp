// SPDX-License-Identifier: MIT
#pragma once

// The pictures of the Community library's components before their library is
// fetched (mitcad#4070): the catalogue's `preview_url` of a component, a
// public PNG of the service, kept on this computer
// (cloudlibrary::previewPath under the app's cache folder). One kept already
// is not fetched again; at most four are fetched at a time, in the order
// asked for; one that failed is not kept, so the next ask fetches it again.
// Nothing is fetched while MitCad Cloud is off (the caller's CloudCommunity
// says so). Only http(s) addresses, at most 8 MB, no data for 30 seconds
// ends a request.
//
// Logs "Library preview fetched: <library>/<component>" and "Library preview
// not fetched: <library>/<component>" (never the address) for the UI tests.

#include <functional>

#include <QList>
#include <QObject>
#include <QString>

class QNetworkAccessManager;

namespace mitcad {

class LibraryPreviews : public QObject {
  Q_OBJECT

public:
  explicit LibraryPreviews(QObject* parent = nullptr);

  // The folder the previews are kept in (the app's cache folder).
  static QString folder();
  // The picture at `address` kept at `path`: `done` with the path once it
  // is there, "" when it could not be fetched. `label` names it in the log.
  void fetch(const QString& address, const QString& path, const QString& label,
             std::function<void(const QString& path)> done);

private:
  struct Job {
    QString address;
    QString path;
    QString label;
    QList<std::function<void(const QString&)>> done;
  };
  void next();
  void finish(const QString& path, bool kept);

  QNetworkAccessManager* m_network = nullptr;
  QList<Job> m_waiting;
  QList<Job> m_running;
  static constexpr int kAtOnce = 4;
};

} // namespace mitcad
