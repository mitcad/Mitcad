// SPDX-License-Identifier: MIT
#include "DesignOwner.hpp"

#include <QByteArray>
#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDebug>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMutex>
#include <QMutexLocker>
#include <QSaveFile>
#include <QSet>
#include <QSysInfo>
#include <QThread>
#include <QtLogging>

#include "OpenToRead.hpp"
#include "ProcessStart.hpp"
#include "../mcp/LogNames.hpp"

#ifdef Q_OS_WIN
#include <windows.h>
#else
#include <cerrno>
#include <csignal>
#include <sys/types.h>
#endif

namespace mitcad {
namespace {

constexpr qint64 kMostBytes = 64 * 1024; // an owner file is a few hundred
constexpr int kShownLength = 80;

// A name from the file as a person is shown it: one line, not endless.
QString shown(const QString& text) {
  QString line = text.left(4 * kShownLength).simplified();
  for (QChar& c : line) {
    if (!c.isPrint()) {
      c = QLatin1Char(' ');
    }
  }
  return line.left(kShownLength).trimmed();
}

QString hashed(const QByteArray& id) {
  if (id.isEmpty()) {
    return QString();
  }
  const QByteArray text = QByteArrayLiteral("mitcad-design-lock ") + id;
  return QString::fromLatin1(QCryptographicHash::hash(text, QCryptographicHash::Sha256).toHex()).left(16);
}

QString loginName() {
  for (const char* name : {"USER", "USERNAME", "LOGNAME"}) {
    const QString value = qEnvironmentVariable(name).trimmed();
    if (!value.isEmpty()) {
      return value;
    }
  }
  return QString();
}

// A process that runs but may not be asked for its start time (another
// user's).
bool existsUnreadable(qint64 pid) {
#ifdef Q_OS_WIN
  HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, FALSE, static_cast<DWORD>(pid));
  if (process != nullptr) {
    CloseHandle(process);
    return false; // it could be asked: it has ended
  }
  return GetLastError() == ERROR_ACCESS_DENIED;
#else
  return ::kill(static_cast<pid_t>(pid), 0) != 0 && errno == EPERM;
#endif
}

bool processRuns(qint64 pid, qint64 started) {
  const SlicerProcess process = slicerProcess(pid);
  if (!process.isValid()) {
    return existsUnreadable(pid);
  }
  return started == 0 || process.started == started;
}

QMutex& sessionsMutex() {
  static QMutex mutex;
  return mutex;
}

QSet<QString>& sessions() {
  static QSet<QString> held;
  return held;
}

bool sessionHolds(const QString& session) {
  const QMutexLocker locker(&sessionsMutex());
  return sessions().contains(session);
}

// The file as read: no owner when it is missing or no owner file (another
// program's, or one a sync has not brought whole); an error when it is
// there and cannot be read, or is a link to somewhere else, which is
// neither followed nor written.
struct OwnerRead {
  DesignOwner owner;
  QString error;
};

OwnerRead readOwner(const QString& path) {
  OwnerRead read;
  const QFileInfo info(path);
  if (info.isSymLink() || (info.exists() && !info.isFile())) {
    read.error = QStringLiteral("%1 is not a plain file").arg(path);
    return read;
  }
  QFile file(path);
  if (!openToRead(file)) {
    if (QFileInfo::exists(path)) {
      read.error = QStringLiteral("%1: %2").arg(path, file.errorString());
    }
    return read;
  }
  read.owner = DesignOwner::fromJson(file.read(kMostBytes));
  return read;
}

// Empty, or why it was not written.
QString writeOwner(const QString& path, const DesignOwner& owner) {
  const QByteArray json = owner.toJson();
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly) || file.write(json) != json.size() || !file.commit()) {
    return QStringLiteral("%1: %2").arg(path, file.errorString());
  }
#ifdef Q_OS_WIN
  // The dot hides it elsewhere.
  SetFileAttributesW(reinterpret_cast<const wchar_t*>(QDir::toNativeSeparators(path).utf16()), FILE_ATTRIBUTE_HIDDEN);
#endif
  return QString();
}

// The wait before a read or write is tried again.
void waitToRetry(int retryMs) {
  QThread::msleep(static_cast<unsigned long>(retryMs > 0 ? retryMs : 0));
}

OwnerRead readOwner(const QString& path, int tries, int retryMs) {
  OwnerRead read = readOwner(path);
  for (int attempt = 1; attempt < tries && !read.error.isEmpty(); ++attempt) {
    waitToRetry(retryMs);
    read = readOwner(path);
  }
  return read;
}

