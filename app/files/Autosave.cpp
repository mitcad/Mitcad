// SPDX-License-Identifier: MIT
#include "Autosave.hpp"

#include <algorithm>
#include <exception>
#include <optional>
#include <utility>

#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLockFile>
#include <QUuid>
#include <QtLogging>

#include "../framework/AppSettings.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/ShutdownSteps.hpp"
#include "RecoveryFiles.hpp"
#include "platform/MacChrome.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// A write that could not be made now (the model busy, the last write still
// going) is tried again this much later at most.
constexpr int kRetryMs = 5000;

} // namespace

AutosaveManager::AutosaveManager(QObject* parent)
    : QObject(parent), m_directory(recoveryDirectory()),
      m_session(QUuid::createUuid().toString(QUuid::WithoutBraces)),
      m_files(RecoveryFiles::make(m_directory, m_session)) {
  m_pool.setMaxThreadCount(1);
  connect(&m_timer, &QTimer::timeout, this, &AutosaveManager::tick);
  m_retry.setSingleShot(true);
  connect(&m_retry, &QTimer::timeout, this, &AutosaveManager::tick);
}

AutosaveManager::~AutosaveManager() {
  // The shutdown's steps (mitcad#2275): lines only once MitCad quits.
  shutdown::step(QStringLiteral("autosave: recovery files discarded"));
  m_timer.stop();
  if (m_keep) {
    // The user's session ended (writeNow): the files are the next start's
    // recovery; only the lock goes, as a killed session's would go stale.
    m_retry.stop();
    m_files->release();
    m_pool.waitForDone();
    shutdown::step(QStringLiteral("autosave: recovery files kept as the session ended"));
  } else {
    discard();
  }
  m_files->unlock();
  // Then its members: a write under way finishes (the writer's pool).
  shutdown::step(QStringLiteral("autosave: its writer finishes"));
}

void AutosaveManager::apply(const GeneralSettings& settings) {
  const int seconds = testAutosaveSeconds() > 0 ? testAutosaveSeconds() : settings.autosaveMinutes * 60;
  const bool enabled = settings.autosave && !m_directory.isEmpty();
  if (m_applied && enabled == m_enabled && (!enabled || m_timer.interval() == seconds * 1000)) {
    return; // the countdown goes on
  }
  m_applied = true;
  m_enabled = enabled;
  if (!enabled) {
    m_timer.stop();
    m_retry.stop();
    qDebug().noquote() << (m_directory.isEmpty() ? QStringLiteral("Autosave off: no recovery folder")
                                                 : QStringLiteral("Autosave off"));
    return;
  }
  m_timer.start(seconds * 1000);
  qDebug().noquote() << QStringLiteral("Autosave every %1 s to %2").arg(QString::number(seconds), m_directory);
}

void AutosaveManager::replaced() {
  discard();
  m_base = {};
  emit baseChanged();
}

void AutosaveManager::saved(const FileContent& content) {
  discard();
  m_base = content;
  emit baseChanged();
}

void AutosaveManager::saveSoon() {
  if (m_enabled) {
    m_retry.start(0);
  }
}

void AutosaveManager::recovered(const FileContent& base, const QString& session,
                                std::unique_ptr<QLockFile> lock) {
  releaseRecovered();
  m_base = base;
  m_recoveredSession = session;
  m_recoveredLock = std::move(lock);
  emit baseChanged();
}

void AutosaveManager::releaseRecovered() {
  if (m_recoveredSession.isEmpty()) {
    return;
  }
  removeSessionFiles(m_directory, m_recoveredSession);
  if (m_recoveredLock) {
    m_recoveredLock->unlock(); // removes the lock file
    m_recoveredLock.reset();
  }
  qDebug().noquote() << QStringLiteral("Recovered session %1 removed").arg(m_recoveredSession);
  m_recoveredSession.clear();
}

void AutosaveManager::retryLater() { m_retry.start(std::min(kRetryMs, m_timer.interval())); }

