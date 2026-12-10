// SPDX-License-Identifier: MIT
#include "LibraryPreviews.hpp"

#include <utility>

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QImage>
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

} // namespace

LibraryPreviews::LibraryPreviews(QObject* parent) : QObject(parent), m_network(new QNetworkAccessManager(this)) {}

QString LibraryPreviews::folder() {
  return QStandardPaths::writableLocation(QStandardPaths::CacheLocation);
}

void LibraryPreviews::fetch(const QString& address, const QString& path, const QString& label,
                            std::function<void(const QString&)> done) {
  if (path.isEmpty()) {
    done(QString());
    return;
  }
  // Kept on this computer already: no request.
  if (QFileInfo(path).isFile()) {
    done(path);
    return;
  }
  const QUrl url(address);
  if (!url.isValid() || (url.scheme() != QLatin1String("https") && url.scheme() != QLatin1String("http"))) {
    done(QString());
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
    QNetworkReply* reply = m_network->get(request);
    const QString path = job.path;
    connect(reply, &QNetworkReply::downloadProgress, reply, [reply](qint64 received, qint64) {
      if (received > kMaxBytes) {
        reply->abort();
      }
    });
    connect(reply, &QNetworkReply::finished, this, [this, reply, path] {
      reply->deleteLater();
      bool kept = false;
      if (reply->error() == QNetworkReply::NoError) {
        const QByteArray data = reply->readAll();
        // Only a picture is kept: an error page is not.
        if (data.size() <= kMaxBytes && !QImage::fromData(data).isNull()) {
          QDir().mkpath(QFileInfo(path).absolutePath());
          QSaveFile file(path);
          kept = file.open(QIODevice::WriteOnly) && file.write(data) == data.size() && file.commit();
        }
      }
      finish(path, kept);
    });
  }
}

void LibraryPreviews::finish(const QString& path, bool kept) {
  QList<std::function<void(const QString&)>> waiting;
  QString label;
  for (int i = 0; i < m_running.size(); ++i) {
    if (m_running.at(i).path == path) {
      const Job job = m_running.takeAt(i);
      waiting = job.done;
      label = job.label;
      break;
    }
  }
  qInfo().noquote() << QStringLiteral("Library preview %1: %2")
                           .arg(kept ? QStringLiteral("fetched") : QStringLiteral("not fetched"), label);
  for (const auto& done : std::as_const(waiting)) {
    done(kept ? path : QString());
  }
  next();
}

} // namespace mitcad
