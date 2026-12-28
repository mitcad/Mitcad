// SPDX-License-Identifier: MIT
#include "LibraryPreviews.hpp"

#include <algorithm>
#include <utility>

#include <QCoreApplication>
#include <QDate>
#include <QDateTime>
#include <QDeadlineTimer>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QPointer>
#include <QSaveFile>
#include <QStandardPaths>
#include <QTime>
#include <QTimeZone>
#include <QTimer>
#include <QUrl>
#include <QtLogging>

namespace mitcad {
namespace {

constexpr qint64 kMaxBytes = 8 * 1024 * 1024;
constexpr qint64 kMaxValidatorBytes = 64 * 1024;
constexpr int kMaxRedirects = 10;
constexpr int kWaitSeconds = 60;            // a 429 without Retry-After
constexpr int kMaxWaitSeconds = 3600;       // the longest one respected
constexpr qint64 kFailedMs = 5 * 60 * 1000; // a failed picture not asked for again

// What the service answered, for every window (mitcad#7304), on the UI
// thread: until when it wants no picture asked, by its origin, and until
// when a picture that failed is not asked for again, by its file.
struct Refusals {
  QHash<QString, QDeadlineTimer> services;
  QHash<QString, QDeadlineTimer> pictures;
};

Refusals& refusals() {
  static Refusals kept;
  return kept;
}

bool isWeb(const QUrl& url) {
  return url.isValid() && (url.scheme() == QLatin1String("https") || url.scheme() == QLatin1String("http"));
}

// An address's scheme, host and port ("" for one that is none).
QString originOf(const QUrl& url) {
  if (!isWeb(url) || url.host().isEmpty()) {
    return {};
  }
  const int port = url.port(url.scheme() == QLatin1String("https") ? 443 : 80);
  return QStringLiteral("%1://%2:%3").arg(url.scheme(), url.host()).arg(port);
}

// How long the service of `address` wants no picture asked, in milliseconds
// (0: it may be asked).
qint64 refusedFor(const QString& address) {
  const auto found = refusals().services.constFind(originOf(QUrl(address)));
  return found == refusals().services.constEnd() ? 0 : std::max<qint64>(0, found->remainingTime());
}

// The service of `address` refused a picture as one too many: the longest
// wait asked for counts, told once while it lasts.
void refuse(const QString& address, int seconds) {
  QDeadlineTimer& until = refusals().services[originOf(QUrl(address))];
  const qint64 left = std::max<qint64>(0, until.remainingTime());
  if (left == 0) {
    qInfo().noquote() << QStringLiteral("Library previews refused as too many requests: none asked for in the next %1 s")
                             .arg(seconds);
  }
  if (const qint64 wanted = seconds * qint64{1000}; wanted >= left) {
    until = QDeadlineTimer(wanted, Qt::PreciseTimer);
  }
}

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

LibraryPreviews::LibraryPreviews(QObject* parent)
    : QObject(parent), m_network(new QNetworkAccessManager(this)), m_wait(new QTimer(this)) {
  m_wait->setSingleShot(true);
  // Never before the time is up.
  m_wait->setTimerType(Qt::PreciseTimer);
  connect(m_wait, &QTimer::timeout, this, &LibraryPreviews::next);
}

QString LibraryPreviews::folder() {
  return QStandardPaths::writableLocation(QStandardPaths::CacheLocation);
}

QString LibraryPreviews::validatorsPath(const QString& path) {
  const QFileInfo picture(path);
  return picture.dir().filePath(picture.completeBaseName() + QStringLiteral(".json"));
}

int LibraryPreviews::retryAfterSeconds(const QByteArray& retryAfter) {
  const QByteArray value = retryAfter.trimmed();
  if (!value.isEmpty() && std::all_of(value.cbegin(), value.cend(), [](char c) { return c >= '0' && c <= '9'; })) {
    bool read = false;
    const qint64 seconds = value.toLongLong(&read);
    // More digits than a number holds is a long time too.
    return read ? static_cast<int>(std::clamp<qint64>(seconds, 1, kMaxWaitSeconds)) : kMaxWaitSeconds;
  }
  // An HTTP date: "Sun, 27 Dec 2026 10:00:00 GMT", its day and its time
  // apart, as no local time takes part.
  const QString text = QString::fromLatin1(value);
  const QDate day = QLocale::c().toDate(text.left(16), QStringLiteral("ddd, dd MMM yyyy"));
  const QTime time = QTime::fromString(text.mid(17, 8), QStringLiteral("HH:mm:ss"));
  if (!day.isValid() || !time.isValid() || text.mid(25) != QLatin1String(" GMT")) {
    return kWaitSeconds;
  }
  const QDateTime until(day, time, QTimeZone::utc());
  const qint64 ms = QDateTime::currentDateTimeUtc().msecsTo(until);
  return static_cast<int>(std::clamp<qint64>((ms + 999) / 1000, 1, kMaxWaitSeconds));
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
  if (!isWeb(QUrl(address))) {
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
  // It failed a moment ago (mitcad#7304): only its tile is listed again.
  if (!again && !refusals().pictures.value(path, QDeadlineTimer(0)).hasExpired()) {
    done(QString(), false);
    return;
  }
  Job job;
  job.address = address;
  job.path = path;
  job.label = label;
  job.done << std::move(done);
  m_waiting << job;
  next();
}

LibraryPreviews::Job* LibraryPreviews::running(const QString& path) {
  const auto found =
      std::find_if(m_running.begin(), m_running.end(), [&path](const Job& job) { return job.path == path; });
  return found == m_running.end() ? nullptr : &*found;
}

qint64 LibraryPreviews::waitLeft() const {
  qint64 least = -1;
  for (const Job& job : m_waiting) {
    const qint64 left = refusedFor(job.address);
    least = least < 0 ? left : std::min(least, left);
  }
  return std::max<qint64>(0, least);
}

void LibraryPreviews::next() {
  // Turned off while they waited: none is asked for.
  if (m_enabled && !m_enabled()) {
    const QList<Job> dropped = std::exchange(m_waiting, {});
    for (const Job& job : dropped) {
      const QString kept = QFileInfo(job.path).isFile() ? job.path : QString();
      for (const Done& done : job.done) {
        done(kept, false);
      }
    }
    return;
  }
  if (const qint64 left = waitLeft(); left > 0) {
    m_waited = true;
    m_wait->start(static_cast<int>(left) + 1);
    return;
  }
  // The wait is over (mitcad#7304): the pictures in sight first.
  if (std::exchange(m_waited, false) && m_shown) {
    const QSet<QString> shown = m_shown();
    std::stable_partition(m_waiting.begin(), m_waiting.end(),
                          [&shown](const Job& job) { return shown.contains(job.path); });
  }
  while (m_running.size() < kAtOnce) {
    const auto job = std::find_if(m_waiting.begin(), m_waiting.end(),
                                  [](const Job& waiting) { return refusedFor(waiting.address) == 0; });
    if (job == m_waiting.end()) {
      break;
    }
    const QString path = job->path;
    m_running << *job;
    m_waiting.erase(job);
    start(path);
  }
}

void LibraryPreviews::start(const QString& path) {
  const Job* job = running(path);
  if (job == nullptr) {
    return;
  }
  const QUrl url(job->address);
  if (!m_signIn.ask || job->withoutSignIn || originOf(url) != originOf(QUrl(m_signIn.service))) {
    send(path, url, QString(), 0);
    return;
  }
  const QPointer<LibraryPreviews> self = this;
  // A copy: the answer may come at once, and change the jobs.
  const QString refused = job->refused;
  m_signIn.ask(refused, [self, path, url](const QString& token) {
    if (self == nullptr || self->running(path) == nullptr) {
      return;
    }
    // Refused as one too many while the sign-in was asked for.
    if (refusedFor(url.toString()) > 0) {
      self->putBack(path);
      self->next();
      return;
    }
    self->send(path, url, token, 0);
  });
}

void LibraryPreviews::send(const QString& path, const QUrl& url, const QString& token, int redirects) {
  QNetworkRequest request{url};
  request.setTransferTimeout(30000);
  // Followed by answered(), which leaves the sign-in out of a request to
  // another address.
  request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
  request.setHeader(QNetworkRequest::UserAgentHeader,
                    QStringLiteral("MitCad/%1").arg(QCoreApplication::applicationVersion()));
  if (!token.isEmpty()) {
    request.setRawHeader("Authorization", "Bearer " + token.toLatin1());
  }
  // A kept picture asked again (mitcad#4684): only a changed one is sent.
  if (QFileInfo(path).isFile()) {
    const Validators validators = readValidators(path);
    if (!validators.etag.isEmpty()) {
      request.setRawHeader("If-None-Match", validators.etag);
    } else if (!validators.lastModified.isEmpty()) {
      request.setRawHeader("If-Modified-Since", validators.lastModified);
    }
  }
  QNetworkReply* reply = m_network->get(request);
  connect(reply, &QNetworkReply::downloadProgress, reply, [reply](qint64 received, qint64) {
    if (received > kMaxBytes) {
      reply->abort();
    }
  });
  connect(reply, &QNetworkReply::finished, this, [this, reply, path, token, redirects] {
    reply->deleteLater();
    answered(path, reply, token, redirects);
  });
}

void LibraryPreviews::answered(const QString& path, QNetworkReply* reply, const QString& token, int redirects) {
  Job* job = running(path);
  if (job == nullptr) {
    return;
  }
  const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
  // Too many requests: none before the time it names (mitcad#7304).
  if (status == 429) {
    refuse(job->address, retryAfterSeconds(reply->rawHeader("Retry-After")));
    putBack(path);
    next();
    return;
  }
  // The sign-in refused: a new one, once, then without.
  if (status == 401 && !token.isEmpty()) {
    job->withoutSignIn = !job->refused.isEmpty();
    job->refused = token;
    start(path);
    return;
  }
  const QUrl target = reply->attribute(QNetworkRequest::RedirectionTargetAttribute).toUrl();
  if (status >= 300 && status < 400 && status != 304 && !target.isEmpty()) {
    const QUrl from = reply->url();
    const QUrl to = from.resolved(target);
    const bool lessSafe = from.scheme() == QLatin1String("https") && to.scheme() != QLatin1String("https");
    if (!isWeb(to) || lessSafe || redirects >= kMaxRedirects) {
      finish(path, Outcome::Failed);
      return;
    }
    send(path, to, originOf(to) == originOf(from) ? token : QString(), redirects + 1);
    return;
  }
  Outcome outcome = Outcome::Failed;
  if (status == 304) {
    // Not modified: the kept picture is the service's.
    outcome = QFileInfo(path).isFile() ? Outcome::Unchanged : Outcome::Failed;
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
}

void LibraryPreviews::putBack(const QString& path) {
  for (int i = 0; i < m_running.size(); ++i) {
    if (m_running.at(i).path == path) {
      m_waiting.prepend(m_running.takeAt(i));
      return;
    }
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
  // Not asked for again at once only because its tile is listed again.
  QHash<QString, QDeadlineTimer>& failed = refusals().pictures;
  if (outcome == Outcome::Failed) {
    failed.insert(path, QDeadlineTimer(kFailedMs));
  } else {
    failed.remove(path);
  }
  // A failed fetch keeps the picture kept before, if any.
  const QString shown = QFileInfo(path).isFile() ? path : QString();
  const bool written = outcome == Outcome::Written;
  for (const auto& done : std::as_const(waiting)) {
    done(shown, written);
  }
  next();
}

} // namespace mitcad