void AutosaveManager::tick() {
  m_retry.stop();
  if (!m_enabled || !state || !snapshot) {
    return;
  }
  const QString reason = blocked ? blocked() : QString();
  if (!reason.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Autosave skipped: %1").arg(reason);
    retryLater();
    return;
  }
  if (waits && waits()) {
    qDebug().noquote() << QStringLiteral("Autosave waits: the design is being read");
    retryLater();
    return;
  }
  if (m_writing) {
    retryLater(); // the last write is still going
    return;
  }
  State now;
  Snapshot taken;
  try {
    now = state();
    if (!now.modified) {
      // As on disk (saved, or undone back to that): nothing to recover.
      discard();
      return;
    }
    if (m_files->publishedRevision() == now.revision) {
      // Written, perhaps while the window did not answer: this session
      // keeps the recovered document now.
      releaseRecovered();
      return;
    }
    if (!m_files->lock()) {
      return;
    }
    ScopedTiming timing("autosave");
    taken = snapshot();
    timing.setDetail(QStringLiteral("%1 bytes").arg(taken.design.size()));
  } catch (const std::exception& e) {
    // Nothing may leave a timer's slot; the next tick tries again.
    qWarning().noquote() << QStringLiteral("Autosave failed: %1").arg(logname::text(QString::fromUtf8(e.what())));
    return;
  }
  // The results computed since the last save, taken with the snapshot
  // (mitcad#1796); a failure to take them does not hold the design back.
  std::function<QByteArray()> storeResults;
  try {
    if (results) {
      ScopedTiming timing("autosave results");
      storeResults = results();
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Autosave of results failed: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
  }
  QJsonObject about = aboutOf(taken.name, taken.path, now.revision);
  m_writing = true;
  const quint64 generation = m_generation;
  const quint64 revision = now.revision;
  const quint64 ticket = m_files->ticket();
  m_pool.start([this, generation, revision, ticket, files = m_files, directory = m_directory, name = taken.name,
                data = std::move(taken.design), about = std::move(about),
                storeResults = std::move(storeResults)]() mutable {
    const mac::ThreadQualityScope quality(mac::ThreadQuality::Utility);
    QString error;
    const bool ok = files->publish(ticket, revision, name, data, about, error);
    if (ok) {
      qDebug().noquote() << QStringLiteral("Autosaved %1: %2 bytes to %3")
                                .arg(logname::design(name), QString::number(data.size()), directory);
    } else {
      qWarning().noquote() << QStringLiteral("Autosave of %1 failed: %2")
                                  .arg(logname::design(name), logname::text(error));
    }
    // Then the results (the design first: it is what recovers the work).
    if (storeResults) {
      QByteArray stored;
      try {
        stored = storeResults();
      } catch (const std::exception& e) {
        qWarning().noquote() << QStringLiteral("Autosave of results failed: %1")
                                    .arg(logname::text(QString::fromUtf8(e.what())));
      }
      if (!stored.isEmpty()) {
        QMetaObject::invokeMethod(
            this,
            [this, stored] {
              if (resultsStored) {
                resultsStored(stored);
              }
            },
            Qt::QueuedConnection);
      }
    }
    QMetaObject::invokeMethod(
        this, [this, generation, ok] { written(generation, ok); }, Qt::QueuedConnection);
  });
}

void AutosaveManager::written(quint64 generation, bool ok) {
  if (generation != m_generation) {
    return; // discarded meanwhile
  }
  m_writing = false;
  if (ok) {
    // This session keeps the recovered document now.
    releaseRecovered();
  }
}

QJsonObject AutosaveManager::aboutOf(const QString& name, const QString& path, quint64 revision) const {
  return QJsonObject{
      {QStringLiteral("format"), QStringLiteral("mitcad-autosave")},
      {QStringLiteral("session"), m_session},
      {QStringLiteral("pid"), QCoreApplication::applicationPid()},
      {QStringLiteral("application"), QCoreApplication::applicationName()},
      {QStringLiteral("application_version"), QCoreApplication::applicationVersion()},
      {QStringLiteral("document"), name},
      {QStringLiteral("path"), path},
      {QStringLiteral("base_digest"), m_base.digest},
      {QStringLiteral("base_sha256"), m_base.sha256},
      {QStringLiteral("saved_at"), QDateTime::currentDateTimeUtc().toString(Qt::ISODate)},
      {QStringLiteral("revision"), static_cast<qint64>(revision)},
  };
}

bool AutosaveManager::writeNow(bool keep) {
  m_retry.stop();
  if (keep) {
    m_keep = true;
  }
  if (m_directory.isEmpty() || !state || !snapshot) {
    return false;
  }
  // A write under way ends first. Whether it succeeded is only known once
  // its queued answer arrives: then the document is written again here.
  m_pool.waitForDone();
  const QString reason = blocked ? blocked() : QString();
  if (!reason.isEmpty()) {
    // The document cannot be read now: its last finished state is written
    // (mitcad#5863); a copy that fails leaves the older one.
    const RecoveryFiles::Copy copy = m_files->writeHeld();
    if (copy == RecoveryFiles::Copy::None) {
      qInfo().noquote() << QStringLiteral("Recovery copy not written now (%1): the last autosave stays").arg(reason);
    } else if (copy == RecoveryFiles::Copy::Stands) {
      qInfo().noquote() << QStringLiteral("Recovery copy of %1 written already")
                               .arg(logname::design(m_files->publishedName()));
    }
    return copy == RecoveryFiles::Copy::Stands || copy == RecoveryFiles::Copy::Written;
  }
  State now;
  Snapshot taken;
  try {
    now = state();
    if (!now.modified) {
      // As on disk: nothing to recover.
      discard();
      return true;
    }
    if (m_files->publishedRevision() == now.revision) {
      qInfo().noquote() << QStringLiteral("Recovery copy of %1 written already")
                               .arg(logname::design(m_files->publishedName()));
      return true;
    }
    if (!m_files->lock()) {
      return false;
    }
    taken = snapshot();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Recovery copy failed: %1").arg(logname::text(QString::fromUtf8(e.what())));
    return false;
  }
  // The answer of an earlier write still queued no longer counts.
  ++m_generation;
  m_writing = false;
  QString error;
  if (!m_files->publish(m_files->ticket(), now.revision, taken.name, taken.design,
                        aboutOf(taken.name, taken.path, now.revision), error)) {
    qWarning().noquote() << QStringLiteral("Recovery copy of %1 failed: %2")
                                .arg(logname::design(taken.name), logname::text(error));
    return false;
  }
  // This session keeps the recovered document now.
  releaseRecovered();
  qInfo().noquote() << QStringLiteral("Recovery copy of %1 written: %2 bytes to %3")
                           .arg(logname::design(taken.name), QString::number(taken.design.size()), m_directory);
  return true;
}

void AutosaveManager::holdState(const State& now) {
  if (!finished || (blocked && !blocked().isEmpty())) {
    return;
  }
  if (!now.modified) {
    m_files->release();
    return;
  }
  if (m_files->holds(now.revision, now.marker)) {
    return;
  }
  try {
    Finished taken = finished();
    QJsonObject about = aboutOf(taken.name, taken.path, now.revision);
    m_files->hold({now.revision, now.marker, std::move(taken.name), std::move(about), std::move(taken.design)});
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Recovery state not kept: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
  }
}

bool AutosaveManager::copyCurrent() const { return m_files->current(); }

void AutosaveManager::discard() {
  m_retry.stop();
  m_pool.waitForDone(); // a write going on ends first
  ++m_generation;
  m_writing = false;
  releaseRecovered();
  if (const std::optional<QString> name = m_files->remove()) {
    qDebug().noquote() << QStringLiteral("Autosave removed for %1").arg(logname::design(*name));
  }
}

} // namespace mitcad
