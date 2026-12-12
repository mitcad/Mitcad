// SPDX-License-Identifier: MIT
#pragma once

// Automatic updates (mitcad#9): the requests, with Qt Network. HTTPS only;
// redirects are followed from HTTPS to HTTPS and no further. The requests
// tell nothing but Mitcad's version, the platform and the channel (the
// User-Agent): no cookies, no cache, no languages. What a response says is
// read and verified by the core (core/update), never here.

#include <memory>

#include <QByteArray>
#include <QFile>
#include <QList>
#include <QObject>
#include <QPointer>
#include <QSslCertificate>
#include <QString>

#include "UpdateOffer.hpp"
#include "UpdateSettings.hpp"

class QNetworkAccessManager;
class QNetworkReply;
class QUrl;

namespace mitcad {

struct UpdateWalk;
struct UpdateNotesWalk;

class UpdateClient : public QObject {
  Q_OBJECT

public:
  explicit UpdateClient(UpdateSource source, QObject* parent = nullptr);
  ~UpdateClient() override;

  const UpdateSource& source() const { return m_source; }

  // Finds the release to offer (mitcad#3460, docs/updates.md): the stable
  // channel reads the latest release's manifest, and when that release has
  // no download for this platform that can be installed (none, or its
  // manifest expired), GitHub's list of releases and the manifests of the
  // releases below it; the pre-release channel reads the list first. The
  // manifests are read the highest version first, up to the first install
  // candidate; without one, the newest release is told as it is. Then
  // checked() or failed().
  void check(UpdateSettings::Channel channel, const QString& skippedVersion);
  // Downloads the offer's file into `path`: progress(), then downloaded() or
  // failed(); a failed or cancelled download leaves no file.
  void download(const UpdateOffer& offer, const QString& path);
  // Stops a check or a download: neither signal follows.
  void cancel();
  bool busy() const { return m_reply != nullptr; }

  // The notes of the releases since the installed version (mitcad#4362,
  // docs/updates.md): GitHub's list of releases (releasesUrl, kNotesPerPage
  // a page), the next page from each reply's Link header while core/update
  // asks for it, on the last check's channel; the releases above the
  // installed version up to and including `offered`. Then releaseNotesRead()
  // with core/update's JSON (update_notes_new's notes()) or
  // releaseNotesFailed(). Apart from a check or a download, which go on.
  void readReleaseNotes(const QString& offered);
  bool readingReleaseNotes() const { return m_notesReply != nullptr; }

signals:
  void checked(const UpdateOffer& offer);
  void progress(qint64 received, qint64 total);
  void downloaded(const QString& path);
  void failed(const QString& message);
  void releaseNotesRead(const QString& json);
  void releaseNotesFailed(const QString& message);

private:
  enum class Step { Releases, Manifest, Download };

  QNetworkAccessManager* network();
  // A GET of an HTTPS address; null with failed() emitted otherwise.
  QNetworkReply* get(const QUrl& url, const QByteArray& accept = QByteArray());
  void fetch(const QString& url, Step step);
  void onFinished(QNetworkReply* reply, Step step);
  void readManifest(const QByteArray& data);
  // The list of releases read (or not): its candidates are read next.
  void readReleases(const QByteArray& data);
  // A request or a manifest failed: a manifest of the list is skipped (its
  // message kept) and the next one read; the stable channel's list after
  // the latest release leaves that release's answer; anything else fails.
  void stepFailed(Step step, const QString& message);
  void nextCandidate();
  void finishWalk();
  void fail(const QString& message);
  // The release notes' pages (readReleaseNotes).
  void fetchNotes(const QUrl& url);
  void onNotesFinished(QNetworkReply* reply);
  void notesFailed(const QString& message);

  UpdateSource m_source;
  QList<QSslCertificate> m_testCertificates;
  QNetworkAccessManager* m_network = nullptr;
  QPointer<QNetworkReply> m_reply;
  UpdateSettings::Channel m_channel = UpdateSettings::Channel::Stable;
  QString m_skipped;
  // The check's walk over the releases (UpdateClient.cpp).
  std::unique_ptr<UpdateWalk> m_walk;
  // The download.
  QFile m_file;
  qint64 m_expected = 0;
  // The release notes being read (readReleaseNotes).
  QPointer<QNetworkReply> m_notesReply;
  std::unique_ptr<UpdateNotesWalk> m_notes;
};

} // namespace mitcad