OwnerAnswer failed(const QString& error, bool unread, const DesignOwner& owner = DesignOwner()) {
  OwnerAnswer answer;
  answer.kind = OwnerAnswer::Kind::Failed;
  answer.owner = owner;
  answer.error = error;
  answer.unread = unread;
  return answer;
}

OwnerAnswer other(const DesignOwner& owner) {
  OwnerAnswer answer;
  answer.kind = OwnerAnswer::Kind::Other;
  answer.owner = owner;
  return answer;
}

// `holder`: who has it until this is written, if anyone.
OwnerAnswer written(const QString& path, const DesignOwner& mine, int tries, int retryMs,
                    const DesignOwner& holder = DesignOwner()) {
  QString error = writeOwner(path, mine);
  for (int attempt = 1; attempt < tries && !error.isEmpty(); ++attempt) {
    waitToRetry(retryMs);
    error = writeOwner(path, mine);
  }
  if (!error.isEmpty()) {
    return failed(error, false, holder);
  }
  // Two that took it at once: the last one's file is there.
  const OwnerRead read = readOwner(path);
  if (read.owner.isValid() && read.owner.session != mine.session) {
    return other(read.owner);
  }
  OwnerAnswer answer;
  answer.kind = OwnerAnswer::Kind::Ours;
  answer.owner = mine;
  return answer;
}

} // namespace

QByteArray DesignOwner::toJson() const {
  return QJsonDocument(QJsonObject{
                           {QStringLiteral("format"), QStringLiteral("mitcad-design-lock")},
                           {QStringLiteral("version"), 1},
                           {QStringLiteral("session"), session},
                           {QStringLiteral("name"), name},
                           {QStringLiteral("login"), login},
                           {QStringLiteral("computer"), computer},
                           {QStringLiteral("machine"), machine},
                           {QStringLiteral("boot"), boot},
                           {QStringLiteral("pid_space"), pidSpace},
                           {QStringLiteral("pid"), pid},
                           // Text: more digits than a JSON number keeps.
                           {QStringLiteral("pid_started"), QString::number(pidStarted)},
                           {QStringLiteral("application_version"), version},
                           {QStringLiteral("since"), since.toUTC().toString(Qt::ISODate)},
                           {QStringLiteral("active"), active.toUTC().toString(Qt::ISODate)},
                       })
      .toJson();
}

DesignOwner DesignOwner::fromJson(const QByteArray& json) {
  const QJsonObject object = QJsonDocument::fromJson(json).object();
  DesignOwner owner;
  if (object.value(QStringLiteral("format")).toString() != QLatin1String("mitcad-design-lock")) {
    return owner;
  }
  const auto text = [&object](const char* key) { return object.value(QLatin1String(key)).toString(); };
  owner.session = text("session");
  owner.name = shown(text("name"));
  owner.login = text("login");
  owner.computer = shown(text("computer"));
  owner.machine = text("machine");
  owner.boot = text("boot");
  owner.pidSpace = text("pid_space");
  owner.pid = object.value(QStringLiteral("pid")).toInteger();
  owner.pidStarted = text("pid_started").toLongLong();
  owner.version = text("application_version");
  owner.since = QDateTime::fromString(text("since"), Qt::ISODate);
  owner.active = QDateTime::fromString(text("active"), Qt::ISODate);
  return owner;
}

QString ownerFilePath(const QString& design) {
  const QString canonical = QFileInfo(design).canonicalFilePath(); // empty: no such file
  const QFileInfo info(canonical.isEmpty() ? design : canonical);
  return QDir(info.absolutePath()).filePath(QStringLiteral(".%1.mitcad-lock").arg(info.fileName()));
}

DesignOwner ownerHere(const QString& session, const QString& name) {
  // This process's part, the same for every window.
  static const DesignOwner process = [] {
    DesignOwner here;
    here.login = loginName();
    here.computer = QSysInfo::machineHostName();
    here.machine = hashed(QSysInfo::machineUniqueId());
    here.boot = hashed(QSysInfo::bootUniqueId());
#ifdef Q_OS_LINUX
    // Processes in a container count their ids for themselves.
    here.pidSpace = QFile::symLinkTarget(QStringLiteral("/proc/self/ns/pid")).section(QLatin1Char('/'), -1);
#endif
    here.pid = QCoreApplication::applicationPid();
    here.pidStarted = slicerProcess(here.pid).started;
    here.version = QCoreApplication::applicationVersion();
    return here;
  }();
  DesignOwner owner = process;
  owner.session = session;
  owner.name = name.trimmed().isEmpty() ? owner.login : name.trimmed();
  owner.since = owner.active = QDateTime::currentDateTimeUtc();
  return owner;
}

