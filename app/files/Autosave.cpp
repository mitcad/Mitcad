// SPDX-License-Identifier: MIT
#include "Autosave.hpp"

#include <algorithm>
#include <exception>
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
#include "platform/MacChrome.hpp"

namespace mitcad {
namespace {

// A write that could not be made now (the model busy, the last write still
// going) is tried again this much later at most.
constexpr int kRetryMs = 5000;

} // namespace

AutosaveManager::AutosaveManager(QObject* parent)
    : QObject(parent), m_directory(recoveryDirectory()),
      m_session(QUuid::createUuid().toString(QUuid::WithoutBraces)) {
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
    m_pool.waitForDone();
    shutdown::step(QStringLiteral("autosave: recovery files kept as the session ended"));
  } else {
    discard();
  }
  if (m_lock) {
    m_lock->unlock(); // removes the lock file
  }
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
  m_baseDigest.clear();
  emit baseChanged();
}

void AutosaveManager::saved(const QString& digest) {
  discard();
  m_baseDigest = digest;
  emit baseChanged();
}

void AutosaveManager::saveSoon() {
  if (m_enabled) {
    m_retry.start(0);
  }
}

void AutosaveManager::recovered(const QString& baseDigest, const QString& session,
                                std::unique_ptr<QLockFile> lock) {
  releaseRecovered();
  m_baseDigest = baseDigest;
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
    if (m_written == now.revision || !lock()) {
      return;
    }
    ScopedTiming timing("autosave");
    taken = snapshot();
    timing.setDetail(QStringLiteral("%1 bytes").arg(taken.design.size()));
  } catch (const std::exception& e) {
    // Nothing may leave a timer's slot; the next tick tries again.
    qWarning().noquote() << QStringLiteral("Autosave failed: %1").arg(QString::fromUtf8(e.what()));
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
    qWarning().noquote() << QStringLiteral("Autosave of results failed: %1").arg(QString::fromUtf8(e.what()));
  }
  QJsonObject about = aboutOf(taken, now.revision);
  m_writing = true;
  m_haveFiles = true;
  m_writtenName = taken.name;
  const quint64 generation = m_generation;
  const quint64 revision = now.revision;
  m_pool.start([this, generation, revision, directory = m_directory, session = m_session, name = taken.name,
                data = std::move(taken.design), about = std::move(about),
                storeResults = std::move(storeResults)]() mutable {
    const mac::ThreadQualityScope quality(mac::ThreadQuality::Utility);
    QString error;
    const bool ok = publishAutosave(directory, session, data, std::move(about), error);
    if (ok) {
      qDebug().noquote() << QStringLiteral("Autosaved %1: %2 bytes to %3")
                                .arg(name, QString::number(data.size()), directory);
    } else {
      qWarning().noquote() << QStringLiteral("Autosave of %1 failed: %2").arg(name, error);
    }
    // Then the results (the design first: it is what recovers the work).
    if (storeResults) {
      QByteArray stored;
      try {
        stored = storeResults();
      } catch (const std::exception& e) {
        qWarning().noquote() << QStringLiteral("Autosave of results failed: %1").arg(QString::fromUtf8(e.what()));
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
        this, [this, generation, revision, ok] { written(generation, revision, ok); }, Qt::QueuedConnection);
  });
}

void AutosaveManager::written(quint64 generation, quint64 revision, bool ok) {
  if (generation != m_generation) {
    return; // discarded meanwhile
  }
  m_writing = false;
  if (ok) {
    m_written = revision;
    // This session keeps the recovered document now.
    releaseRecovered();
  }
}

QJsonObject AutosaveManager::aboutOf(const Snapshot& taken, quint64 revision) const {
  return QJsonObject{
      {QStringLiteral("format"), QStringLiteral("mitcad-autosave")},
      {QStringLiteral("session"), m_session},
      {QStringLiteral("pid"), QCoreApplication::applicationPid()},
      {QStringLiteral("application"), QCoreApplication::applicationName()},
      {QStringLiteral("application_version"), QCoreApplication::applicationVersion()},
      {QStringLiteral("document"), taken.name},
      {QStringLiteral("path"), taken.path},
      {QStringLiteral("base_digest"), m_baseDigest},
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
    qInfo().noquote() << QStringLiteral("Recovery copy not written now (%1): the last autosave stays").arg(reason);
    return false;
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
    if (!m_writing && m_written == now.revision) {
      qInfo().noquote() << QStringLiteral("Recovery copy of %1 written already").arg(m_writtenName);
      return true;
    }
    if (!lock()) {
      return false;
    }
    taken = snapshot();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Recovery copy failed: %1").arg(QString::fromUtf8(e.what()));
    return false;
  }
  // The answer of an earlier write still queued no longer counts.
  ++m_generation;
  m_writing = false;
  m_haveFiles = true;
  m_writtenName = taken.name;
  QString error;
  if (!publishAutosave(m_directory, m_session, taken.design, aboutOf(taken, now.revision), error)) {
    qWarning().noquote() << QStringLiteral("Recovery copy of %1 failed: %2").arg(taken.name, error);
    return false;
  }
  m_written = now.revision;
  // This session keeps the recovered document now.
  releaseRecovered();
  qInfo().noquote() << QStringLiteral("Recovery copy of %1 written: %2 bytes to %3")
                           .arg(taken.name, QString::number(taken.design.size()), m_directory);
  return true;
}

bool AutosaveManager::lock() {
  if (m_lock) {
    return true;
  }
  if (!QDir().mkpath(m_directory)) {
    qWarning().noquote() << QStringLiteral("Autosave failed: cannot make %1")
                                .arg(QDir::toNativeSeparators(m_directory));
    return false;
  }
  auto lock = std::make_unique<QLockFile>(filePath(".lock"));
  // Stale only when its process is gone, however long the session ran.
  lock->setStaleLockTime(0);
  if (!lock->tryLock(0)) {
    qWarning().noquote() << QStringLiteral("Autosave failed: cannot lock %1 (error %2)")
                                .arg(QDir::toNativeSeparators(filePath(".lock")),
                                     QString::number(static_cast<int>(lock->error())));
    return false;
  }
  m_lock = std::move(lock);
  return true;
}

void AutosaveManager::discard() {
  m_retry.stop();
  m_pool.waitForDone(); // a write going on ends first
  ++m_generation;
  m_writing = false;
  m_written.reset();
  releaseRecovered();
  if (!m_haveFiles) {
    return;
  }
  m_haveFiles = false;
  removeSessionFiles(m_directory, m_session);
  qDebug().noquote() << QStringLiteral("Autosave removed for %1").arg(m_writtenName);
  m_writtenName.clear();
}

QString AutosaveManager::filePath(const char* suffix) const {
  return QDir(m_directory).filePath(m_session + QLatin1String(suffix));
}

} // namespace mitcad
