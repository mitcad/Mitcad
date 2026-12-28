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
// order asked for; one that failed is not kept, and a kept one stays as it
// was. Nothing is fetched while MitCad Cloud is off (the caller's
// CloudCommunity says so, setEnabled). Only http(s) addresses, at most 8 MB, no data for
// 30 seconds ends a request.
//
// The account's sign-in and the service's refusals (mitcad#7304):
// - A picture at the service's own address (scheme, host and port) is asked
//   for with the account's sign-in (SignIn), asked of the core for each
//   request. It never goes to another host: redirects are followed here, a
//   request to another address carries none, nor does one after it. A
//   sign-in the service refuses (401) is renewed once; without one the
//   picture is asked for as by anybody.
// - After a `429` no picture is asked of that service before its
//   `Retry-After` has passed (60 seconds without one, an hour at the most),
//   by Update and in another window neither. What is wanted meanwhile waits,
//   the refused pictures first, and is asked for by itself once the time is
//   up, those shown (setShown) before the others.
// - One that failed for another reason is not asked for again within five
//   minutes, in any window, unless `again`.
//
// Logs "Library preview fetched: <library>/<component>" (written now),
// "Library preview unchanged: <library>/<component>" (a 304), "Library
// preview not fetched: <library>/<component>" (never the address) and, once
// per wait, "Library previews refused as too many requests: none asked for
// in the next <n> s" for the UI tests; never a sign-in.

#include <functional>
#include <utility>

#include <QByteArray>
#include <QList>
#include <QObject>
#include <QSet>
#include <QString>
#include <QUrl>

class QNetworkAccessManager;
class QNetworkReply;
class QTimer;

namespace mitcad {

class LibraryPreviews : public QObject {
  Q_OBJECT

public:
  // The account's sign-in for the pictures of `service` (its address).
  struct SignIn {
    QString service;
    // `done`, at once or later, with the access token, "" without an
    // account or when it could not be renewed. `refused`: the one the
    // service just refused ("" none), so a new one is needed.
    std::function<void(const QString& refused, std::function<void(const QString& token)> done)> ask;
  };

  explicit LibraryPreviews(QObject* parent = nullptr);

  // The folder the previews are kept in (the app's cache folder).
  static QString folder();
  // Where the validators of the picture kept at `path` are kept: the
  // `<key>.json` beside its `<key>.png` (`etag`, `last_modified`).
  static QString validatorsPath(const QString& path);
  // How many seconds a refusal's `Retry-After` asks to wait: a number of
  // seconds or a date; 60 without one or when it is neither, 1 to 3600.
  static int retryAfterSeconds(const QByteArray& retryAfter);

  // Without one (as at first) every picture is asked for without a sign-in.
  void setSignIn(SignIn signIn) { m_signIn = std::move(signIn); }
  // Whether pictures may be asked for now (MitCad Cloud is on): those still
  // waiting once it is false are given up. Without it always.
  void setEnabled(std::function<bool()> enabled) { m_enabled = std::move(enabled); }
  // The files (fetch's `path`) of the pictures in sight now: asked as a
  // wait ends.
  void setShown(std::function<QSet<QString>()> shown) { m_shown = std::move(shown); }

  // The picture at `address` kept at `path`: `done` with the path once it
  // is there ("" when it could not be fetched and none is kept) and
  // whether its file was written now (a new or changed picture). A kept
  // one is asked for only when `again`, as one that failed within the last
  // five minutes. `label` names it in the log.
  void fetch(const QString& address, const QString& path, const QString& label, bool again,
             std::function<void(const QString& path, bool written)> done);

private:
  using Done = std::function<void(const QString&, bool)>;
  struct Job {
    QString address;
    QString path;
    QString label;
    QList<Done> done;
    // The sign-in the service refused ("" none), and whether the one after
    // it was refused as well: then without.
    QString refused;
    bool withoutSignIn = false;
  };
  enum class Outcome { Written, Unchanged, Failed };
  // The running job of `path`, null when there is none.
  Job* running(const QString& path);
  void next();
  // The wait before the first of the waiting pictures may be asked for, in
  // milliseconds: 0 at once (also when none waits).
  qint64 waitLeft() const;
  // The running job of `path` asked for: with the sign-in when its address
  // is the service's.
  void start(const QString& path);
  // One request of it: `token` goes only to the service's own address.
  void send(const QString& path, const QUrl& url, const QString& token, int redirects);
  void answered(const QString& path, QNetworkReply* reply, const QString& token, int redirects);
  // The running job of `path` back to the front of the waiting ones.
  void putBack(const QString& path);
  void finish(const QString& path, Outcome outcome);

  QNetworkAccessManager* m_network = nullptr;
  QTimer* m_wait = nullptr; // until the service may be asked again
  bool m_waited = false;    // pictures waited since the last one was asked for
  SignIn m_signIn;
  std::function<bool()> m_enabled;
  std::function<QSet<QString>()> m_shown;
  QList<Job> m_waiting;
  QList<Job> m_running;
  static constexpr int kAtOnce = 4;
};

} // namespace mitcad
