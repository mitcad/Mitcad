// SPDX-License-Identifier: MIT
#include "RecoveryFiles.hpp"
#include "../mcp/LogNames.hpp"

#include <algorithm>
#include <exception>
#include <utility>
#include <vector>

#include <QDateTime>
#include <QDir>
#include <QLockFile>
#include <QtLogging>

namespace mitcad {
namespace {

// Every design's files of the process (writeAllHeld). Its lock is never
// held while a file is written.
struct Registry {
  std::mutex mutex;
  std::vector<std::weak_ptr<RecoveryFiles>> files;
};

Registry& registry() {
  // Never destroyed: the thread that writes at a hang may outlive main.
  static auto* const all = new Registry;
  return *all;
}

} // namespace

std::shared_ptr<RecoveryFiles> RecoveryFiles::make(const QString& directory, const QString& session,
                                                   const AutosaveWriter& writer) {
  std::shared_ptr<RecoveryFiles> made(new RecoveryFiles(directory, session, writer));
  Registry& all = registry();
  const std::lock_guard<std::mutex> lock(all.mutex);
  all.files.erase(
      std::remove_if(all.files.begin(), all.files.end(), [](const auto& each) { return each.expired(); }),
      all.files.end());
  all.files.push_back(made);
  return made;
}

RecoveryFiles::RecoveryFiles(QString directory, QString session, AutosaveWriter writer)
    : m_directory(std::move(directory)), m_session(std::move(session)), m_writer(std::move(writer)) {}

RecoveryFiles::~RecoveryFiles() = default;

bool RecoveryFiles::lock() {
  const std::lock_guard<std::mutex> files(m_fileMutex);
  return takeLock();
}

bool RecoveryFiles::takeLock() {
  if (m_lock) {
    return true;
  }
  if (m_directory.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Autosave failed: no recovery folder");
    return false;
  }
  if (!QDir().mkpath(m_directory)) {
    qWarning().noquote() << QStringLiteral("Autosave failed: cannot make %1")
                                .arg(QDir::toNativeSeparators(m_directory));
    return false;
  }
  const QString path = QDir(m_directory).filePath(m_session + QLatin1String(".lock"));
  auto lock = std::make_unique<QLockFile>(path);
  // Stale only when its process is gone, however long the session ran.
  lock->setStaleLockTime(0);
  if (!lock->tryLock(0)) {
    qWarning().noquote() << QStringLiteral("Autosave failed: cannot lock %1 (error %2)")
                                .arg(QDir::toNativeSeparators(path),
                                     QString::number(static_cast<int>(lock->error())));
    return false;
  }
  m_lock = std::move(lock);
  return true;
}

void RecoveryFiles::unlock() {
  const std::lock_guard<std::mutex> files(m_fileMutex);
  if (m_lock) {
    m_lock->unlock(); // removes the lock file
    m_lock.reset();
  }
}

quint64 RecoveryFiles::ticket() {
  const std::lock_guard<std::mutex> guard(m_mutex);
  return ++m_ticket;
}

void RecoveryFiles::hold(Held held) {
  std::optional<Held> old; // freed after the lock
  const std::lock_guard<std::mutex> guard(m_mutex);
  old = std::exchange(m_held, std::move(held));
  m_heldTicket = ++m_ticket;
}

bool RecoveryFiles::holds(quint64 revision, int marker) const {
  const std::lock_guard<std::mutex> guard(m_mutex);
  return m_held && m_held->revision == revision && m_held->marker == marker;
}

void RecoveryFiles::release() {
  std::optional<Held> old; // freed after the lock
  const std::lock_guard<std::mutex> guard(m_mutex);
  old = std::exchange(m_held, std::nullopt);
}

std::optional<QString> RecoveryFiles::remove() {
  std::optional<Held> old; // freed after the locks
  const std::lock_guard<std::mutex> files(m_fileMutex);
  QString name;
  {
    const std::lock_guard<std::mutex> guard(m_mutex);
    old = std::exchange(m_held, std::nullopt);
    m_removedTicket = m_ticket;
    m_published.reset();
    name = std::exchange(m_publishedName, QString());
  }
  if (!m_haveFiles) {
    return std::nullopt;
  }
  m_haveFiles = false;
  removeSessionFiles(m_directory, m_session);
  return name;
}

bool RecoveryFiles::publish(quint64 ticket, quint64 revision, const QString& name, const QByteArray& design,
                            const QJsonObject& about, QString& error) {
  const std::lock_guard<std::mutex> files(m_fileMutex);
  {
    const std::lock_guard<std::mutex> guard(m_mutex);
    if (ticket <= m_removedTicket) {
      error = QStringLiteral("its files were removed meanwhile");
      return false;
    }
    if (m_published && ticket < m_publishedTicket) {
      return true; // a newer state stands
    }
  }
  if (!takeLock()) {
    error = QStringLiteral("the recovery folder cannot be used");
    return false;
  }
  // Also when it fails: what an interrupted write left goes with the rest.
  m_haveFiles = true;
  const bool written = publishAutosave(m_directory, m_session, design, about, error, m_writer);
  const std::lock_guard<std::mutex> guard(m_mutex);
  m_publishedName = name;
  if (written) {
    m_published = revision;
    m_publishedTicket = ticket;
  }
  return written;
}

std::optional<quint64> RecoveryFiles::publishedRevision() const {
  const std::lock_guard<std::mutex> guard(m_mutex);
  return m_published;
}

QString RecoveryFiles::publishedName() const {
  const std::lock_guard<std::mutex> guard(m_mutex);
  return m_publishedName;
}

bool RecoveryFiles::current() const {
  const std::lock_guard<std::mutex> guard(m_mutex);
  return !m_held || heldStands();
}

bool RecoveryFiles::heldStands() const {
  return m_published && (*m_published == m_held->revision || m_publishedTicket > m_heldTicket);
}

RecoveryFiles::Copy RecoveryFiles::writeHeld() {
  Held held;
  quint64 ticket = 0;
  {
    const std::lock_guard<std::mutex> guard(m_mutex);
    if (!m_held) {
      return m_published ? Copy::Stands : Copy::None;
    }
    if (heldStands()) {
      return Copy::Stands;
    }
    held = *m_held;
    ticket = m_heldTicket;
  }
  // The design file is made without the lock: the UI thread, should it go
  // on, does not wait for it.
  QString error;
  try {
    const QByteArray design = held.design();
    held.about.insert(QStringLiteral("saved_at"), QDateTime::currentDateTimeUtc().toString(Qt::ISODate));
    if (publish(ticket, held.revision, held.name, design, held.about, error)) {
      qInfo().noquote() << QStringLiteral("Recovery copy of %1 written from its last finished state: %2 bytes to %3")
                               .arg(logname::design(held.name), QString::number(design.size()), m_directory);
      return Copy::Written;
    }
  } catch (const std::exception& e) {
    error = QString::fromUtf8(e.what());
  }
  qWarning().noquote() << QStringLiteral("Recovery copy of %1 failed: %2")
                              .arg(logname::design(held.name), logname::text(error));
  return Copy::Failed;
}

RecoveryFiles::Outcome RecoveryFiles::writeAllHeld() {
  std::vector<std::shared_ptr<RecoveryFiles>> files;
  {
    Registry& all = registry();
    const std::lock_guard<std::mutex> lock(all.mutex);
    for (const std::weak_ptr<RecoveryFiles>& each : all.files) {
      if (std::shared_ptr<RecoveryFiles> alive = each.lock()) {
        files.push_back(std::move(alive));
      }
    }
  }
  Outcome outcome;
  for (const std::shared_ptr<RecoveryFiles>& each : files) {
    const Copy copy = each->writeHeld();
    outcome.changed += copy == Copy::None ? 0 : 1;
    outcome.standing += copy == Copy::Stands || copy == Copy::Written ? 1 : 0;
  }
  return outcome;
}

} // namespace mitcad
