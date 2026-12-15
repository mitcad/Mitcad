// SPDX-License-Identifier: MIT
#pragma once

// The pictures of the Community library's components before their library is
// fetched (mitcad#4070): the catalogue's `preview_url` of a component, a
// public PNG of the service, kept on this computer
// (cloudlibrary::previewPath under the app's cache folder). One kept already
// is not fetched again, unless asked again (Update in Insert from Library,
// mitcad#4684): then the service is asked with the kept picture's
// validators, its `ETag` as `If-None-Match`, else its `Last-Modified` as
// `If-Modified-Since` (kept beside the picture, validatorsPath): a `304`
// keeps the file, a new picture replaces it; with neither validator the
// picture is fetched again. At most four are fetched at a time, in the
// order asked for; one that failed is not kept, so the next ask fetches it
// again, and a kept one stays as it was. Nothing is fetched while MitCad
// Cloud is off (the caller's CloudCommunity says so). Only http(s)
// addresses, at most 8 MB, no data for 30 seconds ends a request.
//
// Logs "Library preview fetched: <library>/<component>" (written now),
// "Library preview unchanged: <library>/<component>" (a 304) and "Library
// preview not fetched: <library>/<component>" (never the address) for the
// UI tests.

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
  // Where the validators of the picture kept at `path` are kept: the
  // `<key>.json` beside its `<key>.png` (`etag`, `last_modified`).
  static QString validatorsPath(const QString& path);
  // The picture at `address` kept at `path`: `done` with the path once it
  // is there ("" when it could not be fetched and none is kept) and
  // whether its file was written now (a new or changed picture). A kept
  // one is asked for only when `again`. `label` names it in the log.
  void fetch(const QString& address, const QString& path, const QString& label, bool again,
             std::function<void(const QString& path, bool written)> done);

private:
  using Done = std::function<void(const QString&, bool)>;
  struct Job {
    QString address;
    QString path;
    QString label;
    QList<Done> done;
  };
  enum class Outcome { Written, Unchanged, Failed };
  void next();
  void finish(const QString& path, Outcome outcome);

  QNetworkAccessManager* m_network = nullptr;
  QList<Job> m_waiting;
  QList<Job> m_running;
  static constexpr int kAtOnce = 4;
};

} // namespace mitcad
