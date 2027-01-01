// SPDX-License-Identifier: MIT
#include "StartupHandover.hpp"

#include <utility>

#include <QAbstractEventDispatcher>
#include <QByteArray>
#include <QDir>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFileInfo>
#include <QLocalServer>
#include <QLocalSocket>
#include <QLockFile>
#include <QMetaObject>
#include <QThread>
#include <QtLogging>

#include "CloudLinkData.hpp"

#ifdef Q_OS_WIN
#include <QThreadPool>
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace mitcad {
namespace {

// The one thing a later start says; nothing else is read.
const QByteArray kRequest = QByteArrayLiteral("start\n");
const QByteArray kTaken = QByteArrayLiteral("ok\n");
// How long a later start looks for the socket of a MitCad that holds the
// lock: the moment between the two.
constexpr int kConnectMs = 1000;

} // namespace

StartupHandover::StartupHandover(QString socket, QObject* parent) : QObject(parent), m_socket(std::move(socket)) {}

StartupHandover::~StartupHandover() { finish(); }

StartupHandover::Claim StartupHandover::claim() {
  if (m_starting) {
    return Claim::Mine;
  }
  // Beside the socket's file; a Windows pipe has none.
  const QString path = QFileInfo(m_socket).isAbsolute() ? m_socket : QDir(QDir::tempPath()).filePath(m_socket);
  m_lock = std::make_unique<QLockFile>(path + QStringLiteral(".lock"));
  // Never by its age: only the lock of a process that is gone is taken.
  m_lock->setStaleLockTime(0);
  if (!m_lock->tryLock(0)) {
    const bool other = m_lock->error() == QLockFile::LockFailedError;
    m_lock.reset();
    return other ? Claim::Other : Claim::Unavailable;
  }
  m_starting = true;
  m_thread.reset(QThread::create([this] { answer(); }));
  m_thread->start();
  return Claim::Mine;
}

void StartupHandover::answer() {
  QLocalServer::removeServer(m_socket); // left by a start that crashed: the lock is ours
  QLocalServer server;
  server.setSocketOptions(QLocalServer::UserAccessOption);
  // Before listen(): on Windows that one already takes the clients that come
  // while it makes its pipes, and tells of them only once, before it returns.
  QObject::connect(&server, &QLocalServer::newConnection, &server, [this, &server] {
    while (QLocalSocket* socket = server.nextPendingConnection()) {
      const auto read = [this, socket] {
        if (!socket->canReadLine()) {
          if (socket->bytesAvailable() >= kRequest.size()) {
            socket->abort();
          }
          return;
        }
        const bool taken = socket->readLine(kRequest.size() + 1) == kRequest && m_starting;
        if (taken) {
          socket->write(kTaken);
          socket->flush();
          socket->waitForBytesWritten(200);
        }
        socket->disconnectFromServer();
        if (taken) {
          took();
        }
      };
      QObject::connect(socket, &QLocalSocket::disconnected, socket, &QObject::deleteLater);
      QObject::connect(socket, &QLocalSocket::readyRead, socket, read);
      read(); // what came before the connection was taken
    }
  });
  if (!server.listen(m_socket)) {
    qWarning().noquote() << QStringLiteral("Start: later starts are not answered: %1").arg(server.errorString());
    return;
  }
  // finish() asks for the end and wakes the loop.
  QEventLoop loop;
  while (!QThread::currentThread()->isInterruptionRequested()) {
    loop.processEvents(QEventLoop::WaitForMoreEvents);
  }
}

void StartupHandover::took() {
  ++m_taken;
#ifdef Q_OS_WIN
  // At once, also while the UI thread builds the window; not on this thread,
  // which finish() waits for.
  if (const quintptr window = m_window) {
    QThreadPool::globalInstance()->start([window] { SetForegroundWindow(reinterpret_cast<HWND>(window)); });
  }
#endif
  QMetaObject::invokeMethod(
      this,
      [this] {
        qInfo().noquote() << QStringLiteral("Start: a later start handed over");
        if (m_front) {
          m_front();
        }
      },
      Qt::QueuedConnection);
}

bool StartupHandover::handOver() {
  QElapsedTimer clock;
  clock.start();
  while (clock.elapsed() < kConnectMs) {
    QLocalSocket socket;
    socket.connectToServer(m_socket);
    if (socket.waitForConnected(200)) {
#ifdef Q_OS_WIN
      // This start may bring a window to the front, as the one the person
      // just asked for: the starting MitCad may do it in its place.
      AllowSetForegroundWindow(ASFW_ANY);
#endif
      socket.write(kRequest);
      socket.flush();
      while (!socket.canReadLine() && socket.state() == QLocalSocket::ConnectedState &&
             clock.elapsed() < links::kForwardTimeoutMs) {
        socket.waitForReadyRead(100);
      }
      if (socket.readLine() == kTaken) {
        qInfo().noquote() << QStringLiteral("Start: handed over to the MitCad that is starting");
        return true;
      }
    }
    // Its window shows, or it ended: this start is on its own.
    if (claim() == Claim::Mine) {
      return false;
    }
    QThread::msleep(20);
  }
  return false;
}

void StartupHandover::setFront(std::function<void()> front) { m_front = std::move(front); }

void StartupHandover::finish() {
  m_starting = false;
  if (m_thread) {
    m_thread->requestInterruption();
    if (QAbstractEventDispatcher* loop = QAbstractEventDispatcher::instance(m_thread.get())) {
      loop->wakeUp();
    }
    m_thread->wait();
    m_thread.reset();
  }
  m_lock.reset(); // after the socket is gone
}

void StartupHandover::holdForTest() const {
  qInfo().noquote() << QStringLiteral("Start: held for a later start");
  QElapsedTimer clock;
  clock.start();
  while (m_taken == 0 && clock.elapsed() < 30000) {
    QThread::msleep(10);
  }
}

} // namespace mitcad
