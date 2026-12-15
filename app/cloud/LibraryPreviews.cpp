// SPDX-License-Identifier: MIT
#include "LibraryPreviews.hpp"

#include <utility>

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QSaveFile>
#include <QStandardPaths>
#include <QUrl>
#include <QtLogging>

namespace mitcad {
namespace {

constexpr qint64 kMaxBytes = 8 * 1024 * 1024;
constexpr qint64 kMaxValidatorBytes = 64 * 1024;

// What tells whether the service's picture changed since it was kept
// (mitcad#4684): its ETag and Last-Modified as the service sent them.
struct Validators {
  QByteArray etag;
  QByteArray lastModified;
};

Validators readValidators(const QString& path) {
  QFile file(LibraryPreviews::validatorsPath(path));
  if (!file.open(QIODevice::ReadOnly) || file.size() > kMaxValidatorBytes) {
    return {};
  }
  const QJsonObject kept = QJsonDocument::fromJson(file.readAll()).object();
  return {kept.value(QStringLiteral("etag")).toString().toLatin1(),
          kept.value(QStringLiteral("last_modified")).toString().toLatin1()};
}

// Written after the picture: a picture without them (kept by an earlier
// MitCad, or the write failed) is fetched again on Update.
void writeValidators(const QString& path, const QNetworkReply& reply) {
  const QJsonObject kept{{QStringLiteral("etag"), QString::fromLatin1(reply.rawHeader("ETag").trimmed())},
                         {QStringLiteral("last_modified"),
                          QString::fromLatin1(reply.rawHeader("Last-Modified").trimmed())}};
  const QByteArray data = QJsonDocument(kept).toJson(QJsonDocument::Compact);
  QSaveFile file(LibraryPreviews::validatorsPath(path));
  if (!file.open(QIODevice::WriteOnly) || file.write(data) != data.size() || !file.commit()) {
    qWarning().noquote() << QStringLiteral("Library preview: its validators not kept");
  }
}

} // namespace

LibraryPreviews::LibraryPreviews(QObject* parent) : QObject(parent), m_network(new QNetworkAccessManager(this)) {}

QString LibraryPreviews::folder() {
  return QStandardPaths::writableLocation(QStandardPaths::CacheLocation);
}

QString LibraryPreviews::validatorsPath(const QString& path) {
  const QFileInfo picture(path);
  return picture.dir().filePath(picture.completeBaseName() + QStringLiteral(".json"));
}

void LibraryPreviews::fetch(const QString& address, const QString& path, const QString& label, bool again,
                            std::function<void(const QString&, bool)> done) {
  if (path.isEmpty()) {
    done(QString(), false);
    return;
  }
  // Kept on this computer already: no request, unless asked again.
  const bool kept = QFileInfo(path).isFile();
  if (kept && !again) {
    done(path, false);
    return;
  }
  const QUrl url(address);
  if (!url.isValid() || (url.scheme() != QLatin1String("https") && url.scheme() != QLatin1String("http"))) {
    done(kept ? path : QString(), false);
    return;
  }
  // Asked for again while it waits or is fetched: told with the first.
  for (QList<Job>* jobs : {&m_waiting, &m_running}) {
    for (Job& job : *jobs) {
      if (job.path == path) {
        job.done << std::move(done);
        return;
      }
    }
  }
  Job job;
  job.address = address;
  job.path = path;
  job.label = label;
  job.done << std::move(done);
  m_waiting << job;
  next();
}

void LibraryPreviews::next() {
  while (m_running.size() < kAtOnce && !m_waiting.isEmpty()) {
    const Job job = m_waiting.takeFirst();
    m_running << job;
    QNetworkRequest request{QUrl(job.address)};
    request.setTransferTimeout(30000);
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::NoLessSafeRedirectPolicy);
    request.setHeader(QNetworkRequest::UserAgentHeader,
                      QStringLiteral("MitCad/%1").arg(QCoreApplication::applicationVersion()));
    // A kept picture asked again (mitcad#4684): only a changed one is sent.
    const bool kept = QFileInfo(job.path).isFile();
    if (kept) {
      const Validators validators = readValidators(job.path);
      if (!validators.etag.isEmpty()) {
        request.setRawHeader("If-None-Match", validators.etag);
      } else if (!validators.lastModified.isEmpty()) {
        request.setRawHeader("If-Modified-Since", validators.lastModified);
      }
    }
    QNetworkReply* reply = m_network->get(request);
    const QString path = job.path;
    connect(reply, &QNetworkReply::downloadProgress, reply, [reply](qint64 received, qint64) {
      if (received > kMaxBytes) {
        reply->abort();
      }
    });
    connect(reply, &QNetworkReply::finished, this, [this, reply, path, kept] {
      reply->deleteLater();
      const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
      Outcome outcome = Outcome::Failed;
      if (status == 304) {
        // Not modified: the kept picture is the service's.
        outcome = kept && QFileInfo(path).isFile() ? Outcome::Unchanged : Outcome::Failed;
      } else if (reply->error() == QNetworkReply::NoError) {
        const QByteArray data = reply->readAll();
        // Only a picture is kept: an error page is not, and a kept one
        // stays as it was.
        if (data.size() <= kMaxBytes && !QImage::fromData(data).isNull()) {
          QDir().mkpath(QFileInfo(path).absolutePath());
          QSaveFile file(path);
          if (file.open(QIODevice::WriteOnly) && file.write(data) == data.size() && file.commit()) {
            writeValidators(path, *reply);
            outcome = Outcome::Written;
          }
        }
      }
      finish(path, outcome);
    });
  }
}

void LibraryPreviews::finish(const QString& path, Outcome outcome) {
  QList<Done> waiting;
  QString label;
  for (int i = 0; i < m_running.size(); ++i) {
    if (m_running.at(i).path == path) {
      const Job job = m_running.takeAt(i);
      waiting = job.done;
      label = job.label;
      break;
    }
  }
  QString said = QStringLiteral("not fetched");
  if (outcome == Outcome::Written) {
    said = QStringLiteral("fetched");
  } else if (outcome == Outcome::Unchanged) {
    said = QStringLiteral("unchanged");
  }
  qInfo().noquote() << QStringLiteral("Library preview %1: %2").arg(said, label);
  // A failed fetch keeps the picture kept before, if any.
  const QString shown = QFileInfo(path).isFile() ? path : QString();
  const bool written = outcome == Outcome::Written;
  for (const auto& done : std::as_const(waiting)) {
    done(shown, written);
  }
  next();
}

} // namespace mitcad