bool sameComputer(const DesignOwner& a, const DesignOwner& b) {
  if (!a.machine.isEmpty() && !b.machine.isEmpty() && a.machine != b.machine) {
    return false;
  }
  return !a.computer.isEmpty() && a.computer.compare(b.computer, Qt::CaseInsensitive) == 0;
}

bool sameUser(const DesignOwner& a, const DesignOwner& b) {
  return !a.login.isEmpty() && a.login == b.login && (sameComputer(a, b) || a.name == b.name);
}

OwnerProbe ownerProbe() { return {processRuns, sessionHolds}; }

bool ownerRuns(const DesignOwner& owner, const DesignOwner& here, const OwnerProbe& probe) {
  if (!owner.isValid()) {
    return false;
  }
  if (!sameComputer(owner, here) || owner.pid <= 0) {
    return true; // nothing here can tell
  }
  if (!owner.boot.isEmpty() && !here.boot.isEmpty() && owner.boot != here.boot) {
    return false; // the computer was started again since
  }
  if (owner.pidSpace != here.pidSpace) {
    return true; // its process id says nothing here
  }
  if (owner.pid == here.pid &&
      (owner.pidStarted == 0 || here.pidStarted == 0 || owner.pidStarted == here.pidStarted)) {
    return probe.sessionHolds(owner.session);
  }
  return probe.processRuns(owner.pid, owner.pidStarted);
}

void holdSession(const QString& session, bool holds) {
  const QMutexLocker locker(&sessionsMutex());
  if (holds) {
    sessions().insert(session);
  } else {
    sessions().remove(session);
  }
}

OwnerAnswer lookAtOwner(const QString& design, const DesignOwner& mine) {
  const OwnerRead read = readOwner(ownerFilePath(design));
  if (!read.error.isEmpty()) {
    return failed(read.error, true);
  }
  if (read.owner.isValid() && read.owner.session != mine.session && ownerRuns(read.owner, mine)) {
    return other(read.owner);
  }
  return {};
}

OwnerAnswer takeOwner(const QString& design, const DesignOwner& mine, bool takeOver, int tries, int retryMs) {
  const QString path = ownerFilePath(design);
  const OwnerRead read = readOwner(path, tries, retryMs);
  if (!read.error.isEmpty()) {
    return failed(read.error, true);
  }
  DesignOwner holder;
  if (read.owner.isValid() && read.owner.session != mine.session) {
    if (ownerRuns(read.owner, mine)) {
      if (!takeOver) {
        return other(read.owner);
      }
      holder = read.owner;
    }
    qInfo().noquote() << QStringLiteral("Design lock of %1 (pid %2 on %3) %4: %5")
                             .arg(read.owner.name, QString::number(read.owner.pid), read.owner.computer,
                                  takeOver ? QStringLiteral("is to be taken over") : QStringLiteral("is free, its MitCad is gone"),
                                  logname::file(QFileInfo(design).fileName()));
  }
  return written(path, mine, tries, retryMs, holder);
}

OwnerAnswer keepOwner(const QString& design, const DesignOwner& mine, bool tell, int tries, int retryMs) {
  const QString path = ownerFilePath(design);
  const OwnerRead read = readOwner(path, tries, retryMs);
  if (!read.error.isEmpty()) {
    return failed(read.error, true);
  }
  if (read.owner.session == mine.session && !tell) {
    OwnerAnswer answer;
    answer.kind = OwnerAnswer::Kind::Ours;
    answer.owner = read.owner;
    return answer;
  }
  if (read.owner.isValid() && read.owner.session != mine.session && ownerRuns(read.owner, mine)) {
    return other(read.owner);
  }
  return written(path, mine, tries, retryMs);
}

void releaseOwner(const QString& design, const QString& session) {
  const QString path = ownerFilePath(design);
  // Another program (a sync) may have it open for a moment.
  for (int attempt = 0; attempt < 10; ++attempt) {
    const OwnerRead read = readOwner(path);
    if (read.error.isEmpty()) {
      if (read.owner.session != session) {
        return; // gone, or someone else's by now
      }
      if (QFile::remove(path)) {
        return;
      }
    }
    QThread::msleep(kOwnerRetryMs);
  }
  qWarning().noquote() << QStringLiteral("Design lock not removed: %1").arg(logname::file(path));
}

} // namespace mitcad
